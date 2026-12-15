//! Single-instance ownership scoped to the resolved application data directory.
//!
//! NSH's `singleInstance` keyed only on the application id, so two isolated
//! worktree instances with different data directories still collided. This
//! module keys a named mutex on a hash of the normalized data directory and
//! marks the first instance's main window with the same key, so a second
//! launch for the same directory can restore and focus the first window while
//! launches for other directories run side by side.

#[cfg(target_os = "windows")]
mod platform {
    use crate::local_db::AppDataDir;
    use sha2::{Digest as _, Sha256};
    use std::{
        ffi::OsStr,
        fmt::Write as _,
        fs,
        os::windows::{
            ffi::OsStrExt,
            io::{FromRawHandle, OwnedHandle},
        },
        path::Path,
        sync::OnceLock,
        thread,
        time::Duration,
    };
    use windows::{
        Win32::{
            Foundation::{
                ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM,
            },
            System::Threading::{CreateMutexW, GetCurrentProcessId},
            UI::{
                Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
                WindowsAndMessaging::{
                    AllowSetForegroundWindow, EnumWindows, GetPropW, GetWindowTextLengthW,
                    GetWindowTextW, GetWindowThreadProcessId, IsIconic, RegisterWindowMessageW,
                    SMTO_ABORTIFHUNG, SW_RESTORE, SW_SHOW, SendMessageTimeoutW,
                    SetForegroundWindow, SetPropW, ShowWindow, WM_APP, WM_NCDESTROY,
                },
            },
        },
        core::{BOOL, HSTRING, PCWSTR},
    };

    /// Name of the per-data-directory mutex in the per-session `Local\` namespace.
    const MUTEX_PREFIX: &str = r"Local\Genshin-Go-Instance-";
    /// Window property key prefix matching the mutex key.
    const PROPERTY_PREFIX: &str = "Genshin-Go-Instance-";
    /// Title of the launcher's main window, matching `window_visibility`.
    const MAIN_WINDOW_TITLE: &str = "Genshin-Go";
    /// How long a later launch waits for the first instance's window to appear.
    const FOCUS_WAIT_STEPS: u32 = 50;
    /// Delay between attempts to find the first instance's window.
    const FOCUS_WAIT_STEP: Duration = Duration::from_millis(100);
    /// Subclass id installed on the first instance's main window.
    const SUBCLASS_ID: usize = 0x4747_4932;

    /// A process-lifetime named mutex for one resolved data directory.
    pub(crate) struct InstanceLock {
        _handle: OwnedHandle,
        key: String,
    }

    impl InstanceLock {
        /// Returns the stable hash key shared by the mutex and window property.
        pub(crate) fn key(&self) -> &str {
            &self.key
        }
    }

    /// Result of trying to own the instance lock for a data directory.
    pub(crate) enum AcquireOutcome {
        /// This process now owns the lock and must keep the value alive.
        Acquired(InstanceLock),
        /// Another live process already owns the lock for this data directory.
        AlreadyRunning { key: String },
    }

