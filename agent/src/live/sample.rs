//! Read-only in-process call sampling for manual equip verification.
//!
//! The sampler is started by the debug probe button. It selects the thread that
//! actually carries `GameManager.Update` / the world tick, samples it at a short
//! interval, and diffs successive stacks so transient handlers stand out from
//! long-lived loop frames. A full method-entry map is built after sampling and
//! names are decoded lazily only for sampled RVAs. It never invokes a game
//! method and never writes game memory.

use std::{
    collections::{HashMap, HashSet},
    env,
    fmt::Write as _,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, Instant},
};

use super::{
    il2cpp::Il2CppInspector,
    memory::{CurrentProcessMemory, MemoryReader},
};

/// One sampler may run at a time; repeated button clicks are ignored while active.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Base address captured when the sampler starts.
static CURRENT_BASE: AtomicU64 = AtomicU64::new(0);

/// Managed (`il2cpp` section) executable range (RVA).
const IL2CPP_START: u64 = 0x06D2_B000;
const IL2CPP_END: u64 = 0x1A3D_ACD0;

/// Known loop frames used to identify the game-logic thread.
const LOGIC_RANGES: &[(u64, u64)] = &[(0x0F42_8110, 0x0F42_A626), (0x117B_C600, 0x117B_CFD0)];

/// `OLGAOPDJCBM.HandleInputActionEvent` entry; frames co-occurring with it are
/// reported separately as the input-dispatch chain.
const HANDLE_INPUT_ENTRY: u64 = 0x127F_7E70;
const HANDLE_INPUT_SPAN: u64 = 0x2000;

/// Sampling cadence and stack depth.
const INTERVAL: Duration = Duration::from_micros(500);
const STACK_WORDS: usize = 512;
const MAX_SAMPLES: usize = 2048;
const MAX_CANDIDATES: usize = 2;
const RESELECT_INTERVAL: Duration = Duration::from_millis(500);
const BASELINE_MS: u64 = 2000;
const MAX_METHOD_SPAN: u64 = 0x2000;

/// One resolved method entry for the full-map lookup.
struct MethodEntry {
    rva: u64,
    klass: u64,
    method_info: u64,
}

/// Starts one sampler window in the background, if none is running.
pub(super) fn start(duration: Duration) {
    if RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    std::thread::spawn(move || {
        run(duration);
        RUNNING.store(false, Ordering::SeqCst);
    });
}

fn report_path() -> PathBuf {
    env::temp_dir().join("genshin_go_call_sample.txt")
}

#[expect(
    clippy::too_many_lines,
    reason = "Sampler loop tracks counts, stack diffs, and the input-dispatch chain in one pass"
)]
fn run(duration: Duration) {
    let path = report_path();
    let Some(mem) = CurrentProcessMemory::open() else {
        let _ = fs::write(
            &path,
            "# Genshin-Go call sample\n无法定位当前游戏模块基址\n",
        );
        return;
    };
    CURRENT_BASE.store(mem.module_base(), Ordering::Relaxed);
    let mut buffer = vec![0_u64; MAX_SAMPLES];
    let (mut candidates, main_thread) = select_candidates(&mem, &mut buffer);
    let mut last_reselect = Instant::now();
    let start = Instant::now();
    let mut counts: HashMap<u64, u32> = HashMap::new();
    let mut first_seen: HashMap<u64, u64> = HashMap::new();
    let mut transient: HashMap<u64, u32> = HashMap::new();
    let mut handle_chain: HashMap<u64, u32> = HashMap::new();
    let mut previous: HashSet<u64> = HashSet::new();
    let mut samples = 0_u64;
    let mut attempts = 0_u64;
    let mut ok = 0_u64;
    let mut errors = 0_u64;
    let mut empty = 0_u64;
    while start.elapsed() < duration {
        if candidates.is_empty() && last_reselect.elapsed() >= RESELECT_INTERVAL {
            (candidates, _) = select_candidates(&mem, &mut buffer);
            last_reselect = Instant::now();
        }
        let mut produced = 0_u64;
        let elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
        for (index, &(thread_id, _, _)) in candidates.iter().enumerate() {
            attempts += 1;
            match read_thread_samples(thread_id, &mem, &mut buffer) {
                Some(len) => {
                    let before = samples;
                    let mut current = HashSet::new();
                    let mut stack_rvas = Vec::new();
                    for &address in &buffer[..len] {
                        let Some(rva) = address.checked_sub(CURRENT_BASE.load(Ordering::Relaxed))
                        else {
                            continue;
                        };
                        if !is_il2cpp_rva(rva) {
                            continue;
                        }
                        *counts.entry(rva).or_insert(0) += 1;
                        first_seen.entry(rva).or_insert(elapsed_ms);
                        samples += 1;
                        if index == 0 {
                            current.insert(rva);
                            stack_rvas.push(rva);
                        }
                    }
                    if index == 0 {
                        for &rva in &stack_rvas {
                            if !previous.contains(&rva) {
                                *transient.entry(rva).or_insert(0) += 1;
                            }
                        }
                        let has_handle = stack_rvas.iter().any(|&rva| {
                            (HANDLE_INPUT_ENTRY..HANDLE_INPUT_ENTRY + HANDLE_INPUT_SPAN)
                                .contains(&rva)
                        });
                        if has_handle {
                            for &rva in &stack_rvas {
                                if !(HANDLE_INPUT_ENTRY..HANDLE_INPUT_ENTRY + HANDLE_INPUT_SPAN)
                                    .contains(&rva)
                                {
                                    *handle_chain.entry(rva).or_insert(0) += 1;
                                }
                            }
                        }
                        previous = current;
                    }
                    if samples > before {
                        ok += 1;
                        produced += 1;
                    } else {
                        empty += 1;
                    }
                }
                None => errors += 1,
            }
        }
        if produced == 0 && last_reselect.elapsed() >= RESELECT_INTERVAL {
            (candidates, _) = select_candidates(&mem, &mut buffer);
            last_reselect = Instant::now();
        }
        std::thread::sleep(INTERVAL);
    }
    let Some(mut inspector) = Il2CppInspector::new(&mem, mem.module_base()) else {
        let _ = fs::write(&path, "# Genshin-Go call sample\nIL2CPP 元数据池尚未就绪\n");
        return;
    };
    let entries = full_method_map(&mem, &mut inspector);
    let mut class_cache = HashMap::new();
    let mut name_cache = HashMap::new();
    let report = build_report(
        duration,
        main_thread,
        &candidates,
        attempts,
        ok,
        errors,
        empty,
        samples,
        &counts,
        &first_seen,
        &transient,
        &handle_chain,
        &entries,
        &mut inspector,
        &mut class_cache,
        &mut name_cache,
    );
    let _ = fs::write(&path, report);
}

