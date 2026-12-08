//! Windows DLL entry point that starts the agent on a worker thread.

use std::{ffi::c_void, thread, time::Duration};

use windows::{
    Win32::{
        Foundation::{HINSTANCE, TRUE},
        System::Threading::{CreateThread, LPTHREAD_START_ROUTINE, THREAD_CREATION_FLAGS},
    },
    core::BOOL,
};

const DLL_PROCESS_ATTACH: u32 = 1;
const DLL_PROCESS_DETACH: u32 = 0;

/// Windows DLL entry point.
///
/// The game loader calls this while holding the loader lock, so the agent only
/// spawns a worker thread here; all pipe and snapshot work happens after the
/// lock is released. On process detach the worker is told to stop accepting or
/// executing further launcher commands before the client tears the DLL down.
#[unsafe(no_mangle)]
#[expect(
    unsafe_code,
    reason = "DllMain is a Win32 entry point and CreateThread starts the agent worker"
)]
pub extern "system" fn DllMain(_instance: HINSTANCE, reason: u32, _reserved: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        let start: LPTHREAD_START_ROUTINE = Some(agent_thread);
        let thread = unsafe { CreateThread(None, 0, start, None, THREAD_CREATION_FLAGS(0), None) };
        if thread.is_err() {
            return BOOL(0);
        }
    } else if reason == DLL_PROCESS_DETACH {
        crate::server::request_shutdown();
    }
    TRUE
}

#[expect(
    unsafe_code,
    reason = "CreateThread requires an unsafe extern callback signature"
)]
unsafe extern "system" fn agent_thread(_parameter: *mut c_void) -> u32 {
    // The pipe runtime allocates and locks, so wait until the loader lock is
    // released before starting it.
    thread::sleep(Duration::from_millis(250));
    let _ = crate::server::run();
    0
}
