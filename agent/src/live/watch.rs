//! Opt-in hardware write watch on `AvatarData`'s equip list.
//!
//! Built only with the `watch-probe` feature. It picks the game-logic thread,
//! arms a single 8-byte write breakpoint on the current slot's list element,
//! records the first writing instruction, then immediately clears the breakpoint
//! and restores the thread. It modifies only debug registers and installs a
//! vectored exception handler; it never writes game memory and never invokes a
//! game method. The report is written to `%TEMP%\genshin_go_watch_probe.txt`.

use std::{
    ffi::c_void,
    fmt::Write as _,
    fs,
    path::PathBuf,
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering},
    time::{Duration, Instant},
};

use genshin_go_proxy_protocol::ArtifactSlot;
use windows::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS;

use super::{
    il2cpp::Il2CppInspector,
    memory::{CurrentProcessMemory, MemoryReader, is_plausible_pointer},
    schema,
    wear::singleton_entries,
};

static RUNNING: AtomicBool = AtomicBool::new(false);
static ARMED: AtomicBool = AtomicBool::new(false);
static VEH: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static HITS: AtomicU32 = AtomicU32::new(0);
static HIT_RIP: AtomicU64 = AtomicU64::new(0);
static HIT_RSP: AtomicU64 = AtomicU64::new(0);
static HIT_TID: AtomicU32 = AtomicU32::new(0);
static STACK_LEN: AtomicU32 = AtomicU32::new(0);
static STACK_WORDS: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];

/// Game-logic frames used to pick the watched thread.
const LOGIC_RANGES: &[(u64, u64)] = &[(0x0F42_8110, 0x0F42_A626), (0x117B_C600, 0x117B_CFD0)];
const STACK_SCAN_WORDS: usize = 256;

struct SavedContext {
    tid: u32,
    dr0: u64,
    dr1: u64,
    dr2: u64,
    dr3: u64,
    dr7: u64,
}

struct Target {
    avatar: u64,
    list: u64,
    items: u64,
    index: usize,
    element: u64,
}

/// Starts one watch window, returning the report path immediately.
pub(super) fn start(duration: Duration, character_guid: u64, slot: ArtifactSlot) -> PathBuf {
    let path = std::env::temp_dir().join("genshin_go_watch_probe.txt");
    if RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return path;
    }
    let thread_path = path.clone();
    std::thread::spawn(move || {
        let clean = run(duration, character_guid, slot, &thread_path);
        if clean {
            RUNNING.store(false, Ordering::SeqCst);
        }
    });
    path
}

