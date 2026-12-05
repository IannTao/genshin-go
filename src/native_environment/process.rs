use super::elevation::{AcceptError, Handshake};
use crate::launcher::{GameProcess, PlaytimeSample, ScannerInstance};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    ffi::{OsStr, OsString},
    mem::size_of,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime},
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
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
            SystemInformation::GetSystemDirectoryW,
            Threading::WaitForSingleObject,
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

/// Handles hidden elevated-helper arguments before desktop UI initialization or
/// marks this executable as supporting self-elevated helper invocations.
pub(super) fn prepare_desktop_host() -> Option<i32> {
    let mut args = std::env::args_os();
    let _executable = args.next();
    let mode = args.next();
    if mode.as_deref() == Some(OsStr::new("--internal-inject-launch")) {
        let code = match helper_arguments(args) {
            Some((port, token)) => super::inject::run_helper_cli(port, &token),
            None => 2,
        };
        return Some(code);
    }
    if mode.as_deref() == Some(OsStr::new("--internal-capture-launch")) {
        let code = match helper_arguments(args) {
            Some((port, token)) => super::capture_helper::run(port, &token),
            None => 2,
        };
        return Some(code);
    }
    SUPPORTS_SELF_ELEVATION.store(true, Ordering::Release);
    None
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

fn scanner_running() -> windows::core::Result<bool> {
    process_running("GGScanner.exe")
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

#[expect(
    unsafe_code,
    reason = "Reads the Windows system directory into a fixed-size UTF-16 buffer"
)]
fn powershell() -> Result<PathBuf, String> {
    let mut directory = [0_u16; 260];
    let length = unsafe { GetSystemDirectoryW(Some(&mut directory)) } as usize;
    if length == 0 || length >= directory.len() {
        return Err("无法确定 Windows 系统目录".into());
    }
    Ok(PathBuf::from(OsString::from_wide(&directory[..length]))
        .join(r"WindowsPowerShell\v1.0\powershell.exe"))
}

fn encoded(value: &OsStr) -> String {
    STANDARD.encode(
        value
            .encode_wide()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    )
}

pub(super) fn runas_powershell(
    script: &str,
    cancelled_message: &str,
    failure_prefix: &str,
) -> Result<Option<OwnedHandle>, String> {
    let shell = powershell()?;
    let directory = shell.parent().ok_or("Windows PowerShell 路径无效")?;
    let parameters = format!(
        "-NoLogo -NoProfile -NonInteractive -EncodedCommand {}",
        encoded(OsStr::new(script))
    );
    execute(&shell, directory, "runas", Some(&parameters), SW_HIDE).map_err(|error| {
        if error.code() == ERROR_CANCELLED.to_hresult() {
            cancelled_message.to_owned()
        } else {
            format!("{failure_prefix}（{error}）")
        }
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

fn scanner_accept_error(error: AcceptError) -> String {
    match error {
        AcceptError::Channel(error) => format!("GGScanner 关闭通道不可用：{error}"),
        AcceptError::Spawn(error) => format!("无法发起 GGScanner 权限请求：{error}"),
        AcceptError::Thread => "无法完成 GGScanner 权限请求".into(),
        AcceptError::Launch(error) => error,
        AcceptError::Timeout => "等待 GGScanner 提权服务响应超时".into(),
        AcceptError::EarlyExit => "GGScanner 辅助进程在连接前退出".into(),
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
            Some(Duration::from_secs(15)),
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

fn elevate_scanner(program: &Path, port: u16, token: &str) -> Result<Option<OwnedHandle>, String> {
    static ELEVATION: Mutex<()> = Mutex::new(());
    let _elevation = ELEVATION
        .try_lock()
        .map_err(|_| "GGScanner 的权限请求尚未结束")?;
    if scanner_running().map_err(|error| format!("无法检查 GGScanner 进程：{error}"))? {
        return Err("GGScanner 已运行，请在其中启动原神管理服务并检查本机端口".into());
    }
    let script = format!(
        "$program64 = '{}'\n$port = {port}\n$token = '{token}'\n{}",
        encoded(program.as_os_str()),
        include_str!("scanner-process.ps1")
    );
    runas_powershell(
        &script,
        "已取消 GGScanner 管理员权限请求",
        "无法启动 GGScanner",
    )
}

pub(super) async fn start_scanner(program: PathBuf) -> Result<ScannerInstance, String> {
    let channel_error = |error| format!("GGScanner 关闭通道不可用：{error}");
    let handshake = Handshake::bind("GGScanner 关闭通道不可用：").await?;
    let (mut stream, token) = handshake
        .accept(
            "ggscanner-elevation",
            move |port, token| elevate_scanner(&program, port, &token),
            None,
        )
        .await
        .map_err(scanner_accept_error)?;
    stream
        .write_all(format!("{token}\n").as_bytes())
        .await
        .map_err(channel_error)?;
    if stream.read_u8().await.map_err(channel_error)? != 1 {
        return Err("无法打开选定的 GGScanner.exe，请检查程序和目录".into());
    }
    Ok(ScannerInstance::new(move || drop(stream)))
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

    #[test]
    fn maps_scanner_handshake_errors_to_existing_messages() {
        assert_eq!(
            scanner_accept_error(AcceptError::Channel("x".into())),
            "GGScanner 关闭通道不可用：x"
        );
        assert_eq!(
            scanner_accept_error(AcceptError::Spawn("x".into())),
            "无法发起 GGScanner 权限请求：x"
        );
        assert_eq!(
            scanner_accept_error(AcceptError::Thread),
            "无法完成 GGScanner 权限请求"
        );
        assert_eq!(
            scanner_accept_error(AcceptError::Launch(
                "已取消 GGScanner 管理员权限请求".into()
            )),
            "已取消 GGScanner 管理员权限请求"
        );
        assert_eq!(
            scanner_accept_error(AcceptError::Timeout),
            "等待 GGScanner 提权服务响应超时"
        );
        assert_eq!(
            scanner_accept_error(AcceptError::EarlyExit),
            "GGScanner 辅助进程在连接前退出"
        );
    }
}
