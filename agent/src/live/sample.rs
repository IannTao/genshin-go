//! Read-only in-process call sampling for manual equip verification.
//!
//! The sampler is started by the debug probe button. It samples a small set of
//! candidate game-logic threads (those whose stacks contain IL2CPP frames,
//! preferring `GameManager.Update` / the world tick), briefly suspending each at
//! a short interval, reading `RIP`/`RSP`, and walking a shallow stack. It never
//! invokes a game method and never writes game memory. The report is written to
//! `%TEMP%\genshin_go_call_sample.txt`.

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
    memory::{CurrentProcessMemory, MemoryReader, is_plausible_pointer},
    wear::singleton_entries,
};

/// One sampler may run at a time; repeated button clicks are ignored while active.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Base address captured when the sampler starts.
static CURRENT_BASE: AtomicU64 = AtomicU64::new(0);

/// Managed (`il2cpp` section) executable range (RVA).
const IL2CPP_START: u64 = 0x06D2_B000;
const IL2CPP_END: u64 = 0x1A3D_ACD0;

/// Known loop frames used to prefer the game-logic thread.
///
/// `GameManager.Update` starts at `0xF428110`; `LFEMMJADHPE.Tick` starts at
/// `0x117BC600` in this pinned build (CN 7.2.0, PE `0x6AD886FB`).
const LOGIC_RANGES: &[(u64, u64)] = &[(0x0F42_8110, 0x0F42_A626), (0x117B_C600, 0x117B_CFD0)];

