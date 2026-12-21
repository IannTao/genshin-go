use super::elevation::{AcceptError, Handshake};
use crate::launcher::{ElevatedRestartError, GameProcess, PlaytimeSample};
use std::{
    ffi::{OsStr, OsString},
    mem::size_of,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime},
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, ERROR_NO_MORE_FILES, HANDLE, WAIT_OBJECT_0},
        System::{
            Com::{
                COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            RemoteDesktop::ProcessIdToSessionId,
            Threading::{INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
            WindowsProgramming::QueryUnbiasedInterruptTimePrecise,
        },
        UI::{
            Shell::{
                SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
                ShellExecuteExW,
            },
            WindowsAndMessaging::{SHOW_WINDOW_CMD, SW_HIDE, SW_SHOWNORMAL},
        },
    },
    core::PCWSTR,
};

static SUPPORTS_SELF_ELEVATION: AtomicBool = AtomicBool::new(false);
static LAUNCHED_VIA_HANDOFF: AtomicBool = AtomicBool::new(false);
static LAUNCHED_AT_LOGIN: AtomicBool = AtomicBool::new(false);

/// Hidden argument added to the login item's Run command so a logon start can
/// stay non-elevated without creating a scheduled task or elevated registration.
pub(super) const LOGIN_START_FLAG: &str = "--internal-login-start";

/// Hidden argument of the elevated launcher instance: carries the previous
/// launcher's PID so the new process waits for it to release the single-instance
/// lock before showing its window. Original command-line arguments follow.
const HANDOFF_FLAG: &str = "--internal-elevated-handoff";
/// Hidden argument carrying an isolated `GENSHIN_GO_DATA_DIR` across `runas`,
/// whose elevated token otherwise starts with the user's default environment.
const HANDOFF_DATA_DIR_FLAG: &str = "--internal-elevated-data-dir";

fn handoff_data_dir_from_args(mut args: impl Iterator<Item = OsString>) -> Option<OsString> {
    if args.next().as_deref() != Some(OsStr::new(HANDOFF_FLAG)) {
        return None;
    }
    let _parent_pid = args.next()?;
    if args.next().as_deref() != Some(OsStr::new(HANDOFF_DATA_DIR_FLAG)) {
        return None;
    }
    args.next()
}

fn process_handoff_data_dir() -> Option<OsString> {
    let mut args = std::env::args_os();
    let _executable = args.next();
    handoff_data_dir_from_args(args)
}

/// Applies the elevated hand-off data directory before logging or settings are
/// resolved. Normal launches do nothing.
pub(super) fn prepare_desktop_environment() {
    if let Some(directory) = process_handoff_data_dir() {
        #[expect(
            unsafe_code,
            reason = "Sets the isolated data-directory environment inherited through hand-off"
        )]
        unsafe {
            std::env::set_var("GENSHIN_GO_DATA_DIR", directory);
        }
    }
}

/// Blocks debug builds that lack an isolated data directory before logging or
/// UI startup; the caller exits with the returned code.
pub(super) fn prepare_desktop_guard() -> Option<i32> {
    if crate::instance::refuse_unusable_development_launch() {
        eprintln!(
            "开发构建必须通过 ./scripts/dev-launch.ps1 启动，或显式设置绝对路径的 GENSHIN_GO_DATA_DIR；拒绝使用默认用户数据目录。"
        );
        Some(2)
    } else {
        None
    }
}

/// Handles hidden elevated-helper arguments before desktop UI initialization or
/// marks this executable as supporting self-elevated helper invocations.
pub(super) fn prepare_desktop_host() -> Option<i32> {
    prepare_desktop_environment();
    let mut args = std::env::args_os();
    let _executable = args.next();
    let mut mode = args.next();
    if mode.as_deref() == Some(OsStr::new(LOGIN_START_FLAG)) {
        LAUNCHED_AT_LOGIN.store(true, Ordering::Release);
        mode = args.next();
    }
    if mode.as_deref() == Some(OsStr::new("--internal-inject-launch")) {
        let code = match helper_arguments(args) {
            Some((port, token)) => super::inject::run_helper_cli(port, &token),
            None => 2,
        };
        return Some(code);
    }
    if mode.as_deref() == Some(OsStr::new(HANDOFF_FLAG)) {
        let parent = args
            .next()
            .and_then(|value| value.to_str()?.parse::<u32>().ok());
        let Some(pid) = parent.filter(|pid| *pid != 0) else {
            return Some(2);
        };
        LAUNCHED_VIA_HANDOFF.store(true, Ordering::Release);
        wait_for_process_exit(pid);
        return None;
    }
    if mode.as_deref() == Some(OsStr::new("--internal-capture-launch")) {
        let code = match helper_arguments(args) {
            Some((port, token)) => super::capture_helper::run(port, &token),
            None => 2,
        };
        return Some(code);
    }
    if mode.as_deref() == Some(OsStr::new(crate::app_update::HELPER_FLAG)) {
        let code = match update_helper_arguments(args) {
            Some((parent_pid, archive)) => crate::app_update::run_helper(parent_pid, &archive),
            None => 2,
        };
        return Some(code);
    }
    None
}

