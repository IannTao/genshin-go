use serde::{Deserialize, Serialize};
use std::{
    ffi::{CString, OsStr, OsString},
    io::{BufRead, BufReader, Write},
    mem::size_of,
    net::{Ipv4Addr, Shutdown, TcpStream},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    ptr,
};
use windows::{
    Win32::{
        Foundation::{
            DUPLICATE_CLOSE_SOURCE, DUPLICATE_HANDLE_OPTIONS, DuplicateHandle, GetLastError,
            HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
        },
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        Storage::FileSystem::GetShortPathNameW,
        System::{
            Diagnostics::Debug::WriteProcessMemory,
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            Memory::{
                MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx, VirtualFreeEx,
            },
            Threading::{
                CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, CreateRemoteThread,
                GetCurrentProcess, GetExitCodeThread, OpenProcess, OpenProcessToken,
                PROCESS_DUP_HANDLE, PROCESS_INFORMATION, PROCESS_SYNCHRONIZE, ResumeThread,
                STARTUPINFOW, TerminateProcess, WaitForSingleObject,
            },
        },
    },
    core::{PCWSTR, PWSTR},
};

const REMOTE_LOAD_TIMEOUT_MS: u32 = 15_000;

#[derive(Deserialize, Serialize)]
pub(super) struct InjectRequest {
    pub(super) directory: PathBuf,
    pub(super) plugins: Vec<PathBuf>,
    pub(super) parent_pid: u32,
}

#[derive(Deserialize, Serialize)]
pub(super) struct InjectResponse {
    pub(super) ok: bool,
    pub(super) handle: u64,
    pub(super) error: Option<String>,
}

fn win32_error(action: &str) -> String {
    #[expect(unsafe_code, reason = "Reads the thread-local Win32 last-error code")]
    let code = unsafe { GetLastError().0 };
    format!("{action}失败（错误码 {code}）")
}

/// Reports whether the current Windows process holds an elevated token.
#[expect(
    unsafe_code,
    reason = "Queries the current process token elevation status via Win32 API"
)]
pub(super) fn is_process_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token).is_err() {
            return false;
        }
        let owned = OwnedHandle::from_raw_handle(token.0);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut returned = 0_u32;
        let ok = GetTokenInformation(
            HANDLE(owned.as_raw_handle()),
            TokenElevation,
            Some((&raw mut elevation).cast()),
            u32::try_from(size_of::<TOKEN_ELEVATION>()).unwrap_or_default(),
            &raw mut returned,
        )
        .is_ok();
        ok && elevation.TokenIsElevated != 0
    }
}

struct SuspendedProcess {
    process: Option<OwnedHandle>,
    thread: Option<OwnedHandle>,
    resumed: bool,
}

impl SuspendedProcess {
    #[expect(
        unsafe_code,
        reason = "Wraps the process and thread handles returned by CreateProcessW"
    )]
    fn from_info(info: PROCESS_INFORMATION) -> Self {
        Self {
            process: Some(unsafe { OwnedHandle::from_raw_handle(info.hProcess.0) }),
            thread: Some(unsafe { OwnedHandle::from_raw_handle(info.hThread.0) }),
            resumed: false,
        }
    }

    fn process_raw(&self) -> HANDLE {
        self.process
            .as_ref()
            .map_or(HANDLE::default(), |handle| HANDLE(handle.as_raw_handle()))
    }

    fn thread_raw(&self) -> HANDLE {
        self.thread
            .as_ref()
            .map_or(HANDLE::default(), |handle| HANDLE(handle.as_raw_handle()))
    }

    #[expect(
        unsafe_code,
        reason = "Resumes the primary thread of the suspended game process"
    )]
    fn resume(&mut self) -> Result<(), String> {
        let previous = unsafe { ResumeThread(self.thread_raw()) };
        if previous == u32::MAX {
            return Err(win32_error("恢复游戏主线程"));
        }
        self.resumed = true;
        Ok(())
    }

    fn take_process(&mut self) -> Option<OwnedHandle> {
        self.process.take()
    }
}

impl Drop for SuspendedProcess {
    #[expect(
        unsafe_code,
        reason = "Terminates the suspended process if initialization failed before ResumeThread"
    )]
    fn drop(&mut self) {
        if !self.resumed
            && let Some(process) = &self.process
        {
            unsafe {
                let _ = TerminateProcess(HANDLE(process.as_raw_handle()), 1);
            }
        }
    }
}

trait InjectionBackend {
    type Process;