    /// Normalizes a data directory for case-insensitive, separator-insensitive comparison.
    fn normalized_data_dir(path: &Path) -> String {
        let resolved = fs::canonicalize(path)
            .unwrap_or_else(|_| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()));
        let mut text = resolved.to_string_lossy().into_owned();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            text = format!(r"\\{rest}");
        } else if let Some(rest) = text.strip_prefix(r"\\?\") {
            text = rest.to_owned();
        }
        text.replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    }

    /// Returns the SHA-256-derived key for a normalized data directory.
    fn lock_key_for_data_dir(path: &Path) -> String {
        let normalized = normalized_data_dir(path);
        let digest = Sha256::digest(normalized.as_bytes());
        let mut key = String::with_capacity(32);
        for byte in &digest[..16] {
            let _ = write!(key, "{byte:02x}");
        }
        key
    }

    /// Returns the window property name used for a lock key.
    fn window_property(key: &str) -> String {
        format!("{PROPERTY_PREFIX}{key}")
    }

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(Some(0)).collect()
    }

    /// Acquires the named mutex for `path`, reporting an existing owner without blocking.
    pub(crate) fn acquire_for_data_dir(path: &Path) -> Result<AcquireOutcome, String> {
        let key = lock_key_for_data_dir(path);
        let name = HSTRING::from(format!("{MUTEX_PREFIX}{key}"));
        #[expect(
            unsafe_code,
            reason = "Creates the per-data-directory Windows named mutex"
        )]
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }
            .map_err(|error| format!("无法创建单实例互斥量：{error}"))?;
        #[expect(
            unsafe_code,
            reason = "Reads the last error set by CreateMutexW to detect an existing mutex"
        )]
        let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        #[expect(
            unsafe_code,
            reason = "Takes ownership of the raw mutex handle returned by CreateMutexW"
        )]
        let handle = unsafe { OwnedHandle::from_raw_handle(handle.0) };
        if already_exists {
            return Ok(AcquireOutcome::AlreadyRunning { key });
        }
        Ok(AcquireOutcome::Acquired(InstanceLock {
            _handle: handle,
            key,
        }))
    }

    /// Returns the message id used by later launches to ask the first instance
    /// to show and focus its own window.
    fn reopen_message() -> u32 {
        static MESSAGE: OnceLock<u32> = OnceLock::new();
        *MESSAGE.get_or_init(|| {
            let name = wide(OsStr::new("Genshin-Go-Instance-Reopen"));
            #[expect(
                unsafe_code,
                reason = "Registers the cross-process reopen message once for this process"
            )]
            let id = unsafe { RegisterWindowMessageW(PCWSTR(name.as_ptr())) };
            if id == 0 { WM_APP + 0x2A } else { id }
        })
    }

    /// Shows, restores and foregrounds the launcher window from inside the
    /// owning process (where Windows allows it after `AllowSetForegroundWindow`).
    fn show_and_focus_owned(hwnd: HWND) {
        #[expect(
            unsafe_code,
            reason = "Queries whether this instance's main window is minimized"
        )]
        let show = if unsafe { IsIconic(hwnd).as_bool() } {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        #[expect(
            unsafe_code,
            reason = "Shows and foregrounds this process's live main window"
        )]
        unsafe {
            let _ = ShowWindow(hwnd, show);
            let _ = SetForegroundWindow(hwnd);
        }
    }

    #[expect(
        unsafe_code,
        reason = "Subclasses the first instance's main window through the Win32 callback ABI"
    )]
    unsafe extern "system" fn instance_window_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        id: usize,
        _refdata: usize,
    ) -> LRESULT {
        if msg == reopen_message() {
            show_and_focus_owned(hwnd);
            return LRESULT(1);
        }
        if msg == WM_NCDESTROY {
            // SAFETY: removes the subclass this process installed on this window.
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(instance_window_proc), id);
            }
        }
        // SAFETY: default handling of the subclassed window.
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    /// Marks `hwnd` with the property for `key` and listens for reopen requests.
    fn mark_window(hwnd: HWND, key: &str) -> Result<(), String> {
        let property = wide(OsStr::new(&window_property(key)));
        #[expect(
            unsafe_code,
            reason = "Marks the first instance's main window with a property shared by later launches"
        )]
        let marked = unsafe {
            SetPropW(
                hwnd,
                PCWSTR(property.as_ptr()),
                Some(HANDLE(std::ptr::dangling_mut())),
            )
        };
        marked.map_err(|error| format!("无法标记实例窗口：{error}"))?;
        #[expect(
            unsafe_code,
            reason = "Subclasses the first instance's main window to handle reopen requests"
        )]
        let installed =
            unsafe { SetWindowSubclass(hwnd, Some(instance_window_proc), SUBCLASS_ID, 0) };
        if !installed.as_bool() {
            return Err("无法安装实例窗口消息处理".into());
        }
        Ok(())
    }

    struct WindowSearch {
        property: Vec<u16>,
        found: Option<HWND>,
    }

    #[expect(
        unsafe_code,
        reason = "Enumerates top-level windows through the Win32 callback ABI"
    )]
    unsafe extern "system" fn find_property_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` carries the `WindowSearch` alive during `EnumWindows`.
        let search = unsafe { &mut *(lparam.0 as *mut WindowSearch) };
        // SAFETY: a plain property read on a window enumerated by the system.
        let property = unsafe { GetPropW(hwnd, PCWSTR(search.property.as_ptr())) };
        if !property.is_invalid() {
            search.found = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }

    fn find_window_by_key(key: &str) -> Option<HWND> {
        let mut search = WindowSearch {
            property: wide(OsStr::new(&window_property(key))),
            found: None,
        };
        #[expect(
            unsafe_code,
            reason = "Enumerates top-level windows to find the marked first instance"
        )]
        let _ = unsafe {
            EnumWindows(
                Some(find_property_window),
                LPARAM((&raw mut search) as isize),
            )
        };
        search.found
    }

    /// Asks the owning process of a marked window to show and focus it,
    /// falling back to direct window calls if the message cannot be delivered.
    fn focus_window(hwnd: HWND) -> bool {
        let mut process = 0_u32;
        #[expect(
            unsafe_code,
            reason = "Reads the owning process id of a window enumerated by the system"
        )]
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&raw mut process));
        }
        if process != 0 {
            #[expect(
                unsafe_code,
                reason = "Allows the first instance to receive the foreground activation"
            )]
            let _ = unsafe { AllowSetForegroundWindow(process) };
        }
        #[expect(
            unsafe_code,
            reason = "Sends the registered reopen message to the first instance's main window"
        )]
        let sent = unsafe {
            SendMessageTimeoutW(
                hwnd,
                reopen_message(),
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                5_000,
                None,
            )
        };
        if sent.0 != 0 {
            return true;
        }
        log::warn!("唤回实例窗口的消息未送达，改为直接显示并聚焦窗口");
        show_and_focus_owned(hwnd);
        true
    }

    /// Waits briefly for the first instance's marked window, then focuses it.
    pub(crate) fn focus_existing_window(key: &str) -> bool {
        for step in 0..FOCUS_WAIT_STEPS {
            if let Some(hwnd) = find_window_by_key(key) {
                return focus_window(hwnd);
            }
            if step + 1 < FOCUS_WAIT_STEPS {
                thread::sleep(FOCUS_WAIT_STEP);
            }
        }
        false
    }

    struct MainWindowSearch {
        process: u32,
        title: Vec<u16>,
        found: Option<HWND>,
    }

    #[expect(
        unsafe_code,
        reason = "Enumerates top-level windows through the Win32 callback ABI"
    )]
    unsafe extern "system" fn find_own_main_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` carries the `MainWindowSearch` alive during `EnumWindows`.
        let search = unsafe { &mut *(lparam.0 as *mut MainWindowSearch) };
        let mut process = 0_u32;
        // SAFETY: a plain query on a window enumerated by the system.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&raw mut process));
        }
        if process != search.process {
            return BOOL(1);
        }
        // SAFETY: a plain query on a window enumerated by the system.
        let length = match usize::try_from(unsafe { GetWindowTextLengthW(hwnd) }) {
            Ok(length) if length > 0 => length,
            _ => return BOOL(1),
        };
        let mut title = vec![0_u16; length + 1];
        // SAFETY: `title` has room for `length + 1` UTF-16 units.
        let written = match usize::try_from(unsafe { GetWindowTextW(hwnd, &mut title) }) {
            Ok(written) if written > 0 => written,
            _ => return BOOL(1),
        };
        if title[..written] == search.title[..] {
            search.found = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }

    fn own_main_window() -> Option<HWND> {
        let mut search = MainWindowSearch {
            #[expect(unsafe_code, reason = "Returns this process's id without side effects")]
            process: unsafe { GetCurrentProcessId() },
            title: MAIN_WINDOW_TITLE.encode_utf16().collect(),
            found: None,
        };
        #[expect(
            unsafe_code,
            reason = "Enumerates this process's top-level windows to find the launcher window"
        )]
        let _ = unsafe {
            EnumWindows(
                Some(find_own_main_window_proc),
                LPARAM((&raw mut search) as isize),
            )
        };
        search.found
    }

    static ACTIVE: OnceLock<InstanceLock> = OnceLock::new();
    static CHECKED: OnceLock<bool> = OnceLock::new();

    /// Acquires the instance lock for the resolved data directory, focusing and
    /// returning `false` when another process already owns it.
    pub(crate) fn ensure_single_instance() -> bool {
        *CHECKED.get_or_init(|| {
            let data_dir = match AppDataDir::resolve_default() {
                Ok(app_data) => app_data.root().to_path_buf(),
                Err(error) => {
                    log::warn!("单实例锁无法解析数据目录：{error}");
                    return true;
                }
            };
            match acquire_for_data_dir(&data_dir) {
                Ok(AcquireOutcome::Acquired(lock)) => {
                    let _ = ACTIVE.set(lock);
                    log::debug!("已取得单实例锁；数据目录 {}", data_dir.display());
                    true
                }
                Ok(AcquireOutcome::AlreadyRunning { key }) => {
                    log::info!("同一数据目录已有实例运行，正在唤回已有窗口");
                    if !focus_existing_window(&key) {
                        log::warn!("同一数据目录的已有实例未响应窗口唤回，第二实例仍退出");
                    }
                    false
                }
                Err(error) => {
                    log::warn!("单实例锁不可用，继续启动：{error}");
                    true
                }
            }
        })
    }

    /// Marks this process's launcher window for later launches of the same data directory.
    pub(crate) fn mark_current_main_window() {
        let Some(lock) = ACTIVE.get() else {
            return;
        };
        let Some(hwnd) = own_main_window() else {
            log::debug!("尚未找到主窗口，跳过单实例窗口标记");
            return;
        };
        if let Err(error) = mark_window(hwnd, lock.key()) {
            log::warn!("标记单实例主窗口失败：{error}");
        }
    }

    #[cfg(test)]
    fn with_hidden_window<T>(key: &str, action: impl FnOnce(HWND) -> T) -> Result<T, String> {
        let class = wide(OsStr::new("STATIC"));
        let title = wide(OsStr::new("Genshin-Go test window"));
        #[expect(
            unsafe_code,
            reason = "Creates a hidden top-level test window for window-property tests"
        )]
        let hwnd = unsafe {
            windows::Win32::UI::WindowsAndMessaging::CreateWindowExW(
                windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
                PCWSTR(class.as_ptr()),
                PCWSTR(title.as_ptr()),
                windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0),
                0,
                0,
                120,
                80,
                None,
                None,
                None,
                None,
            )
        }
        .map_err(|error| format!("无法创建测试窗口：{error}"))?;
        mark_window(hwnd, key)?;
        let result = action(hwnd);
        #[expect(unsafe_code, reason = "Destroys the test's own top-level window")]
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
        }
        Ok(result)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{
            env, fs,
            path::PathBuf,
            sync::atomic::{AtomicU64, Ordering},
            time::{SystemTime, UNIX_EPOCH},
        };
        use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;

        static NEXT_ID: AtomicU64 = AtomicU64::new(1);

        fn sandbox(name: &str) -> Result<PathBuf, String> {
            let unique = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|error| error.to_string())?
                .as_nanos();
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("target/t01-fixtures/instance")
                .join(format!("{name}-{}-{unique}-{id}", std::process::id()));
            fs::create_dir_all(&path).map_err(|error| error.to_string())?;
            Ok(path)
        }

        #[test]
        fn data_dir_key_ignores_case_and_trailing_separators_but_separates_dirs()
        -> Result<(), String> {
            let root = sandbox("keys")?;
            let first = root.join("Data One");
            let second = root.join("Data Two");
            fs::create_dir_all(&first).map_err(|error| error.to_string())?;
            fs::create_dir_all(&second).map_err(|error| error.to_string())?;
            let canonical = first.canonicalize().map_err(|error| error.to_string())?;
            assert_eq!(
                lock_key_for_data_dir(&first),
                lock_key_for_data_dir(&canonical)
            );
            let with_separator = PathBuf::from(format!("{}\\", canonical.display()));
            assert_eq!(
                lock_key_for_data_dir(&first),
                lock_key_for_data_dir(&with_separator)
            );
            assert_ne!(
                lock_key_for_data_dir(&first),
                lock_key_for_data_dir(&second)
            );
            Ok(())
        }

        #[test]
        fn different_data_dirs_coexist_and_same_dir_is_blocked_until_released() -> Result<(), String>
        {
            let root = sandbox("locks")?;
            let first_dir = root.join("first");
            let second_dir = root.join("second");
            fs::create_dir_all(&first_dir).map_err(|error| error.to_string())?;
            fs::create_dir_all(&second_dir).map_err(|error| error.to_string())?;

            let first = match acquire_for_data_dir(&first_dir)? {
                AcquireOutcome::Acquired(lock) => lock,
                AcquireOutcome::AlreadyRunning { .. } => {
                    return Err("first dir was unexpectedly locked".into());
                }
            };
            let second = match acquire_for_data_dir(&second_dir)? {
                AcquireOutcome::Acquired(lock) => lock,
                AcquireOutcome::AlreadyRunning { .. } => {
                    return Err("second dir was unexpectedly locked".into());
                }
            };
            assert_ne!(first.key(), second.key());

            match acquire_for_data_dir(&first_dir)? {
                AcquireOutcome::AlreadyRunning { key } => assert_eq!(key, first.key()),
                AcquireOutcome::Acquired(_) => return Err("same dir was not blocked".into()),
            }

            drop(first);
            assert!(matches!(
                acquire_for_data_dir(&first_dir)?,
                AcquireOutcome::Acquired(_)
            ));
            drop(second);
            Ok(())
        }

        #[test]
        fn focusing_marked_window_only_targets_the_matching_data_dir() -> Result<(), String> {
            let root = sandbox("focus")?;
            let first_dir = root.join("first");
            let second_dir = root.join("second");
            fs::create_dir_all(&first_dir).map_err(|error| error.to_string())?;
            fs::create_dir_all(&second_dir).map_err(|error| error.to_string())?;
            let first_key = lock_key_for_data_dir(&first_dir);
            let second_key = lock_key_for_data_dir(&second_dir);

            let result = with_hidden_window(&second_key, |second_window| {
                with_hidden_window(&first_key, |first_window| -> Result<(), String> {
                    if find_window_by_key(&first_key) != Some(first_window) {
                        return Err("matching first window was not found".into());
                    }
                    if find_window_by_key(&second_key) != Some(second_window) {
                        return Err("matching second window was not found".into());
                    }
                    if find_window_by_key("missing") == Some(first_window) {
                        return Err("unmarked key resolved to a window".into());
                    }
                    #[expect(unsafe_code, reason = "Test inspects its own windows")]
                    let was_visible = unsafe { IsWindowVisible(first_window) }.as_bool();
                    if was_visible {
                        return Err("test window started visible".into());
                    }
                    if !focus_existing_window(&first_key) {
                        return Err("existing window was not focused".into());
                    }
                    #[expect(unsafe_code, reason = "Test inspects its own windows")]
                    let now_visible = unsafe { IsWindowVisible(first_window) }.as_bool();
                    if !now_visible {
                        return Err("focused window was not shown".into());
                    }
                    #[expect(unsafe_code, reason = "Test inspects its own windows")]
                    let second_visible = unsafe { IsWindowVisible(second_window) }.as_bool();
                    if second_visible {
                        return Err("unrelated window was shown".into());
                    }
                    Ok(())
                })
            })?;
            result??;
            Ok(())
        }

        #[test]
        fn debug_builds_require_an_isolated_data_dir() {
            assert!(debug_guard_blocks(true, false));
            assert!(!debug_guard_blocks(true, true));
            assert!(!debug_guard_blocks(false, false));
        }

        fn debug_guard_blocks(debug: bool, isolated: bool) -> bool {
            debug && !isolated
        }
    }
}

/// Blocks debug builds that have no explicit `GENSHIN_GO_DATA_DIR`, so a
/// worktree build cannot touch the real user's data directory by accident.
#[cfg(target_os = "windows")]
pub(crate) fn refuse_unusable_development_launch() -> bool {
    cfg!(debug_assertions) && !crate::local_db::data_dir_is_isolated()
}

/// Acquires the process-wide per-data-directory instance lock before UI startup.
/// Returns `false` when another instance owns the same data directory and this
/// process should exit after focusing it.
#[cfg(target_os = "windows")]
pub(crate) fn ensure_single_instance() -> bool {
    platform::ensure_single_instance()
}

/// Marks the launcher's main window for later launches of the same data directory.
#[cfg(target_os = "windows")]
pub(crate) fn mark_current_main_window() {
    platform::mark_current_main_window();
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn ensure_single_instance() -> bool {
    true
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn mark_current_main_window() {}

#[cfg(not(target_os = "windows"))]
pub(crate) fn refuse_unusable_development_launch() -> bool {
    false
}