/// Selects the threads to sample.
///
/// Priority: threads with `logic_frames > 0`; otherwise threads with managed
/// frames; otherwise the lowest TID as a last resort. Returns the candidates and
/// the process's lowest TID (used only for diagnostics).
fn select_candidates(
    mem: &CurrentProcessMemory,
    buffer: &mut [u64],
) -> (Vec<(u32, usize, usize)>, u32) {
    let base = CURRENT_BASE.load(Ordering::Relaxed);
    let mut all = Vec::new();
    let mut min_thread = u32::MAX;
    for_each_thread(|thread_id| {
        min_thread = min_thread.min(thread_id);
        let Some(len) = read_thread_samples(thread_id, mem, buffer) else {
            return;
        };
        let mut logic = 0_usize;
        let mut managed = 0_usize;
        for &address in &buffer[..len] {
            let Some(rva) = address.checked_sub(base) else {
                continue;
            };
            if is_il2cpp_rva(rva) {
                managed += 1;
                if is_logic_rva(rva) {
                    logic += 1;
                }
            }
        }
        all.push((thread_id, logic, managed));
    });
    let mut candidates: Vec<(u32, usize, usize)> = all
        .iter()
        .filter(|(_, logic, _)| *logic > 0)
        .copied()
        .collect();
    if candidates.is_empty() {
        candidates = all
            .iter()
            .filter(|(_, _, managed)| *managed > 0)
            .copied()
            .collect();
    }
    if candidates.is_empty() && min_thread != u32::MAX {
        candidates.push((min_thread, 0, 0));
    }
    candidates.sort_by(|left, right| {
        right
            .1
            .cmp(&left.1)
            .then(right.2.cmp(&left.2))
            .then(left.0.cmp(&right.0))
    });
    candidates.truncate(MAX_CANDIDATES);
    (candidates, min_thread)
}

/// Enumerates every other thread of this process and calls `visit(thread_id)`.
#[expect(
    unsafe_code,
    reason = "Enumerates this process's threads read-only with a Toolhelp snapshot"
)]
fn for_each_thread(mut visit: impl FnMut(u32)) {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First,
                Thread32Next,
            },
            Threading::{GetCurrentProcessId, GetCurrentThreadId},
        },
    };

    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    let Ok(snapshot) = snapshot else {
        return;
    };
    let process_id = unsafe { GetCurrentProcessId() };
    let current_thread = unsafe { GetCurrentThreadId() };
    let mut entry = THREADENTRY32 {
        dwSize: u32::try_from(std::mem::size_of::<THREADENTRY32>()).unwrap_or(0),
        ..Default::default()
    };
    let mut has_entry = unsafe { Thread32First(snapshot, &raw mut entry) }.is_ok();
    while has_entry {
        let thread_id = entry.th32ThreadID;
        if entry.th32OwnerProcessID == process_id && thread_id != current_thread {
            visit(thread_id);
        }
        has_entry = unsafe { Thread32Next(snapshot, &raw mut entry) }.is_ok();
    }
    let _ = unsafe { CloseHandle(snapshot) };
}