/// Enables self-elevation for this process.
///
/// Only the real desktop entries (the direct `main.rs` and the NSH-generated
/// Windows runners through `#[native_components(windows)]`) call this before
/// the UI mounts. The NSH headless test runner links the app crate and calls
/// `#[native_module]` (which handles hidden helper arguments above) but never
/// the desktop startup hook, so `restart_elevated` and helper elevation stay
/// unsupported there and can never raise a Windows UAC prompt.
pub(super) fn enable_self_elevation() {
    SUPPORTS_SELF_ELEVATION.store(true, Ordering::Release);
}

/// Reports whether this process was started by a real desktop entry that may
/// request Windows elevation.
pub(super) fn self_elevation_supported() -> bool {
    SUPPORTS_SELF_ELEVATION.load(Ordering::Acquire)
}

/// Takes the per-data-directory instance lock before the UI opens; a second
/// launch for the same data directory focuses the first and exits with code 0.
pub(super) fn prepare_desktop_instance() -> Option<i32> {
    if crate::instance::ensure_single_instance() {
        None
    } else {
        Some(0)
    }
}

/// Reports whether this process was started by the elevated hand-off helper path.
pub(super) fn launched_via_handoff() -> bool {
    LAUNCHED_VIA_HANDOFF.load(Ordering::Acquire)
}

/// Reports whether this process was started by the Windows login item.
pub(super) fn launched_at_login() -> bool {
    LAUNCHED_AT_LOGIN.load(Ordering::Acquire)
}

/// Parses the `<parent-pid> <archive>` payload of the update helper.
fn update_helper_arguments(mut args: impl Iterator<Item = OsString>) -> Option<(u32, PathBuf)> {
    let parent_pid = args.next()?.to_str()?.parse::<u32>().ok()?;
    if parent_pid == 0 {
        return None;
    }
    let archive = PathBuf::from(args.next()?);
    if archive.as_os_str().is_empty() || args.next().is_some() {
        return None;
    }
    Some((parent_pid, archive))
}

/// Parses the shared `<port> <token>` payload of a self-elevated helper.
fn helper_arguments(mut args: impl Iterator<Item = OsString>) -> Option<(u16, String)> {
    let port = args.next()?.to_str()?.parse::<u16>().ok()?;
    let token = args.next()?.to_str()?.to_owned();
    if args.next().is_some() || !valid_token(&token) {
        return None;
    }
    Some((port, token))
}

fn valid_token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
}

pub(super) fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(Some(0)).collect()
}

#[expect(
    unsafe_code,
    reason = "Passes live shell strings and owns the returned process handle"
)]
fn execute(
    program: &Path,
    directory: &Path,
    verb: &str,
    parameters: Option<&str>,
    show: SHOW_WINDOW_CMD,
) -> windows::core::Result<Option<OwnedHandle>> {
    let file = wide(program.as_os_str());
    let directory = wide(directory.as_os_str());
    let verb = wide(OsStr::new(verb));
    let parameters = parameters.map(|value| wide(OsStr::new(value)));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: u32::try_from(size_of::<SHELLEXECUTEINFOW>()).unwrap_or_default(),
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: parameters
            .as_ref()
            .map_or(PCWSTR::null(), |value| PCWSTR(value.as_ptr())),
        lpDirectory: PCWSTR(directory.as_ptr()),
        nShow: show.0,
        ..Default::default()
    };
    // Balance successful COM initializations, including S_FALSE on the UI thread.
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let result = ShellExecuteExW(&raw mut info);
        if initialized.is_ok() {
            CoUninitialize();
        }
        result?;
        Ok((!info.hProcess.is_invalid()).then(|| OwnedHandle::from_raw_handle(info.hProcess.0)))
    }
}