    fn create_suspended(&mut self, directory: &Path) -> Result<Self::Process, String>;
    fn inject_dll(&mut self, process: &Self::Process, dll: &Path) -> Result<(), String>;
    fn is_alive(&mut self, process: &Self::Process) -> bool;
    fn duplicate_for_parent(
        &mut self,
        process: &Self::Process,
        parent_pid: u32,
    ) -> Result<u64, String>;
    fn close_parent_handle(&mut self, parent_pid: u32, remote_handle: u64);
    fn resume(&mut self, process: &mut Self::Process) -> Result<(), String>;
    fn abort(&mut self, process: Self::Process);
}

fn run_injection_pipeline<B: InjectionBackend>(
    backend: &mut B,
    directory: &Path,
    plugins: &[PathBuf],
    parent_pid: Option<u32>,
) -> Result<(B::Process, Option<u64>), String> {
    let mut process = backend.create_suspended(directory)?;
    for dll in plugins {
        if let Err(error) = backend.inject_dll(&process, dll) {
            eprintln!("插件注入跳过（{}）：{error}", dll.display());
        }
    }
    if !backend.is_alive(&process) {
        backend.abort(process);
        return Err("游戏进程在插件加载期间意外退出".into());
    }
    let duplicated = match parent_pid {
        Some(pid) => match backend.duplicate_for_parent(&process, pid) {
            Ok(handle) => Some(handle),
            Err(error) => {
                backend.abort(process);
                return Err(error);
            }
        },
        None => None,
    };
    if let Err(error) = backend.resume(&mut process) {
        if let (Some(pid), Some(remote)) = (parent_pid, duplicated) {
            backend.close_parent_handle(pid, remote);
        }
        backend.abort(process);
        return Err(error);
    }
    Ok((process, duplicated))
}

struct Win32Backend;

impl InjectionBackend for Win32Backend {
    type Process = SuspendedProcess;

    fn create_suspended(&mut self, directory: &Path) -> Result<Self::Process, String> {
        let exe = directory.join("YuanShen.exe");
        create_suspended_process(&exe, None, directory)
    }

    fn inject_dll(&mut self, process: &Self::Process, dll: &Path) -> Result<(), String> {
        inject_single_dll(process.process_raw(), dll)
    }

    #[expect(
        unsafe_code,
        reason = "Checks without blocking whether the suspended process is still alive"
    )]
    fn is_alive(&mut self, process: &Self::Process) -> bool {
        unsafe { WaitForSingleObject(process.process_raw(), 0) == WAIT_TIMEOUT }
    }

    fn duplicate_for_parent(
        &mut self,
        process: &Self::Process,
        parent_pid: u32,
    ) -> Result<u64, String> {
        duplicate_sync_handle(process.process_raw(), parent_pid)
    }

    fn close_parent_handle(&mut self, parent_pid: u32, remote_handle: u64) {
        close_remote_handle(parent_pid, remote_handle);
    }

    fn resume(&mut self, process: &mut Self::Process) -> Result<(), String> {
        process.resume()
    }

    fn abort(&mut self, process: Self::Process) {
        drop(process);
    }
}

/// Launches `YuanShen.exe` suspended, injects enabled plugin DLLs in order,
/// and resumes the process while returning an owned handle for tracking.
pub(super) fn launch_suspended_and_inject(
    directory: &Path,
    plugins: &[PathBuf],
) -> Result<OwnedHandle, String> {
    let mut backend = Win32Backend;
    let (mut process, _) = run_injection_pipeline(&mut backend, directory, plugins, None)?;
    process
        .take_process()
        .ok_or_else(|| "创建游戏进程后缺少进程句柄".into())
}

fn launch_suspended_and_inject_for_parent(
    directory: &Path,
    plugins: &[PathBuf],
    parent_pid: u32,
) -> Result<u64, String> {
    let mut backend = Win32Backend;
    let (_process, duplicated) =
        run_injection_pipeline(&mut backend, directory, plugins, Some(parent_pid))?;
    duplicated.ok_or_else(|| "未能复制游戏进程同步句柄".into())
}

fn build_command_line(exe: &Path, args: Option<&str>) -> Vec<u16> {
    let mut cmd = OsString::from("\"");
    cmd.push(exe.as_os_str());
    cmd.push("\"");
    if let Some(args) = args
        && !args.is_empty()
    {
        cmd.push(" ");
        cmd.push(args);
    }
    super::process::wide(&cmd)
}