/// Reads RIP and a deep stack of one suspended thread into `buffer`.
///
/// The stack is read in one or a few `ReadProcessMemory` calls instead of one
/// call per word, so 0.5ms sampling stays cheap. Returns `None` when the thread
/// cannot be opened, suspended, or queried.
#[expect(
    unsafe_code,
    reason = "Suspends one game thread briefly and reads its context read-only"
)]
fn read_thread_samples(
    thread_id: u32,
    mem: &CurrentProcessMemory,
    buffer: &mut [u64],
) -> Option<usize> {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::{
            Diagnostics::Debug::{CONTEXT, CONTEXT_CONTROL_AMD64, GetThreadContext},
            Threading::{
                OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT,
                THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
            },
        },
    };

    let handle = unsafe {
        OpenThread(
            THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
            false,
            thread_id,
        )
    };
    let Ok(handle) = handle else {
        return None;
    };
    let suspended = unsafe { SuspendThread(handle) };
    if suspended == u32::MAX {
        let _ = unsafe { CloseHandle(handle) };
        return None;
    }
    let mut context: CONTEXT = unsafe { std::mem::zeroed() };
    context.ContextFlags = CONTEXT_CONTROL_AMD64;
    let mut len = 0_usize;
    let ok = unsafe { GetThreadContext(handle, &raw mut context) }.is_ok();
    if ok {
        push_sample(buffer, &mut len, context.Rip);
        let mut stack = [0_u8; STACK_WORDS * 8];
        let mut read = 0_usize;
        while read < stack.len() {
            let end = (read + 512).min(stack.len());
            if mem
                .read_bytes(context.Rsp.wrapping_add(read as u64), &mut stack[read..end])
                .is_none()
            {
                break;
            }
            read = end;
        }
        for chunk in stack[..read].as_chunks::<8>().0 {
            push_sample(buffer, &mut len, u64::from_le_bytes(*chunk));
        }
    }
    let _ = unsafe { ResumeThread(handle) };
    let _ = unsafe { CloseHandle(handle) };
    ok.then_some(len)
}

fn push_sample(buffer: &mut [u64], len: &mut usize, address: u64) {
    if *len < buffer.len() {
        buffer[*len] = address;
        *len += 1;
    }
}

fn is_il2cpp_rva(rva: u64) -> bool {
    (IL2CPP_START..IL2CPP_END).contains(&rva)
}

fn is_logic_rva(rva: u64) -> bool {
    LOGIC_RANGES
        .iter()
        .any(|(start, end)| (*start..*end).contains(&rva))
}

/// Builds every method entry across all runtime classes, without decoding names.
fn full_method_map(
    mem: &CurrentProcessMemory,
    inspector: &mut Il2CppInspector<'_, CurrentProcessMemory>,
) -> Vec<MethodEntry> {
    let mut classes = Vec::new();
    let mut seen = HashSet::new();
    for source in [
        inspector.type_def_classes(),
        inspector.runtime_type_classes(),
        inspector.meta_type_classes(),
    ]
    .into_iter()
    .flatten()
    {
        for (_, klass) in source {
            if seen.insert(klass) {
                classes.push(klass);
            }
        }
    }
    let base = mem.module_base();
    let mut entries = Vec::new();
    for klass in classes {
        let Some(pointers) = inspector.read_method_pointers(klass) else {
            continue;
        };
        for (method_info, pointer) in pointers {
            if pointer == 0 {
                continue;
            }
            entries.push(MethodEntry {
                rva: pointer.saturating_sub(base),
                klass,
                method_info,
            });
        }
    }
    entries.sort_by_key(|entry| entry.rva);
    entries
}