#[expect(
    unsafe_code,
    reason = "Installs and removes a vectored exception handler for the watch window"
)]
fn run(duration: Duration, character_guid: u64, slot: ArtifactSlot, path: &PathBuf) -> bool {
    use windows::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, RemoveVectoredExceptionHandler,
    };

    let mut report = String::from("# Genshin-Go hardware watch probe (watch-probe feature)\n");
    let Some(mem) = CurrentProcessMemory::open() else {
        let _ = fs::write(path, "无法定位当前游戏模块基址\n");
        return true;
    };
    let Some(mut inspector) = Il2CppInspector::new(&mem, mem.module_base()) else {
        let _ = fs::write(path, "IL2CPP 元数据池尚未就绪\n");
        return true;
    };
    let Some(target) = find_target(&mem, &mut inspector, character_guid, slot) else {
        let _ = fs::write(path, "未找到目标角色的 AvatarData/装备列表\n");
        return true;
    };
    let _ = writeln!(
        report,
        "target avatar=0x{:X} guid=0x{character_guid:X} list=0x{:X} items=0x{:X} index={} watch_element=0x{:X}",
        target.avatar, target.list, target.items, target.index, target.element
    );
    let self_test = self_test_debug_registers();
    let _ = writeln!(report, "self_test={self_test}");

    let mut scan = vec![0_u64; 2048];
    let Some(thread_id) = select_thread(&mem, &mut scan) else {
        let _ = fs::write(path, "未找到可监视的逻辑线程\n");
        return true;
    };
    HITS.store(0, Ordering::Relaxed);
    HIT_RIP.store(0, Ordering::Relaxed);
    HIT_RSP.store(0, Ordering::Relaxed);
    HIT_TID.store(0, Ordering::Relaxed);
    STACK_LEN.store(0, Ordering::Relaxed);
    let _ = writeln!(
        report,
        "watched_thread={thread_id} watch_element=0x{:X}",
        target.element
    );

    let handler = unsafe { AddVectoredExceptionHandler(1, Some(exception_handler)) };
    if handler.is_null() {
        let _ = writeln!(report, "veh_install=failed");
        let _ = fs::write(path, report);
        return true;
    }
    VEH.store(handler, Ordering::SeqCst);
    ARMED.store(true, Ordering::SeqCst);

    let Some(saved) = arm_thread(thread_id, target.element) else {
        let handle = VEH.swap(null_mut(), Ordering::SeqCst);
        if !handle.is_null() {
            let _ = unsafe { RemoveVectoredExceptionHandler(handle) };
        }
        ARMED.store(false, Ordering::SeqCst);
        let _ = writeln!(report, "veh_install=ok arm=failed");
        let _ = fs::write(path, report);
        return true;
    };
    let _ = writeln!(
        report,
        "veh_install=ok arm=ok window_ms={}",
        duration.as_millis()
    );

    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        if HITS.load(Ordering::Relaxed) > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    let restored = restore_thread(&saved);
    let hits = HITS.load(Ordering::Relaxed);
    let _ = writeln!(report, "restored={restored} hits={hits}");
    append_hit(&mem, &mut report);

    let clean = if restored {
        let handle = VEH.swap(null_mut(), Ordering::SeqCst);
        if !handle.is_null() {
            let _ = unsafe { RemoveVectoredExceptionHandler(handle) };
        }
        ARMED.store(false, Ordering::SeqCst);
        true
    } else {
        let _ = writeln!(
            report,
            "warning=veh_left_installed because the watched thread could not be restored"
        );
        false
    };
    let _ = fs::write(path, report);
    clean
}

fn append_hit(mem: &CurrentProcessMemory, report: &mut String) {
    let rip = HIT_RIP.load(Ordering::Relaxed);
    if rip == 0 {
        report.push_str("hit=none\n");
        return;
    }
    let rva = rip.saturating_sub(mem.module_base());
    let tid = HIT_TID.load(Ordering::Relaxed);
    let rsp = HIT_RSP.load(Ordering::Relaxed);
    let _ = writeln!(
        report,
        "hit_rip=YS+0x{rva:X} tid={tid} rsp=0x{rsp:X} hits={}",
        HITS.load(Ordering::Relaxed)
    );
    let mut code = [0_u8; 48];
    if mem.read_bytes(rip.saturating_sub(16), &mut code).is_some() {
        let mut text = String::new();
        for byte in code {
            let _ = write!(text, "{byte:02X} ");
        }
        let _ = writeln!(report, "hit_code={text}");
    }
    let len = usize::try_from(STACK_LEN.load(Ordering::Relaxed))
        .unwrap_or(0)
        .min(64);
    let mut stack = String::new();
    for word in STACK_WORDS.iter().take(len) {
        let address = word.load(Ordering::Relaxed);
        if let Some(rva) = address.checked_sub(mem.module_base()) {
            let _ = write!(stack, "YS+0x{rva:X} ");
        }
    }
    let _ = writeln!(report, "hit_stack={stack}");
}