pub(super) fn launch_game(directory: &Path) -> Result<Option<GameProcess>, String> {
    execute(
        &directory.join("YuanShen.exe"),
        directory,
        "open",
        None,
        SW_SHOWNORMAL,
    )
    .map(|process| process.map(|handle| Box::new(move || running(&handle)) as GameProcess))
    .map_err(|error| format!("Windows 未能启动游戏（{error}），请检查权限或在系统提示中允许启动"))
}

pub(super) fn open_directory(directory: &Path) -> Result<(), String> {
    execute(directory, directory, "open", None, SW_SHOWNORMAL)
        .map(drop)
        .map_err(|error| format!("无法打开插件文件夹（{error}）"))
}

pub(super) fn open_url(url: &str) -> Result<(), String> {
    execute(Path::new(url), Path::new("."), "open", None, SW_SHOWNORMAL)
        .map(drop)
        .map_err(|error| format!("无法打开浏览器（{error}）"))
}

#[expect(
    unsafe_code,
    reason = "Checks an owned Windows process handle without blocking"
)]
fn running(process: &OwnedHandle) -> bool {
    unsafe { WaitForSingleObject(HANDLE(process.as_raw_handle()), 0) != WAIT_OBJECT_0 }
}

#[expect(
    unsafe_code,
    reason = "Enumerates process names with an owned snapshot and an initialized output buffer"
)]
fn process_running(name: &str) -> windows::core::Result<bool> {
    let mut entry = PROCESSENTRY32W {
        dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or_default(),
        ..Default::default()
    };
    unsafe {
        let mut current_session = 0;
        ProcessIdToSessionId(std::process::id(), &raw mut current_session)?;
        let snapshot =
            OwnedHandle::from_raw_handle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?.0);
        let handle = HANDLE(snapshot.as_raw_handle());
        Process32FirstW(handle, &raw mut entry)?;
        loop {
            let end = entry
                .szExeFile
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(entry.szExeFile.len());
            if OsString::from_wide(&entry.szExeFile[..end]).eq_ignore_ascii_case(name) {
                let mut session = 0;
                if ProcessIdToSessionId(entry.th32ProcessID, &raw mut session).is_ok()
                    && session == current_session
                {
                    return Ok(true);
                }
            }
            if let Err(error) = Process32NextW(handle, &raw mut entry) {
                return if error.code() == ERROR_NO_MORE_FILES.to_hresult() {
                    Ok(false)
                } else {
                    Err(error)
                };
            }
        }
    }
}

/// Reports whether a local `YuanShen.exe` process in this session is alive.
pub(super) fn game_running() -> Result<bool, String> {
    process_running("YuanShen.exe").map_err(|error| format!("无法检查原神进程：{error}"))
}

/// Samples whether the local game client is alive and both system clocks.
#[expect(
    unsafe_code,
    reason = "Windows unbiased interrupt time takes no arguments and returns a count by value"
)]
pub(super) fn playtime_sample() -> Result<PlaytimeSample, String> {
    let running =
        process_running("YuanShen.exe").map_err(|error| format!("无法检查原神进程：{error}"))?;
    let ticks = unsafe { QueryUnbiasedInterruptTimePrecise() };
    Ok(PlaytimeSample {
        running,
        wall_clock: SystemTime::now(),
        active: Duration::from_nanos(ticks.saturating_mul(100)),
    })
}

fn elevate_self(
    parameters: &str,
    unsupported: &str,
    cancelled: &str,
    failure_prefix: &str,
) -> Result<Option<OwnedHandle>, String> {
    if !SUPPORTS_SELF_ELEVATION.load(Ordering::Acquire) {
        return Err(unsupported.to_owned());
    }
    let exe = std::env::current_exe().map_err(|error| format!("无法获取启动器路径：{error}"))?;
    let directory = exe.parent().unwrap_or_else(|| Path::new("."));
    execute(&exe, directory, "runas", Some(parameters), SW_HIDE).map_err(|error| {
        if error.code() == ERROR_CANCELLED.to_hresult() {
            cancelled.to_owned()
        } else {
            format!("{failure_prefix}（{error}）")
        }
    })
}