fn resolve_name(
    rva: u64,
    entries: &[MethodEntry],
    inspector: &mut Il2CppInspector<'_, CurrentProcessMemory>,
    class_cache: &mut HashMap<u64, String>,
    name_cache: &mut HashMap<u64, String>,
) -> String {
    let index = entries.partition_point(|entry| entry.rva <= rva);
    if index == 0 {
        return "?".to_owned();
    }
    let entry = &entries[index - 1];
    if rva - entry.rva > MAX_METHOD_SPAN {
        return "?".to_owned();
    }
    let class = class_cache
        .entry(entry.klass)
        .or_insert_with(|| {
            inspector
                .class_name(entry.klass)
                .unwrap_or_else(|| format!("class@0x{:X}", entry.klass))
        })
        .clone();
    let method = name_cache
        .entry(entry.method_info)
        .or_insert_with(|| {
            inspector
                .method_name(entry.method_info)
                .unwrap_or_else(|| format!("m@0x{:X}", entry.method_info))
        })
        .clone();
    format!("{class}.{method}")
}

#[expect(
    clippy::too_many_arguments,
    reason = "Report builder takes the sampler counters, diffs, and lookup tables in one call"
)]
fn build_report(
    duration: Duration,
    main_thread: u32,
    candidates: &[(u32, usize, usize)],
    attempts: u64,
    ok: u64,
    errors: u64,
    empty: u64,
    samples: u64,
    counts: &HashMap<u64, u32>,
    first_seen: &HashMap<u64, u64>,
    transient: &HashMap<u64, u32>,
    handle_chain: &HashMap<u64, u32>,
    entries: &[MethodEntry],
    inspector: &mut Il2CppInspector<'_, CurrentProcessMemory>,
    class_cache: &mut HashMap<u64, String>,
    name_cache: &mut HashMap<u64, String>,
) -> String {
    let mut report = String::from("# Genshin-Go in-process call sample\n");
    let logic_thread = candidates
        .first()
        .map_or_else(|| "?".to_owned(), |(thread, _, _)| thread.to_string());
    let _ = writeln!(
        report,
        "duration_ms={} main_thread={main_thread} logic_thread={logic_thread} candidates={} \
         attempts={attempts} ok={ok} errors={errors} empty={empty} samples={samples} unique={} \
         baseline_ms={BASELINE_MS}",
        duration.as_millis(),
        candidates.len(),
        counts.len()
    );
    for (thread, logic, managed) in candidates {
        let _ = writeln!(
            report,
            "candidate={thread} logic_frames={logic} managed_frames={managed}"
        );
    }

    let ordered = sorted(counts);
    report.push_str("\n## HOT METHODS\n");
    for (rva, count) in ordered.iter().take(300) {
        let first = first_seen.get(rva).copied().unwrap_or(0);
        let marker = if first >= BASELINE_MS { " NEW" } else { "" };
        let name = resolve_name(*rva, entries, inspector, class_cache, name_cache);
        let _ = writeln!(
            report,
            "YS+0x{rva:X} count={count} first_ms={first}{marker} {name}"
        );
    }

    let diff = sorted(transient);
    report.push_str("\n## NEW FRAMES (DIFF)\n");
    for (rva, count) in diff.iter().take(300) {
        let first = first_seen.get(rva).copied().unwrap_or(0);
        let name = resolve_name(*rva, entries, inspector, class_cache, name_cache);
        let _ = writeln!(
            report,
            "YS+0x{rva:X} new_count={count} first_ms={first} {name}"
        );
    }

    let chain = sorted(handle_chain);
    report.push_str("\n## HANDLE INPUT CHAIN\n");
    for (rva, count) in chain.iter().take(200) {
        let first = first_seen.get(rva).copied().unwrap_or(0);
        let name = resolve_name(*rva, entries, inspector, class_cache, name_cache);
        let _ = writeln!(report, "YS+0x{rva:X} count={count} first_ms={first} {name}");
    }

    report.push_str("\n## NEW DURING WINDOW\n");
    let mut new_methods: Vec<(u64, u32)> = ordered
        .iter()
        .filter(|(rva, _)| first_seen.get(rva).copied().unwrap_or(0) >= BASELINE_MS)
        .copied()
        .collect();
    new_methods.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));
    for (rva, count) in new_methods.iter().take(200) {
        let first = first_seen.get(rva).copied().unwrap_or(0);
        let name = resolve_name(*rva, entries, inspector, class_cache, name_cache);
        let _ = writeln!(report, "YS+0x{rva:X} count={count} first_ms={first} {name}");
    }
    report
}

fn sorted(map: &HashMap<u64, u32>) -> Vec<(u64, u32)> {
    let mut rows: Vec<(u64, u32)> = map.iter().map(|(rva, count)| (*rva, *count)).collect();
    rows.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));
    rows
}

#[cfg(test)]
mod tests {
    use super::{IL2CPP_START, is_il2cpp_rva};

    #[test]
    fn code_ranges_accept_il2cpp_and_reject_data() {
        assert!(is_il2cpp_rva(IL2CPP_START + 1));
        assert!(!is_il2cpp_rva(0x5000_0000));
    }
}