#[expect(
    unsafe_code,
    reason = "Creates a suspended Windows child process with explicit paths and flags"
)]
fn create_suspended_process(
    exe: &Path,
    args: Option<&str>,
    working_dir: &Path,
) -> Result<SuspendedProcess, String> {
    if !exe.is_file() {
        return Err(format!("未找到游戏可执行文件：{}", exe.display()));
    }
    let exe_wide = super::process::wide(exe.as_os_str());
    let mut cmd_wide = build_command_line(exe, args);
    let dir_wide = super::process::wide(working_dir.as_os_str());
    let startup = STARTUPINFOW {
        cb: u32::try_from(size_of::<STARTUPINFOW>()).unwrap_or_default(),
        ..Default::default()
    };
    let mut info = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessW(
            PCWSTR(exe_wide.as_ptr()),
            Some(PWSTR(cmd_wide.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT,
            None,
            PCWSTR(dir_wide.as_ptr()),
            &raw const startup,
            &raw mut info,
        )
    }
    .map_err(|error| format!("挂起创建游戏进程失败：{error}"))?;
    Ok(SuspendedProcess::from_info(info))
}

fn strip_extended_prefix(path: &Path) -> PathBuf {
    let Some(raw) = path.to_str() else {
        return path.to_path_buf();
    };
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        return PathBuf::from(stripped);
    }
    path.to_path_buf()
}

fn normalized_wide_path(path: &Path) -> Vec<u16> {
    let canonical = path.canonicalize().map_or_else(
        |_| strip_extended_prefix(path),
        |resolved| strip_extended_prefix(&resolved),
    );
    let full = super::process::wide(canonical.as_os_str());
    #[expect(
        unsafe_code,
        reason = "Queries optional 8.3 short path into a dynamically sized UTF-16 buffer"
    )]
    let short = unsafe {
        let needed = GetShortPathNameW(PCWSTR(full.as_ptr()), None);
        if needed > 0 {
            let mut buffer = vec![0_u16; needed as usize];
            let written = GetShortPathNameW(PCWSTR(full.as_ptr()), Some(&mut buffer));
            if written > 0 && (written as usize) < buffer.len() {
                buffer.truncate(written as usize + 1);
                Some(buffer)
            } else {
                None
            }
        } else {
            None
        }
    };
    short.unwrap_or(full)
}

enum RemoteCallError {
    TimedOut,
    Failed(String),
}

impl From<RemoteCallError> for String {
    fn from(error: RemoteCallError) -> Self {
        match error {
            RemoteCallError::TimedOut => "远程加载调用超时".into(),
            RemoteCallError::Failed(message) => message,
        }
    }
}

fn inject_single_dll(process: HANDLE, dll: &Path) -> Result<(), String> {
    if !dll.is_file() {
        return Err("插件入口文件不存在".into());
    }
    let dll_wide = normalized_wide_path(dll);
    let dir_set = dll.parent().is_some_and(|parent| {
        let dir_wide = normalized_wide_path(parent);
        remote_call_ptr(process, "SetDllDirectoryW", Some(&dir_wide)).is_ok()
    });

    let load_result = remote_call_ptr(process, "LoadLibraryW", Some(&dll_wide));

    if dir_set && !matches!(load_result, Err(RemoteCallError::TimedOut)) {
        let _ = remote_call_ptr(process, "SetDllDirectoryW", None);
    }
    load_result.map_err(String::from)
}