fn elevate_inject_helper(port: u16, token: &str) -> Result<Option<OwnedHandle>, String> {
    elevate_self(
        &format!("--internal-inject-launch {port} {token}"),
        "当前运行方式不支持管理员插件注入",
        "已取消管理员权限请求",
        "无法请求管理员权限启动游戏",
    )
}

/// One planned `ShellExecute runas` self-restart.
#[derive(Debug, PartialEq, Eq)]
struct ElevatedLaunchPlan {
    program: PathBuf,
    directory: PathBuf,
    parameters: String,
}

/// Quotes one Windows command-line argument for `ShellExecute` parameters.
fn quote_windows_arg(arg: &OsStr) -> String {
    let value = arg.to_string_lossy();
    if !value.is_empty() && !value.chars().any(|ch| ch.is_whitespace() || ch == '"') {
        return value.into_owned();
    }
    let mut quoted = String::from("\"");
    let mut backslashes = 0_usize;
    for ch in value.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                quoted.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                quoted.push('"');
                backslashes = 0;
            }
            _ => {
                quoted.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
                quoted.push(ch);
            }
        }
    }
    quoted.extend(std::iter::repeat_n('\\', backslashes * 2));
    quoted.push('"');
    quoted
}

/// Builds the hidden hand-off parameters carrying the original command line.
fn elevated_handoff_parameters(
    parent_pid: u32,
    data_dir: Option<&OsStr>,
    args: &[OsString],
) -> String {
    let mut parts = vec![HANDOFF_FLAG.to_owned(), parent_pid.to_string()];
    if let Some(directory) = data_dir {
        parts.push(HANDOFF_DATA_DIR_FLAG.to_owned());
        parts.push(quote_windows_arg(directory));
    }
    parts.extend(args.iter().map(|arg| quote_windows_arg(arg.as_os_str())));
    parts.join(" ")
}

fn elevated_handoff_plan(
    program: PathBuf,
    working_directory: Option<PathBuf>,
    parent_pid: u32,
    data_dir: Option<&OsStr>,
    args: &[OsString],
) -> ElevatedLaunchPlan {
    let directory = working_directory.unwrap_or_else(|| {
        program
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
    });
    ElevatedLaunchPlan {
        parameters: elevated_handoff_parameters(parent_pid, data_dir, args),
        program,
        directory,
    }
}

/// Restarts this launcher with administrator rights through the same `runas`
/// channel used by the repair prompt, preserving the original command line and
/// working directory.
///
/// The old instance stays alive while the UAC prompt is open. Only after
/// Windows creates the elevated process does the caller quit; the new process
/// waits for this PID to exit before taking the single-instance lock.
pub(super) fn restart_elevated() -> Result<(), ElevatedRestartError> {
    if !SUPPORTS_SELF_ELEVATION.load(Ordering::Acquire) {
        return Err(ElevatedRestartError::Unsupported);
    }
    let exe = std::env::current_exe()
        .map_err(|error| ElevatedRestartError::Failed(format!("无法获取启动器路径（{error}）")))?;
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let data_dir = std::env::var_os("GENSHIN_GO_DATA_DIR");
    let plan = elevated_handoff_plan(
        exe,
        std::env::current_dir().ok(),
        std::process::id(),
        data_dir.as_deref(),
        &args,
    );
    execute(
        &plan.program,
        &plan.directory,
        "runas",
        Some(&plan.parameters),
        SW_SHOWNORMAL,
    )
    .map(drop)
    .map_err(|error| {
        if error.code() == ERROR_CANCELLED.to_hresult() {
            ElevatedRestartError::Cancelled
        } else {
            log::warn!("以管理员身份重启启动器失败：{error}");
            ElevatedRestartError::Failed(format!("无法请求管理员权限（{error}）"))
        }
    })
}

/// Waits for the previous launcher process to exit so its single-instance lock
/// is released before this elevated instance starts the UI.
fn wait_for_process_exit(parent_pid: u32) {
    #[expect(
        unsafe_code,
        reason = "Waits on an owned process handle for the previous launcher to exit"
    )]
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, parent_pid) {
            let handle = OwnedHandle::from_raw_handle(handle.0);
            let _ = WaitForSingleObject(HANDLE(handle.as_raw_handle()), INFINITE);
        }
    }
}