/// Reads the avatar's equip list and picks the current slot's element.
fn find_target(
    mem: &CurrentProcessMemory,
    inspector: &mut Il2CppInspector<'_, CurrentProcessMemory>,
    character_guid: u64,
    slot: ArtifactSlot,
) -> Option<Target> {
    let singletons = singleton_entries(mem, inspector)?;
    let entity_module = singletons
        .iter()
        .find(|(key, _)| key == schema::SINGLETON_ENTITY_MODULE)
        .map(|(_, object)| *object)?;
    let dict = mem
        .read_u64(entity_module.wrapping_add(schema::ENTITY_MODULE_DICT_OFF))
        .filter(|&address| is_plausible_pointer(address))?;
    let mut entries = Vec::new();
    inspector.for_each_dict_entry(dict, 8192, |layout, entry| {
        let Some(object) = mem.read_u64(entry.wrapping_add(layout.val_off)) else {
            return;
        };
        if is_plausible_pointer(object) {
            let key = mem
                .read_u64(entry.wrapping_add(layout.key_off))
                .unwrap_or(0);
            entries.push((key, object));
        }
    });
    let mut avatar = None;
    for (key, object) in entries {
        if inspector.object_class_name(object).as_deref() != Some(schema::CLASS_AVATAR_DATA) {
            continue;
        }
        let guid = mem
            .read_u64(object.wrapping_add(schema::AVATAR_GUID_OFF))
            .unwrap_or(0);
        if guid == character_guid || key == character_guid {
            avatar = Some(object);
            break;
        }
    }
    let avatar = avatar?;
    let list = mem
        .read_u64(avatar.wrapping_add(schema::AVATAR_EQUIP_GUIDS_OFF))
        .filter(|&address| is_plausible_pointer(address))?;
    let layout = inspector.list_layout(list)?;
    let items = mem
        .read_u64(list.wrapping_add(layout.items_off))
        .filter(|&address| is_plausible_pointer(address))?;
    let index = slot_index(inspector, list, character_guid, slot).unwrap_or(0);
    let element = items
        .wrapping_add(0x20)
        .wrapping_add(u64::try_from(index).unwrap_or(0).wrapping_mul(8));
    Some(Target {
        avatar,
        list,
        items,
        index,
        element,
    })
}

fn slot_index(
    inspector: &mut Il2CppInspector<'_, CurrentProcessMemory>,
    list: u64,
    character_guid: u64,
    slot: ArtifactSlot,
) -> Option<usize> {
    let current = super::read_current_process_snapshot().ok()?;
    let guid = current
        .equipment_for(character_guid)
        .artifacts
        .iter()
        .find(|artifact| artifact.slot == slot)
        .map(|artifact| artifact.guid)?;
    let values = inspector.read_list_u64(list, 8)?;
    values.iter().position(|&value| value == guid)
}

/// Picks the game-logic thread: most logic frames, then most managed frames.
fn select_thread(mem: &CurrentProcessMemory, buffer: &mut [u64]) -> Option<u32> {
    let base = mem.module_base();
    let mut rows = Vec::new();
    let mut min_thread = u32::MAX;
    for_each_thread(|thread_id| {
        min_thread = min_thread.min(thread_id);
        let Some(len) = read_thread_snapshot(thread_id, mem, buffer) else {
            return;
        };
        let mut logic = 0_usize;
        let mut managed = 0_usize;
        for &address in &buffer[..len] {
            let Some(rva) = address.checked_sub(base) else {
                continue;
            };
            if (0x06D2_B000..0x1A3D_ACD0).contains(&rva) {
                managed += 1;
                if LOGIC_RANGES
                    .iter()
                    .any(|(start, end)| (*start..*end).contains(&rva))
                {
                    logic += 1;
                }
            }
        }
        rows.push((thread_id, logic, managed));
    });
    rows.sort_by(|left, right| {
        right
            .1
            .cmp(&left.1)
            .then(right.2.cmp(&left.2))
            .then(left.0.cmp(&right.0))
    });
    rows.first()
        .map(|(tid, _, _)| *tid)
        .or({ (min_thread != u32::MAX).then_some(min_thread) })
}

#[expect(
    unsafe_code,
    reason = "Suspends one thread briefly to read its context and stack read-only"
)]
fn read_thread_snapshot(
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
    }
    .ok()?;
    if unsafe { SuspendThread(handle) } == u32::MAX {
        let _ = unsafe { CloseHandle(handle) };
        return None;
    }
    let mut context: CONTEXT = unsafe { std::mem::zeroed() };
    context.ContextFlags = CONTEXT_CONTROL_AMD64;
    let mut len = 0_usize;
    let ok = unsafe { GetThreadContext(handle, &raw mut context) }.is_ok();
    if ok {
        push(buffer, &mut len, context.Rip);
        let mut stack = [0_u8; STACK_SCAN_WORDS * 8];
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
            push(buffer, &mut len, u64::from_le_bytes(*chunk));
        }
    }
    let _ = unsafe { ResumeThread(handle) };
    let _ = unsafe { CloseHandle(handle) };
    ok.then_some(len)
}