#[expect(
    unsafe_code,
    reason = "Resolves kernel32 export address and executes a remote thread in the suspended process"
)]
fn remote_call_ptr(
    process: HANDLE,
    proc_name: &str,
    wide_arg: Option<&[u16]>,
) -> Result<(), RemoteCallError> {
    let kernel32_name = super::process::wide(OsStr::new("kernel32.dll"));
    let proc_cstr =
        CString::new(proc_name).map_err(|error| RemoteCallError::Failed(error.to_string()))?;
    let proc_addr = unsafe {
        let module = GetModuleHandleW(PCWSTR(kernel32_name.as_ptr()))
            .map_err(|error| RemoteCallError::Failed(format!("获取 kernel32 失败：{error}")))?;
        GetProcAddress(module, windows::core::PCSTR(proc_cstr.as_ptr().cast())).ok_or_else(
            || RemoteCallError::Failed(format!("未找到 kernel32 导出函数：{proc_name}")),
        )?
    };

    let remote_mem = match wide_arg {
        Some(units) => {
            let byte_len = units
                .len()
                .checked_mul(size_of::<u16>())
                .ok_or_else(|| RemoteCallError::Failed("路径长度溢出".into()))?;
            let mem = unsafe {
                VirtualAllocEx(
                    process,
                    None,
                    byte_len,
                    MEM_COMMIT | MEM_RESERVE,
                    PAGE_READWRITE,
                )
            };
            if mem.is_null() {
                return Err(RemoteCallError::Failed(win32_error("远程分配内存")));
            }
            let write_ok =
                unsafe { WriteProcessMemory(process, mem, units.as_ptr().cast(), byte_len, None) };
            if let Err(error) = write_ok {
                unsafe {
                    let _ = VirtualFreeEx(process, mem, 0, MEM_RELEASE);
                }
                return Err(RemoteCallError::Failed(format!(
                    "写入远程内存失败：{error}"
                )));
            }
            mem
        }
        None => ptr::null_mut(),
    };

    let start: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 =
        unsafe { std::mem::transmute(proc_addr) };
    let thread_raw = unsafe {
        CreateRemoteThread(
            process,
            None,
            0,
            Some(start),
            (!remote_mem.is_null()).then_some(remote_mem.cast_const()),
            0,
            None,
        )
    }
    .map_err(|error| {
        if !remote_mem.is_null() {
            unsafe {
                let _ = VirtualFreeEx(process, remote_mem, 0, MEM_RELEASE);
            }
        }
        RemoteCallError::Failed(format!("创建远程加载线程失败：{error}"))
    })?;
    let thread = unsafe { OwnedHandle::from_raw_handle(thread_raw.0) };
    let thread_handle = HANDLE(thread.as_raw_handle());

    let wait = unsafe { WaitForSingleObject(thread_handle, REMOTE_LOAD_TIMEOUT_MS) };
    if wait != WAIT_OBJECT_0 {
        // Skip VirtualFreeEx on timeout so a stalled LoadLibraryW never triggers UAF.
        return Err(if wait == WAIT_TIMEOUT {
            RemoteCallError::TimedOut
        } else {
            RemoteCallError::Failed(win32_error("等待远程调用"))
        });
    }

    if !remote_mem.is_null() {
        unsafe {
            let _ = VirtualFreeEx(process, remote_mem, 0, MEM_RELEASE);
        }
    }

    let mut exit_code = 0_u32;
    unsafe { GetExitCodeThread(thread_handle, &raw mut exit_code) }
        .map_err(|error| RemoteCallError::Failed(format!("读取远程调用结果失败：{error}")))?;
    if exit_code == 0 {
        return Err(RemoteCallError::Failed(format!(
            "远程调用 {proc_name} 返回 0"
        )));
    }
    Ok(())
}

#[expect(
    unsafe_code,
    reason = "Duplicates a SYNCHRONIZE-only process handle into the parent launcher"
)]
fn duplicate_sync_handle(process: HANDLE, parent_pid: u32) -> Result<u64, String> {
    unsafe {
        let parent_raw = OpenProcess(PROCESS_DUP_HANDLE, false, parent_pid)
            .map_err(|error| format!("无法打开父启动器进程进行句柄回传：{error}"))?;
        let parent = OwnedHandle::from_raw_handle(parent_raw.0);
        let mut target = HANDLE::default();
        DuplicateHandle(
            GetCurrentProcess(),
            process,
            HANDLE(parent.as_raw_handle()),
            &raw mut target,
            PROCESS_SYNCHRONIZE.0,
            false,
            DUPLICATE_HANDLE_OPTIONS::default(),
        )
        .map_err(|error| format!("复制游戏进程跟踪句柄失败：{error}"))?;
        Ok(u64::try_from(target.0 as usize).unwrap_or_default())
    }
}

#[expect(
    unsafe_code,
    reason = "Closes a previously duplicated handle inside the parent launcher on resume failure"
)]
fn close_remote_handle(parent_pid: u32, remote_handle: u64) {
    let Ok(raw_usize) = usize::try_from(remote_handle) else {
        return;
    };
    unsafe {
        let Ok(parent_raw) = OpenProcess(PROCESS_DUP_HANDLE, false, parent_pid) else {
            return;
        };
        let parent = OwnedHandle::from_raw_handle(parent_raw.0);
        let _ = DuplicateHandle(
            HANDLE(parent.as_raw_handle()),
            HANDLE(raw_usize as *mut std::ffi::c_void),
            HANDLE::default(),
            ptr::null_mut(),
            0,
            false,
            DUPLICATE_CLOSE_SOURCE,
        );
    }
}