pub(super) fn elevate_capture_helper(
    port: u16,
    token: &str,
) -> Result<Option<OwnedHandle>, String> {
    elevate_self(
        &format!("--internal-capture-launch {port} {token}"),
        "当前运行方式不支持管理员内置抓包",
        "已取消内置抓包管理员权限请求",
        "无法启动内置抓包监听",
    )
}

fn plugin_accept_error(error: AcceptError) -> String {
    match error {
        AcceptError::Channel(error) => format!("插件注入握手通道失败：{error}"),
        AcceptError::Spawn(error) => format!("无法发起管理员权限请求：{error}"),
        AcceptError::Thread => "无法完成管理员权限请求".into(),
        AcceptError::Launch(error) => error,
        AcceptError::Timeout => "等待提权注入服务响应超时".into(),
        AcceptError::EarlyExit => "提权注入辅助进程在连接前退出".into(),
    }
}

pub(super) async fn launch_game_with_plugins(
    directory: PathBuf,
    plugins: Vec<PathBuf>,
) -> Result<Option<GameProcess>, String> {
    let validated = super::validate_installation(&directory)?;
    if super::inject::is_process_elevated() {
        let handle = tokio::task::spawn_blocking(move || {
            super::inject::launch_suspended_and_inject(&validated, &plugins)
        })
        .await
        .map_err(|_| "插件注入启动任务意外停止".to_owned())??;
        return Ok(Some(Box::new(move || running(&handle)) as GameProcess));
    }
    run_elevated_injection(validated, plugins).await
}