fn push(buffer: &mut [u64], len: &mut usize, address: u64) {
    if *len < buffer.len() {
        buffer[*len] = address;
        *len += 1;
    }
}

/// One 8-byte write watch on Dr0.
fn dr7_mask_value() -> (u64, u64) {
    (0x000F_0001, 0x0009_0001)
}

#[expect(
    unsafe_code,
    reason = "Suspends the watched thread and sets Dr0 for one 8-byte write watch"
)]
fn arm_thread(thread_id: u32, watch: u64) -> Option<SavedContext> {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::{
            Diagnostics::Debug::{
                CONTEXT, CONTEXT_CONTROL_AMD64, CONTEXT_DEBUG_REGISTERS_AMD64, GetThreadContext,
                SetThreadContext,
            },
            Threading::{
                OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT,
                THREAD_QUERY_INFORMATION, THREAD_SET_CONTEXT, THREAD_SUSPEND_RESUME,
            },
        },
    };

    let handle = unsafe {
        OpenThread(
            THREAD_GET_CONTEXT
                | THREAD_SET_CONTEXT
                | THREAD_QUERY_INFORMATION
                | THREAD_SUSPEND_RESUME,
            false,
            thread_id,
        )
    }
    .ok()?;
    if unsafe { SuspendThread(handle) } == u32::MAX {
        let _ = unsafe { CloseHandle(handle) };
        return None;
    }
    let mut context: CONTEXT = unsafe { std::mem::zeroed() };
    context.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64 | CONTEXT_CONTROL_AMD64;
    let result = if unsafe { GetThreadContext(handle, &raw mut context) }.is_ok() {
        let saved = SavedContext {
            tid: thread_id,
            dr0: context.Dr0,
            dr1: context.Dr1,
            dr2: context.Dr2,
            dr3: context.Dr3,
            dr7: context.Dr7,
        };
        let (mask, value) = dr7_mask_value();
        context.Dr0 = watch;
        context.Dr7 = (context.Dr7 & !mask) | value;
        if unsafe { SetThreadContext(handle, &raw const context) }.is_ok() {
            Some(saved)
        } else {
            None
        }
    } else {
        None
    };
    let _ = unsafe { ResumeThread(handle) };
    let _ = unsafe { CloseHandle(handle) };
    result
}

#[expect(
    unsafe_code,
    reason = "Suspends the watched thread and restores its original debug registers"
)]
fn restore_thread(saved: &SavedContext) -> bool {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::{
            Diagnostics::Debug::{
                CONTEXT, CONTEXT_CONTROL_AMD64, CONTEXT_DEBUG_REGISTERS_AMD64, GetThreadContext,
                SetThreadContext,
            },
            Threading::{
                OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT,
                THREAD_QUERY_INFORMATION, THREAD_SET_CONTEXT, THREAD_SUSPEND_RESUME,
            },
        },
    };

    let Ok(handle) = (unsafe {
        OpenThread(
            THREAD_GET_CONTEXT
                | THREAD_SET_CONTEXT
                | THREAD_QUERY_INFORMATION
                | THREAD_SUSPEND_RESUME,
            false,
            saved.tid,
        )
    }) else {
        return false;
    };
    if unsafe { SuspendThread(handle) } == u32::MAX {
        let _ = unsafe { CloseHandle(handle) };
        return false;
    }
    let mut context: CONTEXT = unsafe { std::mem::zeroed() };
    context.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64 | CONTEXT_CONTROL_AMD64;
    let ok = if unsafe { GetThreadContext(handle, &raw mut context) }.is_ok() {
        context.Dr0 = saved.dr0;
        context.Dr1 = saved.dr1;
        context.Dr2 = saved.dr2;
        context.Dr3 = saved.dr3;
        context.Dr7 = saved.dr7;
        unsafe { SetThreadContext(handle, &raw const context) }.is_ok()
    } else {
        false
    };
    let _ = unsafe { ResumeThread(handle) };
    let _ = unsafe { CloseHandle(handle) };
    ok
}