/// Sampling cadence and stack depth.
const INTERVAL: Duration = Duration::from_millis(2);
/// Scan deep enough to reach managed frames below native `Present` frames.
const STACK_WORDS: usize = 512;
/// Maximum addresses buffered per thread sample while it is suspended.
const MAX_SAMPLES: usize = 2048;
/// How many candidate threads to sample per tick.
const MAX_CANDIDATES: usize = 3;
/// Attempt a full thread re-selection at most this often while sampling yields nothing.
const RESELECT_INTERVAL: Duration = Duration::from_millis(500);
/// Methods first seen after this point are marked as new during the window.
const BASELINE_MS: u64 = 2000;
/// A sampled address is attributed to the closest preceding method entry.
const MAX_METHOD_SPAN: u64 = 0x2000;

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
    let mut candidates = select_candidates(&mem, &mut buffer);
    let mut last_reselect = Instant::now();
    let start = Instant::now();
    let mut counts: HashMap<u64, u32> = HashMap::new();
    let mut first_seen: HashMap<u64, u64> = HashMap::new();
    let mut samples = 0_u64;
    let mut attempts = 0_u64;
    let mut ok = 0_u64;
    let mut errors = 0_u64;
    let mut empty = 0_u64;
    while start.elapsed() < duration {
        if candidates.is_empty() && last_reselect.elapsed() >= RESELECT_INTERVAL {
            candidates = select_candidates(&mem, &mut buffer);
            last_reselect = Instant::now();
        }
        let mut produced = 0_u64;
        let elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
        for &(thread_id, _, _, _) in &candidates {
            attempts += 1;
            match read_thread_samples(thread_id, &mem, &mut buffer) {
                Some(len) => {
                    let before = samples;
                    for &address in &buffer[..len] {
                        samples += record(address, elapsed_ms, &mut counts, &mut first_seen);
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
            candidates = select_candidates(&mem, &mut buffer);
            last_reselect = Instant::now();
        }
        std::thread::sleep(INTERVAL);
    }
    let entries = method_entry_map(&mem);
    let report = build_report(
        duration,
        &candidates,
        attempts,
        ok,
        errors,
        empty,
        samples,
        &counts,
        &first_seen,
        &entries,
    );
    let _ = fs::write(&path, report);
}

/// Selects candidate threads whose stacks contain managed frames.
///
/// Threads that cannot be opened are skipped; threads with `managed == 0` are
/// not candidates at all, which prevents the previous "first thread with zero
/// score wins" failure. Candidates are ranked by logic frames, then IL2CPP frames.
fn select_candidates(
    mem: &CurrentProcessMemory,
    buffer: &mut [u64],
) -> Vec<(u32, usize, usize, bool)> {
    let base = CURRENT_BASE.load(Ordering::Relaxed);
    let mut candidates = Vec::new();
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
        if managed > 0 {
            candidates.push((thread_id, logic, managed, false));
        }
    });
    if min_thread != u32::MAX {
        if let Some(entry) = candidates.iter_mut().find(|(tid, ..)| *tid == min_thread) {
            entry.3 = true;
        } else {
            candidates.push((min_thread, 0, 0, true));
        }
    }
    candidates.sort_by(|left, right| {
        right
            .3
            .cmp(&left.3)
            .then(right.1.cmp(&left.1))
            .then(right.2.cmp(&left.2))
            .then(left.0.cmp(&right.0))
    });
    candidates.truncate(MAX_CANDIDATES);
    candidates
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

/// Reads RIP and a shallow stack of one suspended thread into `buffer`.
///
/// Returns `None` when the thread cannot be opened, suspended, or queried; this
/// distinguishes a dead/protected thread from a live thread whose stack simply
/// contains no managed addresses.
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
        let mut address = context.Rsp;
        for _ in 0..STACK_WORDS {
            let Some(value) = mem.read_u64(address) else {
                break;
            };
            push_sample(buffer, &mut len, value);
            address = address.wrapping_add(8);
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

/// Records one sampled address if it lies inside the managed executable range.
fn record(
    address: u64,
    elapsed_ms: u64,
    counts: &mut HashMap<u64, u32>,
    first_seen: &mut HashMap<u64, u64>,
) -> u64 {
    let base = CURRENT_BASE.load(Ordering::Relaxed);
    let Some(rva) = address.checked_sub(base) else {
        return 0;
    };
    if !is_il2cpp_rva(rva) {
        return 0;
    }
    *counts.entry(rva).or_insert(0) += 1;
    first_seen.entry(rva).or_insert(elapsed_ms);
    1
}

fn is_il2cpp_rva(rva: u64) -> bool {
    (IL2CPP_START..IL2CPP_END).contains(&rva)
}

fn is_logic_rva(rva: u64) -> bool {
    LOGIC_RANGES
        .iter()
        .any(|(start, end)| (*start..*end).contains(&rva))
}

/// Builds `(entry RVA, "class.method")` from singleton module method tables.
fn method_entry_map(mem: &CurrentProcessMemory) -> Vec<(u64, String)> {
    let Some(mut inspector) = Il2CppInspector::new(mem, mem.module_base()) else {
        return Vec::new();
    };
    let Some(singletons) = singleton_entries(mem, &mut inspector) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for (_, object) in &singletons {
        let Some(klass) = mem.read_u64(*object) else {
            continue;
        };
        if !is_plausible_pointer(klass) || !seen.insert(klass) {
            continue;
        }
        let Some(class_name) = inspector.class_name(klass) else {
            continue;
        };
        let Some(methods) = inspector.read_methods(klass) else {
            continue;
        };
        for method in methods {
            if method.pointer == 0 {
                continue;
            }
            entries.push((
                method.pointer.saturating_sub(mem.module_base()),
                format!("{class_name}.{}", method.name),
            ));
        }
    }
    entries.sort_by_key(|(rva, _)| *rva);
    entries
}

fn resolve_name(rva: u64, entries: &[(u64, String)]) -> Option<&str> {
    let index = entries.partition_point(|(entry, _)| *entry <= rva);
    if index == 0 {
        return None;
    }
    let (entry, name) = &entries[index - 1];
    (rva - *entry <= MAX_METHOD_SPAN).then_some(name.as_str())
}

#[expect(
    clippy::too_many_arguments,
    reason = "Report builder takes the sampler counters and lookup tables in one call"
)]
fn build_report(
    duration: Duration,
    candidates: &[(u32, usize, usize, bool)],
    attempts: u64,
    ok: u64,
    errors: u64,
    empty: u64,
    samples: u64,
    counts: &HashMap<u64, u32>,
    first_seen: &HashMap<u64, u64>,
    entries: &[(u64, String)],
) -> String {
    let mut report = String::from("# Genshin-Go in-process call sample\n");
    let top = candidates
        .first()
        .map_or_else(|| "?".to_owned(), |(thread, _, _, _)| thread.to_string());
    let main = candidates
        .iter()
        .find(|(_, _, _, is_main)| *is_main)
        .map_or_else(|| "?".to_owned(), |(thread, _, _, _)| thread.to_string());
    let _ = writeln!(
        report,
        "duration_ms={} main_thread={main} logic_thread={top} candidates={} attempts={attempts} \
         ok={ok} errors={errors} empty={empty} samples={samples} unique={} baseline_ms={BASELINE_MS}",
        duration.as_millis(),
        candidates.len(),
        counts.len()
    );
    for (thread, logic, managed, is_main) in candidates {
        let marker = if *is_main { " main" } else { "" };
        let _ = writeln!(
            report,
            "candidate={thread}{marker} logic_frames={logic} managed_frames={managed}"
        );
    }
    let mut ordered: Vec<(u64, u32)> = counts.iter().map(|(rva, count)| (*rva, *count)).collect();
    ordered.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));

    report.push_str("\n## HOT METHODS\n");
    for (rva, count) in ordered.iter().take(300) {
        let first = first_seen.get(rva).copied().unwrap_or(0);
        let marker = if first >= BASELINE_MS { " NEW" } else { "" };
        let name = resolve_name(*rva, entries).unwrap_or("?");
        let _ = writeln!(
            report,
            "YS+0x{rva:X} count={count} first_ms={first}{marker} {name}"
        );
    }

    report.push_str("\n## NEW DURING WINDOW\n");
    let mut new_methods: Vec<(u64, u32)> = ordered
        .iter()
        .filter(|(rva, _)| first_seen.get(rva).copied().unwrap_or(0) >= BASELINE_MS)
        .copied()
        .collect();
    new_methods.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));
    if new_methods.is_empty() {
        report.push_str("(none)\n");
    }
    for (rva, count) in new_methods.iter().take(200) {
        let first = first_seen.get(rva).copied().unwrap_or(0);
        let name = resolve_name(*rva, entries).unwrap_or("?");
        let _ = writeln!(report, "YS+0x{rva:X} count={count} first_ms={first} {name}");
    }
    report
}

#[cfg(test)]
mod tests {
    use super::{IL2CPP_START, resolve_name};

    #[test]
    fn code_ranges_accept_il2cpp_and_reject_data() {
        assert!(super::is_il2cpp_rva(IL2CPP_START + 1));
        assert!(!super::is_il2cpp_rva(0x5000_0000));
    }

    #[test]
    fn resolves_sampled_address_to_nearest_entry() {
        let entries = vec![
            (0x1000_u64, "A.m".to_owned()),
            (0x2000_u64, "B.n".to_owned()),
        ];
        assert_eq!(resolve_name(0x2100, &entries), Some("B.n"));
        assert_eq!(resolve_name(0x1000, &entries), Some("A.m"));
        assert_eq!(resolve_name(0x0F00, &entries), None);
    }
}