/// Validates a launcher process handle from the elevated helper has only expected
/// synchronization behavior, failing gracefully if invalid.
pub(super) fn wrap_raw_process_handle(raw: u64) -> Option<OwnedHandle> {
    let raw_usize = usize::try_from(raw).ok()?;
    if raw_usize == 0 {
        return None;
    }
    #[expect(
        unsafe_code,
        reason = "Takes ownership of a SYNCHRONIZE handle duplicated into this process"
    )]
    Some(unsafe { OwnedHandle::from_raw_handle(raw_usize as *mut std::ffi::c_void) })
}

/// Executes the elevated helper protocol over localhost TCP when invoked with
/// `--internal-inject-launch <port> <token>`.
pub(super) fn run_helper_cli(port: u16, token: &str) -> i32 {
    match run_helper_session(port, token) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("提权插件注入辅助执行失败：{error}");
            1
        }
    }
}

fn run_helper_session(port: u16, token: &str) -> Result<(), String> {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .map_err(|error| format!("连接父进程握手通道失败：{error}"))?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(10)));

    let mut reader = BufReader::new(stream.try_clone().map_err(|error| error.to_string())?);
    let mut received_token = String::new();
    reader
        .read_line(&mut received_token)
        .map_err(|error| format!("读取握手令牌失败：{error}"))?;
    if received_token.trim_end_matches(['\r', '\n']) != token {
        return Err("握手令牌不匹配".into());
    }

    let mut request_line = String::new();
    reader
        .read_line(&mut request_line)
        .map_err(|error| format!("读取注入参数失败：{error}"))?;
    let request: InjectRequest = serde_json::from_str(request_line.trim_start_matches('\u{feff}'))
        .map_err(|error| format!("解析注入参数失败：{error}"))?;

    let response = match launch_suspended_and_inject_for_parent(
        &request.directory,
        &request.plugins,
        request.parent_pid,
    ) {
        Ok(handle) => InjectResponse {
            ok: true,
            handle,
            error: None,
        },
        Err(error) => InjectResponse {
            ok: false,
            handle: 0,
            error: Some(error),
        },
    };

    let line = serde_json::to_string(&response).map_err(|error| error.to_string())?;
    stream
        .write_all(format!("{line}\n").as_bytes())
        .and_then(|()| stream.flush())
        .map_err(|error| format!("回传注入结果失败：{error}"))?;
    let _ = stream.shutdown(Shutdown::Both);

    if response.ok {
        Ok(())
    } else {
        Err(response.error.unwrap_or_else(|| "注入失败".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Default, PartialEq, Eq)]
    enum MockFailure {
        #[default]
        None,
        Create,
        Crashed,
        Resume,
    }

    #[derive(Default)]
    struct MockBackend {
        calls: Vec<String>,
        failure: MockFailure,
        fail_dlls: Vec<PathBuf>,
        aborted: bool,
    }

    #[derive(Debug)]
    struct MockProcess {
        resumed: bool,
    }

    impl InjectionBackend for MockBackend {
        type Process = MockProcess;

        fn create_suspended(&mut self, directory: &Path) -> Result<Self::Process, String> {
            self.calls.push(format!("create:{}", directory.display()));
            if self.failure == MockFailure::Create {
                return Err("create failed".into());
            }
            Ok(MockProcess { resumed: false })
        }

        fn inject_dll(&mut self, _process: &Self::Process, dll: &Path) -> Result<(), String> {
            self.calls.push(format!("inject:{}", dll.display()));
            if self.fail_dlls.iter().any(|failed| failed == dll) {
                return Err("load failed".into());
            }
            Ok(())
        }

        fn is_alive(&mut self, _process: &Self::Process) -> bool {
            self.failure != MockFailure::Crashed
        }

        fn duplicate_for_parent(
            &mut self,
            _process: &Self::Process,
            parent_pid: u32,
        ) -> Result<u64, String> {
            self.calls.push(format!("dup:{parent_pid}"));
            Ok(42)
        }

        fn close_parent_handle(&mut self, parent_pid: u32, remote_handle: u64) {
            self.calls
                .push(format!("close-remote:{parent_pid}:{remote_handle}"));
        }

        fn resume(&mut self, process: &mut Self::Process) -> Result<(), String> {
            self.calls.push("resume".into());
            if self.failure == MockFailure::Resume {
                return Err("resume failed".into());
            }
            process.resumed = true;
            Ok(())
        }

        fn abort(&mut self, _process: Self::Process) {
            self.calls.push("abort".into());
            self.aborted = true;
        }
    }

    #[test]
    fn pipeline_loads_all_dlls_in_order_and_skips_individual_failures() -> Result<(), String> {
        let mut backend = MockBackend {
            fail_dlls: vec![PathBuf::from("Plugins/B/b.dll")],
            ..Default::default()
        };
        let dlls = vec![
            PathBuf::from("Plugins/A/a.dll"),
            PathBuf::from("Plugins/B/b.dll"),
            PathBuf::from("Plugins/C/c.dll"),
        ];
        let (process, handle) =
            run_injection_pipeline(&mut backend, Path::new("D:/Game"), &dlls, Some(100))?;
        assert!(process.resumed);
        assert_eq!(handle, Some(42));
        assert!(!backend.aborted);
        assert_eq!(
            backend.calls,
            vec![
                "create:D:/Game",
                "inject:Plugins/A/a.dll",
                "inject:Plugins/B/b.dll",
                "inject:Plugins/C/c.dll",
                "dup:100",
                "resume",
            ]
        );
        Ok(())
    }

    #[test]
    fn pipeline_resumes_when_all_dlls_fail_and_aborts_cleanly_on_create_crash_or_resume_error() {
        let mut all_fail = MockBackend {
            fail_dlls: vec![PathBuf::from("Plugins/A/a.dll")],
            ..Default::default()
        };
        let result = run_injection_pipeline(
            &mut all_fail,
            Path::new("D:/Game"),
            &[PathBuf::from("Plugins/A/a.dll")],
            None,
        );
        assert!(result.is_ok());
        assert_eq!(
            all_fail.calls,
            vec!["create:D:/Game", "inject:Plugins/A/a.dll", "resume"]
        );

        let mut create_fail = MockBackend {
            failure: MockFailure::Create,
            ..Default::default()
        };
        assert!(
            run_injection_pipeline(
                &mut create_fail,
                Path::new("D:/Game"),
                &[PathBuf::from("Plugins/A/a.dll")],
                Some(9),
            )
            .is_err()
        );
        assert_eq!(create_fail.calls, vec!["create:D:/Game"]);

        let mut crashed = MockBackend {
            failure: MockFailure::Crashed,
            ..Default::default()
        };
        assert!(
            run_injection_pipeline(
                &mut crashed,
                Path::new("D:/Game"),
                &[PathBuf::from("Plugins/A/a.dll")],
                Some(9),
            )
            .is_err()
        );
        assert!(crashed.aborted);
        assert_eq!(
            crashed.calls,
            vec!["create:D:/Game", "inject:Plugins/A/a.dll", "abort"]
        );

        let mut resume_fail = MockBackend {
            failure: MockFailure::Resume,
            ..Default::default()
        };
        assert!(
            run_injection_pipeline(
                &mut resume_fail,
                Path::new("D:/Game"),
                &[PathBuf::from("Plugins/A/a.dll")],
                Some(9),
            )
            .is_err()
        );
        assert!(resume_fail.aborted);
        assert_eq!(
            resume_fail.calls,
            vec![
                "create:D:/Game",
                "inject:Plugins/A/a.dll",
                "dup:9",
                "resume",
                "close-remote:9:42",
                "abort",
            ]
        );
    }

    #[test]
    fn suspended_cmd_smoke_injects_system_dll_skips_missing_and_exits_cleanly() -> Result<(), String>
    {
        let sys_root = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        let system32 = sys_root.join("System32");
        let cmd_exe = system32.join("cmd.exe");
        let mut suspended = create_suspended_process(&cmd_exe, Some("/c exit 0"), &system32)?;

        let missing = Path::new(r"C:\nonexistent-genshin-go-plugin\missing.dll");
        assert!(inject_single_dll(suspended.process_raw(), missing).is_err());

        let system_dll = system32.join("version.dll");
        inject_single_dll(suspended.process_raw(), &system_dll)?;

        suspended.resume()?;
        let process = suspended
            .take_process()
            .ok_or_else(|| "missing process handle".to_owned())?;
        #[expect(
            unsafe_code,
            reason = "Waits briefly in test for cmd.exe /c exit 0 to finish"
        )]
        let wait = unsafe { WaitForSingleObject(HANDLE(process.as_raw_handle()), 5_000) };
        assert_eq!(wait, WAIT_OBJECT_0);
        Ok(())
    }
}