/// Round-trips a harmless Dr0 value on the current thread without enabling a
/// breakpoint, proving `SetThreadContext` works on this build.
#[expect(
    unsafe_code,
    reason = "Round-trips debug registers on the current thread to verify SetThreadContext"
)]
fn self_test_debug_registers() -> bool {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::{
            Diagnostics::Debug::{
                CONTEXT, CONTEXT_DEBUG_REGISTERS_AMD64, GetThreadContext, SetThreadContext,
            },
            Threading::{
                GetCurrentThreadId, OpenThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION,
                THREAD_SET_CONTEXT,
            },
        },
    };

    let Ok(handle) = (unsafe {
        OpenThread(
            THREAD_GET_CONTEXT | THREAD_SET_CONTEXT | THREAD_QUERY_INFORMATION,
            false,
            GetCurrentThreadId(),
        )
    }) else {
        return false;
    };
    let mut context: CONTEXT = unsafe { std::mem::zeroed() };
    context.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
    let ok = if unsafe { GetThreadContext(handle, &raw mut context) }.is_ok() {
        let original_dr0 = context.Dr0;
        let original_dr7 = context.Dr7;
        context.Dr0 = 0x1234_5678;
        if unsafe { SetThreadContext(handle, &raw const context) }.is_ok() {
            let mut check: CONTEXT = unsafe { std::mem::zeroed() };
            check.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
            if unsafe { GetThreadContext(handle, &raw mut check) }.is_ok() {
                let matched = check.Dr0 == 0x1234_5678 && check.Dr7 == original_dr7;
                check.Dr0 = original_dr0;
                check.Dr7 = original_dr7;
                let _ = unsafe { SetThreadContext(handle, &raw const check) };
                matched
            } else {
                false
            }
        } else {
            false
        }
    } else {
        false
    };
    let _ = unsafe { CloseHandle(handle) };
    ok
}

#[expect(
    unsafe_code,
    reason = "Records the first breakpoint hit, clears Dr0/L0, and continues execution"
)]
unsafe extern "system" fn exception_handler(info: *mut EXCEPTION_POINTERS) -> i32 {
    use windows::Win32::{
        Foundation::EXCEPTION_SINGLE_STEP,
        System::{
            Diagnostics::Debug::{
                EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH, ReadProcessMemory,
            },
            Threading::{GetCurrentProcess, GetCurrentThreadId},
        },
    };

    if !ARMED.load(Ordering::Relaxed) || info.is_null() {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let pointers = unsafe { &*info };
    let record = pointers.ExceptionRecord;
    if record.is_null() || unsafe { (*record).ExceptionCode } != EXCEPTION_SINGLE_STEP {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let context = pointers.ContextRecord;
    if context.is_null() {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let dr6 = unsafe { (*context).Dr6 };
    if dr6 & 0x1 == 0 {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let count = HITS.fetch_add(1, Ordering::Relaxed);
    if count == 0 {
        let rip = unsafe { (*context).Rip };
        let rsp = unsafe { (*context).Rsp };
        HIT_RIP.store(rip, Ordering::Relaxed);
        HIT_RSP.store(rsp, Ordering::Relaxed);
        HIT_TID.store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
        let mut buffer = [0_u8; 64 * 8];
        let mut got = 0_usize;
        let ok = unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                rsp as *const c_void,
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                Some(&raw mut got),
            )
        };
        if ok.is_ok() {
            let len = (got / 8).min(64);
            for (index, chunk) in buffer[..got]
                .as_chunks::<8>()
                .0
                .iter()
                .take(len)
                .enumerate()
            {
                STACK_WORDS[index].store(u64::from_le_bytes(*chunk), Ordering::Relaxed);
            }
            STACK_LEN.store(u32::try_from(len).unwrap_or(0), Ordering::Relaxed);
        }
    }
    // One watch only: clear Dr0 and L0 so this trap cannot repeat.
    unsafe {
        (*context).Dr0 = 0;
        (*context).Dr7 &= !0x1;
    }
    EXCEPTION_CONTINUE_EXECUTION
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

#[cfg(test)]
mod tests {
    #[test]
    fn dr7_encodes_one_eight_byte_write_watch() {
        assert_eq!(super::dr7_mask_value(), (0x000F_0001, 0x0009_0001));
    }
}