async fn run_elevated_injection(
    validated: PathBuf,
    plugins: Vec<PathBuf>,
) -> Result<Option<GameProcess>, String> {
    let channel_error = |error| format!("插件注入握手通道失败：{error}");
    let handshake = Handshake::bind("插件注入握手通道失败：").await?;
    let (mut stream, token) = handshake
        .accept(
            "plugin-inject-elevation",
            |port, token| elevate_inject_helper(port, &token),
            Duration::from_secs(15),
        )
        .await
        .map_err(plugin_accept_error)?;

    let plugin_count = plugins.len();
    let request = super::inject::InjectRequest {
        directory: validated,
        plugins,
        parent_pid: std::process::id(),
    };
    let payload = format!(
        "{token}\n{}\n",
        serde_json::to_string(&request).map_err(|error| error.to_string())?
    );
    stream
        .write_all(payload.as_bytes())
        .await
        .map_err(channel_error)?;
    stream.flush().await.map_err(channel_error)?;

    let mut reader = BufReader::new(stream);
    let mut response_line = String::new();
    let response_timeout = Duration::from_secs(
        30_u64.saturating_add(u64::try_from(plugin_count).unwrap_or(1).saturating_mul(45)),
    );
    let read_bytes = tokio::time::timeout(response_timeout, reader.read_line(&mut response_line))
        .await
        .map_err(|_| "等待插件注入结果超时".to_owned())?
        .map_err(channel_error)?;
    if read_bytes == 0 {
        return Err("提权注入辅助进程未返回结果".into());
    }
    let response: super::inject::InjectResponse =
        serde_json::from_str(response_line.trim_start_matches('\u{feff}'))
            .map_err(|error| format!("解析插件注入结果失败：{error}"))?;
    if !response.ok {
        return Err(response.error.unwrap_or_else(|| "插件注入启动失败".into()));
    }
    Ok(super::inject::wrap_raw_process_handle(response.handle)
        .map(|handle| Box::new(move || running(&handle)) as GameProcess))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_arguments_require_port_token_and_no_extras() {
        let parse =
            |values: &[&str]| helper_arguments(values.iter().map(|value| OsString::from(*value)));
        assert_eq!(parse(&["1234", "ab-cd"]), Some((1234, "ab-cd".to_owned())));
        assert_eq!(parse(&["1234"]), None);
        assert_eq!(parse(&["70000", "ab"]), None);
        assert_eq!(parse(&["1234", ""]), None);
        assert_eq!(parse(&["1234", "ab", "extra"]), None);
        assert_eq!(parse(&["1234", "not a token"]), None);
    }

    #[test]
    fn update_helper_arguments_require_pid_and_archive_only() {
        let parse = |values: &[&str]| {
            update_helper_arguments(values.iter().map(|value| OsString::from(*value)))
        };
        assert_eq!(
            parse(&["1234", "C:\\Genshin-Go\\updates\\1.0.1.zip"]),
            Some((1234, PathBuf::from("C:\\Genshin-Go\\updates\\1.0.1.zip")))
        );
        assert_eq!(parse(&["0", "1.0.1.zip"]), None);
        assert_eq!(parse(&["1234"]), None);
        assert_eq!(parse(&["x", "1.0.1.zip"]), None);
        assert_eq!(parse(&["1234", ""]), None);
        assert_eq!(parse(&["1234", "1.0.1.zip", "extra"]), None);
    }

    #[test]
    fn elevated_plan_preserves_original_arguments_and_working_directory() {
        let args = vec![
            OsString::from("--data-dir"),
            OsString::from(r"C:\Users\测试 用户\Genshin-Go"),
            OsString::from(r#"say "hi""#),
            OsString::from(r"D:\trailing\"),
            OsString::from(""),
        ];
        let plan = elevated_handoff_plan(
            PathBuf::from(r"C:\Apps\Genshin-Go\Genshin-Go.exe"),
            Some(PathBuf::from(r"D:\Working Folder")),
            4242,
            Some(OsStr::new(r"E:\Isolated Data")),
            &args,
        );
        assert_eq!(plan.directory, PathBuf::from(r"D:\Working Folder"));
        assert_eq!(
            plan.parameters,
            r#"--internal-elevated-handoff 4242 --internal-elevated-data-dir "E:\Isolated Data" --data-dir "C:\Users\测试 用户\Genshin-Go" "say \"hi\"" D:\trailing\ """#
        );

        let fallback = elevated_handoff_plan(
            PathBuf::from(r"C:\Apps\Genshin-Go\Genshin-Go.exe"),
            None,
            7,
            None,
            &[],
        );
        assert_eq!(fallback.directory, PathBuf::from(r"C:\Apps\Genshin-Go"));
        assert_eq!(fallback.parameters, "--internal-elevated-handoff 7");
    }

    #[test]
    fn windows_argument_quoting_matches_common_argv_rules() {
        assert_eq!(quote_windows_arg(OsStr::new("plain")), "plain");
        assert_eq!(quote_windows_arg(OsStr::new("two words")), "\"two words\"");
        assert_eq!(quote_windows_arg(OsStr::new("")), "\"\"");
        assert_eq!(quote_windows_arg(OsStr::new(r"a\b")), r"a\b");
        assert_eq!(quote_windows_arg(OsStr::new(r"a b\")), r#""a b\\""#);
        assert_eq!(quote_windows_arg(OsStr::new(r#"a"b"#)), r#""a\"b""#);
    }

    #[test]
    fn handoff_data_dir_is_read_before_original_arguments() {
        let parse = |values: &[&str]| handoff_data_dir_from_args(values.iter().map(OsString::from));
        assert_eq!(
            parse(&[
                "--internal-elevated-handoff",
                "42",
                "--internal-elevated-data-dir",
                r"C:\Isolated Data",
                "--original",
            ]),
            Some(OsString::from(r"C:\Isolated Data"))
        );
        assert_eq!(
            parse(&["--internal-elevated-handoff", "42", "--original"]),
            None
        );
        assert_eq!(parse(&["--other", "42"]), None);
    }

    #[test]
    fn maps_plugin_handshake_errors_to_existing_messages() {
        assert_eq!(
            plugin_accept_error(AcceptError::Channel("x".into())),
            "插件注入握手通道失败：x"
        );
        assert_eq!(
            plugin_accept_error(AcceptError::Spawn("x".into())),
            "无法发起管理员权限请求：x"
        );
        assert_eq!(
            plugin_accept_error(AcceptError::Thread),
            "无法完成管理员权限请求"
        );
        assert_eq!(
            plugin_accept_error(AcceptError::Launch("已取消管理员权限请求".into())),
            "已取消管理员权限请求"
        );
        assert_eq!(
            plugin_accept_error(AcceptError::Timeout),
            "等待提权注入服务响应超时"
        );
        assert_eq!(
            plugin_accept_error(AcceptError::EarlyExit),
            "提权注入辅助进程在连接前退出"
        );
    }
}
