//! Native show/hide for the launcher's main window.
//!
//! NSH's window model keeps the app root's window outside `WindowRef`
//! requests, so hiding it for the tray needs the platform window directly.
//! The helper finds this process's titled top-level window and shows or hides
//! it without changing the modes the window manager keeps.

#[cfg(target_os = "windows")]
mod platform {
    use windows::Win32::{
        Foundation::{HWND, LPARAM},
        System::Threading::GetCurrentProcessId,
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
            SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
        },
    };

    use windows::core::BOOL;

    const TITLE: &str = "Genshin-Go";

    struct Search {
        process: u32,
        title: Vec<u16>,
        found: Option<HWND>,
    }

    #[expect(
        unsafe_code,
        reason = "Enumerates this process's windows through the Win32 callback ABI"
    )]
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` carries the `Search` passed to `EnumWindows` below,
        // which outlives the enumeration.
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let mut process = 0_u32;
        // SAFETY: a plain query with a local out value.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&raw mut process));
        }
        if process != search.process {
            return BOOL(1);
        }
        // SAFETY: a plain query on a window the system enumerated.
        let length = unsafe { GetWindowTextLengthW(hwnd) };
        let Ok(length) = usize::try_from(length) else {
            return BOOL(1);
        };
        if length == 0 {
            return BOOL(1);
        }
        let mut title = vec![0_u16; length + 1];
        // SAFETY: `title` has room for `length + 1` UTF-16 units.
        let written = unsafe { GetWindowTextW(hwnd, &mut title) };
        let Ok(written) = usize::try_from(written) else {
            return BOOL(1);
        };
        if written > 0 && title[..written] == search.title[..] {
            search.found = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }

    #[expect(
        unsafe_code,
        reason = "Enumerates this process's top-level windows to find the launcher window"
    )]
    fn main_window() -> Result<HWND, String> {
        let mut search = Search {
            // SAFETY: returns the current process id without side effects.
            process: unsafe { GetCurrentProcessId() },
            title: TITLE.encode_utf16().collect(),
            found: None,
        };
        // SAFETY: `visit` reads the `Search` that outlives this call. A
        // `FALSE` result with `found` set is the callback stopping on the
        // match, not a failed enumeration.
        let _ = unsafe { EnumWindows(Some(visit), LPARAM((&raw mut search) as isize)) };
        search
            .found
            .ok_or_else(|| "未找到 Genshin-Go 主窗口".to_owned())
    }

    #[expect(unsafe_code, reason = "Hides the launcher's top-level window")]
    pub(super) fn hide_main_window() -> Result<(), String> {
        let hwnd = main_window()?;
        // SAFETY: a plain call on a live top-level window of this process.
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        Ok(())
    }

    #[expect(
        unsafe_code,
        reason = "Shows, restores and foregrounds the launcher's top-level window"
    )]
    pub(super) fn show_main_window() -> Result<(), String> {
        let hwnd = main_window()?;
        // SAFETY: plain calls on a live top-level window of this process.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let _ = SetForegroundWindow(hwnd);
        }
        Ok(())
    }
}

#[cfg(target_os = "windows")]
pub(super) fn hide_main_window() -> Result<(), String> {
    platform::hide_main_window()
}

#[cfg(target_os = "windows")]
pub(super) fn show_main_window() -> Result<(), String> {
    platform::show_main_window()
}

#[cfg(not(target_os = "windows"))]
pub(super) fn hide_main_window() -> Result<(), String> {
    Err("当前平台不支持隐藏主窗口".into())
}

#[cfg(not(target_os = "windows"))]
pub(super) fn show_main_window() -> Result<(), String> {
    Err("当前平台不支持显示主窗口".into())
}
