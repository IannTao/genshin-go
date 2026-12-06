//! Read-only hardware write watch on `AvatarData`'s equip list.
//!
//! On request this module reads the target avatar's `+0x68` list, arms an 8-byte
//! write breakpoint on the list pointer field and on the current slot element,
//! and records the instruction that writes them. It modifies only debug
//! registers and installs a vectored exception handler; it never writes game
//! memory and never invokes a game method. The report is written to
//! `%TEMP%\genshin_go_watch_probe.txt`.

use std::{
    ffi::c_void,
    fmt::Write as _,
    fs,
    path::PathBuf,
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering},
    time::Duration,
};

use genshin_go_proxy_protocol::ArtifactSlot;
use windows::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS;

use super::{
    il2cpp::Il2CppInspector,
    memory::{CurrentProcessMemory, MemoryReader, is_plausible_pointer},
    schema,
    wear::singleton_entries,
};

/// One watch window at a time.
static RUNNING: AtomicBool = AtomicBool::new(false);
/// True while threads are armed; the VEH only handles exceptions in this phase.
static ARMED: AtomicBool = AtomicBool::new(false);
static VEH: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

static HITS: AtomicU32 = AtomicU32::new(0);
static HIT_RIP: AtomicU64 = AtomicU64::new(0);
static HIT_RSP: AtomicU64 = AtomicU64::new(0);
static HIT_TID: AtomicU32 = AtomicU32::new(0);
static HIT_DR6: AtomicU64 = AtomicU64::new(0);
static STACK_LEN: AtomicU32 = AtomicU32::new(0);
static STACK_WORDS: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];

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
    field: u64,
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

    let mut report = String::from("# Genshin-Go hardware watch probe\n");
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
        "target avatar=0x{:X} guid=0x{character_guid:X} list=0x{:X} items=0x{:X} index={}",
        target.avatar, target.list, target.items, target.index
    );
    let _ = writeln!(
        report,
        "watch_field=0x{:X} watch_element=0x{:X}",
        target.field, target.element
    );
    let self_test = self_test_debug_registers();
    let _ = writeln!(report, "self_test={self_test}");

    HITS.store(0, Ordering::Relaxed);
    HIT_RIP.store(0, Ordering::Relaxed);
    HIT_RSP.store(0, Ordering::Relaxed);
    HIT_TID.store(0, Ordering::Relaxed);
    HIT_DR6.store(0, Ordering::Relaxed);
    STACK_LEN.store(0, Ordering::Relaxed);

    let handler = unsafe { AddVectoredExceptionHandler(1, Some(exception_handler)) };
    if handler.is_null() {
        let _ = writeln!(report, "veh_install=failed");
        let _ = fs::write(path, report);
        return true;
    }
    VEH.store(handler, Ordering::SeqCst);
    ARMED.store(true, Ordering::SeqCst);

    let mut saved = Vec::new();
    let (armed, arm_failed) = arm_all_threads(target.field, target.element, &mut saved);
    let _ = writeln!(
        report,
        "veh_install=ok armed={armed} arm_failed={arm_failed}"
    );
    let _ = writeln!(report, "window_ms={}", duration.as_millis());

    std::thread::sleep(duration);

    let (restored, restore_failed) = restore_all_threads(&saved);
    let hits = HITS.load(Ordering::Relaxed);
    let _ = writeln!(
        report,
        "restored={restored} restore_failed={restore_failed} hits={hits}"
    );
    append_hit(&mem, &mut report);

    let clean = if restore_failed == 0 {
        let handle = VEH.swap(null_mut(), Ordering::SeqCst);
        if !handle.is_null() {
            let _ = unsafe { RemoveVectoredExceptionHandler(handle) };
        }
        ARMED.store(false, Ordering::SeqCst);
        true
    } else {
        // Keep the handler installed so an unrestored thread cannot crash on a
        // single-step after we return. The game should be closed after this.
        let _ = writeln!(
            report,
            "warning=veh_left_installed because {restore_failed} threads could not be restored"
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
    let base = mem.module_base();
    let rva = rip.saturating_sub(base);
    let tid = HIT_TID.load(Ordering::Relaxed);
    let rsp = HIT_RSP.load(Ordering::Relaxed);
    let dr6 = HIT_DR6.load(Ordering::Relaxed);
    let slot = if dr6 & 0x1 != 0 {
        "element"
    } else if dr6 & 0x2 != 0 {
        "field"
    } else {
        "?"
    };
    let _ = writeln!(
        report,
        "hit_slot={slot} hits={} hit_rip=YS+0x{rva:X} tid={tid} rsp=0x{rsp:X}",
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
        if let Some(rva) = address.checked_sub(base) {
            let _ = write!(stack, "YS+0x{rva:X} ");
        }
    }
    let _ = writeln!(report, "hit_stack={stack}");
}

/// Reads the avatar's equip list and picks the watched element for `slot`.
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
        field: avatar.wrapping_add(schema::AVATAR_EQUIP_GUIDS_OFF),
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

/// Arms one 8-byte write watch on slot 0 and (optionally) slot 1.
fn dr7_mask_value(has_second: bool) -> (u64, u64) {
    let mask = if has_second { 0x00F0_0005 } else { 0x000F_0001 };
    let value = if has_second { 0x0099_0005 } else { 0x0009_0001 };
    (mask, value)
}

fn arm_all_threads(watch0: u64, watch1: u64, saved: &mut Vec<SavedContext>) -> (usize, usize) {
    let mut armed = 0_usize;
    let mut failed = 0_usize;
    for_each_thread(|thread_id| {
        if let Some(context) = arm_thread(thread_id, watch0, watch1) {
            saved.push(context);
            armed += 1;
        } else {
            failed += 1;
        }
    });
    (armed, failed)
}

#[expect(
    unsafe_code,
    reason = "Suspends one thread and sets its hardware debug registers"
)]
fn arm_thread(thread_id: u32, watch0: u64, watch1: u64) -> Option<SavedContext> {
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
        let (mask, value) = dr7_mask_value(watch1 != 0);
        context.Dr0 = watch0;
        context.Dr1 = watch1;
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

fn restore_all_threads(saved: &[SavedContext]) -> (usize, usize) {
    let mut restored = 0_usize;
    let mut failed = 0_usize;
    for context in saved {
        if restore_thread(context) {
            restored += 1;
        } else {
            failed += 1;
        }
    }
    (restored, failed)
}

#[expect(
    unsafe_code,
    reason = "Suspends one thread and restores its original debug registers"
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

/// Sets and restores a harmless DR0 value on the current thread, without
/// enabling a breakpoint, to prove the context API works on this build.
#[expect(
    unsafe_code,
    reason = "Round-trips debug registers on the current thread to verify SetThreadContext"
)]
fn self_test_debug_registers() -> bool {
    use windows::Win32::System::{
        Diagnostics::Debug::{
            CONTEXT, CONTEXT_DEBUG_REGISTERS_AMD64, GetThreadContext, SetThreadContext,
        },
        Threading::GetCurrentThread,
    };

    let mut context: CONTEXT = unsafe { std::mem::zeroed() };
    context.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
    if unsafe { GetThreadContext(GetCurrentThread(), &raw mut context) }.is_err() {
        return false;
    }
    let original_dr0 = context.Dr0;
    let original_dr7 = context.Dr7;
    context.Dr0 = 0x1234_5678;
    if unsafe { SetThreadContext(GetCurrentThread(), &raw const context) }.is_err() {
        return false;
    }
    let mut check: CONTEXT = unsafe { std::mem::zeroed() };
    check.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
    if unsafe { GetThreadContext(GetCurrentThread(), &raw mut check) }.is_err() {
        return false;
    }
    let ok = check.Dr0 == 0x1234_5678 && check.Dr7 == original_dr7;
    check.Dr0 = original_dr0;
    check.Dr7 = original_dr7;
    let _ = unsafe { SetThreadContext(GetCurrentThread(), &raw const check) };
    ok
}

#[expect(
    unsafe_code,
    reason = "Records the data-breakpoint hit and returns EXCEPTION_CONTINUE_EXECUTION"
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
    let context = unsafe { &*context };
    if context.Dr6.trailing_zeros() >= 2 {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let count = HITS.fetch_add(1, Ordering::Relaxed);
    if count == 0 {
        HIT_RIP.store(context.Rip, Ordering::Relaxed);
        HIT_RSP.store(context.Rsp, Ordering::Relaxed);
        HIT_TID.store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
        HIT_DR6.store(context.Dr6, Ordering::Relaxed);
        let mut buffer = [0_u8; 64 * 8];
        let mut got = 0_usize;
        let ok = unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                context.Rsp as *const c_void,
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
    fn dr7_encodes_eight_byte_write_watch() {
        assert_eq!(super::dr7_mask_value(false), (0x000F_0001, 0x0009_0001));
        assert_eq!(super::dr7_mask_value(true), (0x00F0_0005, 0x0099_0005));
    }
}
