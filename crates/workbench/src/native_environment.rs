#[cfg(target_os = "windows")]
use crate::launcher::MiyoushePort;
use crate::launcher::{
    DesktopHost, DirectoryChoice, DirectoryPurpose, ElevatedRestartError, ElevationStatus,
    GameLaunch, StartupElevationBlock,
};
use crate::settings::Settings;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[cfg(target_os = "windows")]
mod capture;
#[cfg(target_os = "windows")]
mod capture_helper;
#[cfg(target_os = "windows")]
mod elevation;
#[cfg(target_os = "windows")]
mod inject;
#[cfg(target_os = "windows")]
mod process;

#[cfg(target_os = "windows")]
pub(crate) fn prepare_desktop_environment() {
    process::prepare_desktop_environment();
}

#[cfg(target_os = "windows")]
pub(crate) fn prepare_desktop_host() -> Option<i32> {
    process::prepare_desktop_host()
}

#[cfg(target_os = "windows")]
pub(crate) fn prepare_desktop_guard() -> Option<i32> {
    process::prepare_desktop_guard()
}

#[cfg(target_os = "windows")]
pub(crate) fn prepare_desktop_instance() -> Option<i32> {
    process::prepare_desktop_instance()
}

#[cfg(target_os = "windows")]
pub(crate) fn prepare_desktop_startup() -> Option<i32> {
    let code = prepare_desktop_guard().or_else(prepare_desktop_instance);
    if code.is_none() {
        process::enable_self_elevation();
    }
    code
}

/// Marks this process as started by a real desktop entry that may request
/// Windows elevation. The headless test runner never calls this.
#[cfg(target_os = "windows")]
pub(crate) fn enable_desktop_self_elevation() {
    process::enable_self_elevation();
}

/// Reports whether this launcher process already holds administrator rights.
#[cfg(target_os = "windows")]
pub(crate) fn is_process_elevated() -> bool {
    inject::is_process_elevated()
}

/// Shared elevated self-restart used by the settings switch and directory-task prompts.
#[cfg(target_os = "windows")]
fn restart_elevated_launcher() -> Result<(), ElevatedRestartError> {
    process::restart_elevated()?;
    nsh_core::element::desktop::quit();
    Ok(())
}

#[cfg(target_os = "windows")]
pub(crate) struct NativeMiyousheAdapter {
    record: genshin_go_core::miyoushe::record_client::RecordClient,
}

#[cfg(target_os = "windows")]
impl NativeMiyousheAdapter {
    pub(crate) fn new() -> Self {
        Self {
            record: genshin_go_core::miyoushe::record_client::RecordClient::new(),
        }
    }
}

#[cfg(target_os = "windows")]
impl MiyoushePort for NativeMiyousheAdapter {
    fn create_qr(
        &self,
        device_id: String,
    ) -> crate::accounts::AccountOperation<crate::accounts::QrSession> {
        Box::pin(async move { genshin_go_core::account_service::create(&device_id).await })
    }

    fn poll_qr(
        &self,
        qr: crate::accounts::QrSession,
    ) -> crate::accounts::AccountOperation<crate::accounts::QrStatus> {
        Box::pin(async move { genshin_go_core::account_service::poll(&qr).await })
    }

    fn verify_uid(
        &self,
        authorization: crate::accounts::Authorization,
        device_id: String,
    ) -> crate::accounts::AccountOperation<String> {
        Box::pin(async move {
            genshin_go_core::account_service::verify_uid(&authorization, &device_id).await
        })
    }

    fn verify_role(
        &self,
        authorization: crate::accounts::Authorization,
        device_id: String,
    ) -> crate::accounts::AccountOperation<genshin_go_core::model::VerifiedRoleInfo> {
        Box::pin(async move {
            genshin_go_core::account_service::verify_role(&authorization, &device_id).await
        })
    }

    fn check_authorization(
        &self,
        authorization: crate::accounts::Authorization,
        device_id: String,
    ) -> crate::accounts::AccountOperation<bool> {
        Box::pin(async move {
            genshin_go_core::account_service::check(&authorization, &device_id).await
        })
    }

    fn fetch_account_profile(
        &self,
        request: genshin_go_core::miyoushe::game_record::GameRecordRequest,
    ) -> genshin_go_core::miyoushe::game_record::GameRecordOperation {
        let record = self.record.clone();
        Box::pin(async move {
            let transport = shared_transport().map_err(|_| {
                genshin_go_core::miyoushe::game_record::GameRecordFailure::Other(
                    "无法初始化米游社战绩客户端".into(),
                )
            })?;
            genshin_go_core::miyoushe::game_record::fetch_overview(&record, transport, request)
                .await
        })
    }

    fn fetch_daily_note(
        &self,
        request: genshin_go_core::miyoushe::daily_note::DailyNoteRequest,
    ) -> genshin_go_core::miyoushe::daily_note::DailyNoteOperation {
        let record = self.record.clone();
        Box::pin(async move {
            let transport = shared_transport().map_err(|_| {
                genshin_go_core::miyoushe::daily_note::DailyNoteFailure::Other(
                    "无法初始化米游社实时便签客户端".into(),
                )
            })?;
            genshin_go_core::miyoushe::daily_note::fetch_daily_note(&record, transport, request)
                .await
        })
    }

    fn sign_in_clock(&self) -> Option<crate::sign_in::Clock> {
        sign_in_clock()
    }

    fn community_sign_in(
        &self,
        request: genshin_go_core::miyoushe::community_sign_in::SignInRequest,
    ) -> genshin_go_core::miyoushe::community_sign_in::Operation {
        let record = self.record.clone();
        Box::pin(async move {
            let transport = shared_transport()
                .map_err(|_| crate::sign_in::Failure::Other("无法初始化米游社签到".into()))?;
            genshin_go_core::miyoushe::community_sign_in::sign_in(&record, transport, request).await
        })
    }

    fn game_sign_in(
        &self,
        request: crate::game_sign_in::GameSignInRequest,
    ) -> crate::game_sign_in::Operation {
        Box::pin(async move {
            let transport = shared_transport()
                .map_err(|_| crate::sign_in::Failure::Other("无法初始化米游社游戏签到".into()))?;
            genshin_go_core::miyoushe::game_sign_in::sign_in(transport, request).await
        })
    }

    fn sync_mihoyo_materials(
        &self,
        request: crate::launcher::MaterialSyncRequest,
    ) -> crate::launcher::MaterialSyncOperation {
        Box::pin(async move {
            let transport =
                shared_transport().map_err(|_| "无法初始化米游社材料同步客户端".to_owned())?;
            genshin_go_core::miyoushe::materials::fetch_materials(transport, request).await
        })
    }
}

/// Returns the shared `MiYouShe` HTTP transport used by every protocol adapter.
#[cfg(target_os = "windows")]
fn shared_transport() -> Result<&'static genshin_go_core::miyoushe::Client, String> {
    genshin_go_core::miyoushe::Client::shared().map_err(|_| "无法初始化米游社客户端".to_owned())
}

/// Test/capture-only Beijing day override used by deterministic UI captures.
///
/// Production runs leave this unset and always read the real system clock.
pub(crate) const FIXED_SIGN_IN_DAY_ENV: &str = "GENSHIN_GO_FIXED_SIGN_IN_DAY";

fn resolved_sign_in_day(now_seconds: Option<u64>, fixed_day: Option<u64>) -> Option<u64> {
    fixed_day.or_else(|| now_seconds.map(genshin_go_core::miyoushe::beijing_day))
}

/// Replaces a live playtime sample with a stopped session on the fixed capture
/// clock so seeded screenshots never depend on the real calendar day or a
/// running game process. Production passes `None` and keeps the live sample.
fn resolve_playtime_sample(
    sample: Result<crate::launcher::PlaytimeSample, String>,
    fixed: Option<crate::capture_clock::FixedClock>,
) -> Result<crate::launcher::PlaytimeSample, String> {
    match fixed {
        Some(clock) => Ok(crate::launcher::PlaytimeSample {
            running: false,
            wall_clock: clock.wall_clock(),
            active: std::time::Duration::ZERO,
        }),
        None => sample,
    }
}

fn fixed_sign_in_day_from_env() -> Option<u64> {
    std::env::var(FIXED_SIGN_IN_DAY_ENV)
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
}

/// Samples the Beijing service date and cumulative system suspend time.
#[cfg(target_os = "windows")]
#[expect(
    unsafe_code,
    reason = "Windows clock queries take no arguments and return counts by value"
)]
fn sign_in_clock() -> Option<crate::sign_in::Clock> {
    use windows::Win32::System::WindowsProgramming::{
        QueryInterruptTimePrecise, QueryUnbiasedInterruptTimePrecise,
    };
    let day = resolved_sign_in_day(
        genshin_go_core::miyoushe::unix_seconds(),
        fixed_sign_in_day_from_env(),
    )?;
    // These clocks share the same epoch and tick size. Only the first includes sleep.
    let ticks =
        unsafe { QueryInterruptTimePrecise().saturating_sub(QueryUnbiasedInterruptTimePrecise()) };
    Some(crate::sign_in::Clock {
        day,
        suspended: std::time::Duration::from_nanos(ticks.saturating_mul(100)),
    })
}

pub(crate) struct NativeDesktopHost {
    app_data: Result<genshin_go_core::local_db::AppDataDir, String>,
    settings: Settings,
}

impl NativeDesktopHost {
    pub(crate) fn new(
        app_data: Result<genshin_go_core::local_db::AppDataDir, String>,
        settings: Settings,
    ) -> Self {
        Self { app_data, settings }
    }
}

pub(crate) fn ini_value<'a>(contents: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let mut current = "";
    for line in contents
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
    {
        if line.starts_with('[') && line.ends_with(']') {
            current = &line[1..line.len() - 1];
        } else if current.eq_ignore_ascii_case(section)
            && let Some((name, value)) = line.split_once('=')
            && name.trim().eq_ignore_ascii_case(key)
        {
            return Some(value.trim());
        }
    }
    None
}

pub(crate) fn validate_installation(path: &Path) -> Result<PathBuf, String> {
    let mut candidates = vec![path.to_path_buf()];
    if let Ok(config) = fs::read_to_string(path.join("config.ini"))
        && let Some(value) = ini_value(&config, "launcher", "game_install_path")
    {
        let configured = PathBuf::from(value);
        candidates.push(if configured.is_absolute() {
            configured
        } else {
            path.join(configured)
        });
    }
    candidates.push(path.join("Genshin Impact Game"));
    for directory in candidates {
        let Ok(config) = fs::read_to_string(directory.join("config.ini")) else {
            continue;
        };
        if ini_value(&config, "General", "channel") != Some("1")
            || ini_value(&config, "General", "sub_channel") != Some("1")
            || ini_value(&config, "General", "game_version").is_none_or(str::is_empty)
            || ini_value(&config, "General", "game_biz").is_some_and(|biz| biz != "hk4e_cn")
            || !directory.join("YuanShen.exe").is_file()
            || !directory.join("YuanShen_Data").is_dir()
        {
            continue;
        }
        return normalize_directory(&directory);
    }
    Err(
        "未找到有效国服官服安装，请选择包含 YuanShen.exe、YuanShen_Data 和 config.ini 的目录"
            .into(),
    )
}

pub(crate) fn normalize_directory(directory: &Path) -> Result<PathBuf, String> {
    let canonical = directory
        .canonicalize()
        .map_err(|error| error.to_string())?;
    #[cfg(target_os = "windows")]
    if let Some(path) = canonical.to_str() {
        if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
            return Ok(PathBuf::from(format!(r"\\{unc}")));
        }
        if let Some(path) = path.strip_prefix(r"\\?\") {
            return Ok(PathBuf::from(path));
        }
    }
    Ok(canonical)
}

impl DesktopHost for NativeDesktopHost {
    fn discover(&self) -> Result<Vec<PathBuf>, String> {
        #[cfg(target_os = "windows")]
        {
            let mut candidates = windows_environment::registry_directories();
            for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
                if let Some(root) = std::env::var_os(variable) {
                    for relative in [
                        "Genshin Impact",
                        "miHoYo Launcher/games/Genshin Impact Game",
                        "HoYoPlay/games/Genshin Impact Game",
                    ] {
                        candidates.push(PathBuf::from(&root).join(relative));
                    }
                }
            }
            let mut valid = Vec::new();
            for candidate in candidates {
                if let Ok(path) = validate_installation(&candidate)
                    && !valid.contains(&path)
                {
                    valid.push(path);
                }
            }
            Ok(valid)
        }
        #[cfg(not(target_os = "windows"))]
        {
            Ok(Vec::new())
        }
    }

    fn validate(&self, directory: &Path) -> Result<PathBuf, String> {
        validate_installation(directory)
    }

    fn pick_directory(&self, purpose: DirectoryPurpose) -> DirectoryChoice {
        let title = match purpose {
            DirectoryPurpose::GameInstallation => "选择国服官服游戏目录",
            DirectoryPurpose::InstallParent => "选择存放新安装的上一级目录",
        };
        pick_directory(title)
    }

    fn launch_game(&self, directory: &Path, plugins: &[PathBuf]) -> GameLaunch {
        #[cfg(target_os = "windows")]
        {
            // An incremental update applying to this directory holds the same
            // lock, so launching while files are rewritten is refused here.
            let guard = match self
                .app_data
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|app_data| {
                    crate::game_install::update_windows::launch_guard(app_data, directory)
                }) {
                Ok(guard) => guard,
                Err(error) => return GameLaunch::Ready(Err(error)),
            };
            if plugins.is_empty() {
                let result =
                    validate_installation(directory).and_then(|dir| process::launch_game(&dir));
                drop(guard);
                GameLaunch::Ready(result)
            } else {
                let directory = directory.to_path_buf();
                let plugins = plugins.to_vec();
                GameLaunch::Pending(Box::pin(async move {
                    let _guard = guard;
                    process::launch_game_with_plugins(directory, plugins).await
                }))
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (directory, plugins);
            GameLaunch::Ready(Err("当前仅支持 Windows 启动游戏".into()))
        }
    }

    fn open_directory(&self, directory: &Path) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            process::open_directory(directory)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = directory;
            Err("当前仅支持在 Windows 打开插件文件夹".into())
        }
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            process::open_url(url)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = url;
            Err("当前仅支持在 Windows 打开浏览器".into())
        }
    }

    #[cfg(target_os = "windows")]
    fn start_capture(&self) -> crate::launcher::CaptureLaunch {
        Box::pin(capture::start())
    }

    #[cfg(target_os = "windows")]
    fn installer(&self) -> Option<&dyn crate::launcher::GameInstaller> {
        Some(self)
    }

    fn playtime_sample(&self) -> Result<crate::launcher::PlaytimeSample, String> {
        #[cfg(target_os = "windows")]
        {
            resolve_playtime_sample(
                process::playtime_sample(),
                crate::capture_clock::fixed_from_env(),
            )
        }
        #[cfg(not(target_os = "windows"))]
        {
            Err("当前仅支持 Windows 检测原神运行状态".into())
        }
    }

    fn login_item(&self) -> crate::launcher::LoginItemRead {
        #[cfg(target_os = "windows")]
        {
            if !login_item_available() {
                return Box::pin(async { crate::launcher::LoginItemState::Unavailable });
            }
            Box::pin(async {
                if nsh_core::element::desktop::launch_at_login().await {
                    crate::launcher::LoginItemState::Enabled
                } else {
                    crate::launcher::LoginItemState::Disabled
                }
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            Box::pin(async { crate::launcher::LoginItemState::Unavailable })
        }
    }

    fn set_login_item(&self, enabled: bool) -> crate::launcher::LoginItemWrite {
        #[cfg(target_os = "windows")]
        {
            if !login_item_available() {
                return Box::pin(async { Err(LOGIN_ITEM_UNAVAILABLE.into()) });
            }
            Box::pin(async move {
                match nsh_core::element::desktop::set_launch_at_login(enabled).await {
                    Ok(()) => {
                        if enabled {
                            mark_login_item_start();
                        }
                        let active = nsh_core::element::desktop::launch_at_login().await;
                        if enabled && !active {
                            return Err(
                                "Windows 登录项已写入，但系统仍将其标记为关闭；请在“设置 → 应用 → 启动”中启用 Genshin-Go。"
                                    .into(),
                            );
                        }
                        Ok(if active {
                            crate::launcher::LoginItemState::Enabled
                        } else {
                            crate::launcher::LoginItemState::Disabled
                        })
                    }
                    Err(nsh_core::desktop::LaunchAtLoginError::Unavailable) => {
                        Err(LOGIN_ITEM_UNAVAILABLE.into())
                    }
                    Err(nsh_core::desktop::LaunchAtLoginError::Denied) => {
                        Err("应用没有声明注册开机自启所需的 application 能力。".into())
                    }
                    Err(error) => Err(format!("系统拒绝修改开机自启：{error}")),
                }
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = enabled;
            Box::pin(async { Err("当前平台不支持开机自启".into()) })
        }
    }

    fn elevation_status(&self) -> ElevationStatus {
        #[cfg(target_os = "windows")]
        {
            if is_process_elevated() {
                ElevationStatus::Elevated
            } else if process::self_elevation_supported() {
                ElevationStatus::Standard
            } else {
                ElevationStatus::Unsupported
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            ElevationStatus::Unsupported
        }
    }

    fn restart_elevated(&self) -> Result<(), ElevatedRestartError> {
        #[cfg(target_os = "windows")]
        {
            restart_elevated_launcher()
        }
        #[cfg(not(target_os = "windows"))]
        {
            Err(ElevatedRestartError::Unsupported)
        }
    }

    fn startup_elevation_block(&self) -> Option<StartupElevationBlock> {
        #[cfg(target_os = "windows")]
        {
            if process::launched_at_login() {
                Some(StartupElevationBlock::LaunchedAtLogin)
            } else if process::launched_via_handoff() {
                Some(StartupElevationBlock::HandoffLoopGuard)
            } else {
                None
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }
}

/// Whether this process is the packaged standalone app in the default (real
/// user) data directory, the only run with a login-item backend. `nsh run`
/// sets `NSH_APP_DIR`; an isolated `GENSHIN_GO_DATA_DIR` run must never read or
/// write the real user's Run key, even when started from a packaged copy.
#[cfg(target_os = "windows")]
fn login_item_available() -> bool {
    login_item_allowed(
        genshin_go_core::local_db::data_dir_is_isolated(),
        std::env::var_os("NSH_APP_DIR").is_some(),
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("nsh/app.json").is_file()))
            .unwrap_or(false),
    )
}

/// Pure policy behind [`login_item_available`].
#[cfg(target_os = "windows")]
fn login_item_allowed(is_isolated: bool, development_host: bool, packaged: bool) -> bool {
    !is_isolated && !development_host && packaged
}

#[cfg(target_os = "windows")]
const LOGIN_ITEM_UNAVAILABLE: &str = "当前运行方式不支持开机自启。";

/// Login-item commands start this executable with a marker so the app knows
/// the launch came from Windows logon and keeps it non-elevated.
#[cfg(target_os = "windows")]
const LOGIN_RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(target_os = "windows")]
fn with_login_start_marker(command: &str) -> String {
    let trimmed = command.trim_end();
    if trimmed.ends_with(process::LOGIN_START_FLAG) {
        trimmed.to_owned()
    } else {
        format!("{trimmed} {}", process::LOGIN_START_FLAG)
    }
}

/// Adds the logon marker to the existing Run value written by NSH.
///
/// NSH and the installer both compare the quoted executable path and ignore
/// trailing arguments, so the login item still reads as enabled and is removed
/// by disabling it or uninstalling.
#[cfg(target_os = "windows")]
fn mark_login_item_start() {
    if genshin_go_core::local_db::data_dir_is_isolated()
        || std::env::var_os("NSH_APP_DIR").is_some()
    {
        return;
    }
    let Some(id) = login_item_app_id() else {
        return;
    };
    match read_login_run_value(&id) {
        Ok(Some(command)) => {
            let marked = with_login_start_marker(&command);
            if marked != command
                && let Err(error) = write_login_run_value(&id, &marked)
            {
                log::warn!("为开机自启写入登录启动标记失败：{error}");
            }
        }
        Ok(None) => {}
        Err(error) => log::warn!("读取开机自启登录项失败：{error}"),
    }
}

#[cfg(target_os = "windows")]
fn login_item_app_id() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let manifest = exe.parent()?.join("nsh/app.json");
    let text = fs::read_to_string(manifest).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value
        .get("id")?
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
}

#[cfg(target_os = "windows")]
fn read_login_run_value(name: &str) -> Result<Option<String>, String> {
    use windows::Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_UNSUPPORTED_TYPE, WIN32_ERROR},
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW},
    };
    use windows::core::HSTRING;
    let key = HSTRING::from(LOGIN_RUN_KEY);
    let value = HSTRING::from(name);
    let get = |data: Option<&mut Vec<u8>>, size: &mut u32| {
        #[expect(unsafe_code, reason = "Reads a REG_SZ login-item value from HKCU")]
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &key,
                &value,
                RRF_RT_REG_SZ,
                None,
                data.map(|bytes| bytes.as_mut_ptr().cast()),
                Some(size),
            )
        }
    };
    let missing =
        |code: WIN32_ERROR| code == ERROR_FILE_NOT_FOUND || code == ERROR_UNSUPPORTED_TYPE;
    let mut size = 0_u32;
    let code = get(None, &mut size);
    if missing(code) {
        return Ok(None);
    }
    if code.is_err() {
        return Err(format!("读取登录项失败（错误码 {}）", code.0));
    }
    for _ in 0..3 {
        let mut data = vec![0_u8; size as usize];
        let code = get(Some(&mut data), &mut size);
        if missing(code) {
            return Ok(None);
        }
        if code.is_ok() {
            data.truncate(size as usize);
            let units: Vec<u16> = data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|bytes| u16::from_le_bytes(*bytes))
                .collect();
            let len = units
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(units.len());
            return Ok(Some(String::from_utf16_lossy(&units[..len])));
        }
        if code != ERROR_MORE_DATA {
            return Err(format!("读取登录项失败（错误码 {}）", code.0));
        }
    }
    Err("登录项内容持续变化，未能读取".into())
}

#[cfg(target_os = "windows")]
fn write_login_run_value(name: &str, value: &str) -> Result<(), String> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    use windows::core::HSTRING;
    let data: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    let byte_len =
        u32::try_from(data.len().saturating_mul(2)).map_err(|_| "登录项内容过长".to_owned())?;
    #[expect(unsafe_code, reason = "Writes a REG_SZ login-item value to HKCU")]
    let code = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(LOGIN_RUN_KEY),
            &HSTRING::from(name),
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            byte_len,
        )
    };
    if code.is_err() {
        return Err(format!("写入登录项失败（错误码 {}）", code.0));
    }
    Ok(())
}

#[cfg(all(test, target_os = "windows"))]
mod login_marker_tests {
    use super::*;

    #[test]
    fn login_marker_is_appended_once_and_preserves_the_quoted_path() {
        assert_eq!(
            with_login_start_marker("\"C:\\Apps\\Genshin-Go.exe\""),
            "\"C:\\Apps\\Genshin-Go.exe\" --internal-login-start"
        );
        let marked = with_login_start_marker("\"C:\\Apps\\Genshin-Go.exe\"");
        assert_eq!(with_login_start_marker(&marked), marked);
    }

    #[test]
    fn login_item_is_only_available_for_packaged_default_data_dir_runs() {
        assert!(login_item_allowed(false, false, true));
        assert!(!login_item_allowed(true, false, true));
        assert!(!login_item_allowed(false, true, true));
        assert!(!login_item_allowed(false, false, false));
    }
}

#[cfg(target_os = "windows")]
impl crate::launcher::GameInstaller for NativeDesktopHost {
    fn pending(
        &self,
        kind: crate::game_install::DirectoryTaskKind,
    ) -> Result<Option<crate::game_install::PendingDirectoryTask>, String> {
        use crate::game_install::{DirectoryTaskKind, PendingDirectoryTask};
        let app_data = self.app_data.as_ref().map_err(Clone::clone)?;
        Ok(match kind {
            DirectoryTaskKind::Install => {
                crate::game_install::windows::pending(app_data)?.map(PendingDirectoryTask::Install)
            }
            DirectoryTaskKind::Update => crate::game_install::update_windows::pending(app_data)?
                .map(PendingDirectoryTask::Update),
            DirectoryTaskKind::Repair => crate::game_install::verify_windows::pending(app_data)?
                .map(PendingDirectoryTask::Repair),
            DirectoryTaskKind::Preload => crate::game_install::preload_windows::pending(app_data)?
                .map(PendingDirectoryTask::Preload),
        })
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one adapter dispatches every unified directory-task request"
    )]
    fn run(
        &self,
        request: crate::game_install::DirectoryTaskRequest,
        control: crate::game_install::DirectoryTaskControl,
    ) -> crate::game_install::DirectoryTaskOperation {
        use crate::game_install::{DirectoryTaskReport, DirectoryTaskRequest};
        let app_data = self.app_data.clone();
        let settings = self.settings.clone();
        Box::pin(async move {
            let app_data = app_data?;
            let runtime = tokio::runtime::Handle::current();
            match request {
                DirectoryTaskRequest::Install { parent } => {
                    tokio::task::spawn_blocking(move || {
                        crate::game_install::windows::install(
                            &app_data,
                            parent.as_deref(),
                            &control,
                            &runtime,
                            |dir| settings.set_default_directory(Some(dir)).map(|_| ()),
                        )
                        .map(DirectoryTaskReport::Install)
                    })
                    .await
                    .map_err(|error| format!("安装任务意外停止：{error}"))?
                }
                DirectoryTaskRequest::Update { directory } => {
                    tokio::task::spawn_blocking(move || {
                        crate::game_install::update_windows::update(
                            &app_data,
                            &directory,
                            &control,
                            &runtime,
                            None,
                            &process::game_running,
                        )
                        .map(DirectoryTaskReport::Update)
                    })
                    .await
                    .map_err(|error| format!("增量更新任务意外停止：{error}"))?
                }
                DirectoryTaskRequest::Verify { directory } => {
                    tokio::task::spawn_blocking(move || {
                        crate::game_install::verify_windows::verify(
                            &app_data, &directory, &control, &runtime, None,
                        )
                        .map(DirectoryTaskReport::Verify)
                    })
                    .await
                    .map_err(|error| format!("校验任务意外停止：{error}"))?
                }
                DirectoryTaskRequest::Repair { directory, files } => {
                    tokio::task::spawn_blocking(move || {
                        crate::game_install::verify_windows::repair(
                            &app_data,
                            &directory,
                            &files,
                            &control,
                            &runtime,
                            None,
                            &process::game_running,
                        )
                        .map(DirectoryTaskReport::Repair)
                    })
                    .await
                    .map_err(|error| format!("修复任务意外停止：{error}"))?
                }
                DirectoryTaskRequest::PreloadCheck { directory } => {
                    tokio::task::spawn_blocking(move || {
                        crate::game_install::preload_windows::check(
                            &app_data, &directory, &control, &runtime, None,
                        )
                        .map(DirectoryTaskReport::Preload)
                    })
                    .await
                    .map_err(|error| format!("预下载检查任务意外停止：{error}"))?
                }
                DirectoryTaskRequest::PreloadDownload { directory } => {
                    tokio::task::spawn_blocking(move || {
                        crate::game_install::preload_windows::download(
                            &app_data, &directory, &control, &runtime, None,
                        )
                        .map(DirectoryTaskReport::Preload)
                    })
                    .await
                    .map_err(|error| format!("预下载任务意外停止：{error}"))?
                }
                DirectoryTaskRequest::PreloadInstall { directory } => {
                    tokio::task::spawn_blocking(move || {
                        crate::game_install::preload_windows::install(
                            &app_data,
                            &directory,
                            &control,
                            &runtime,
                            None,
                            &process::game_running,
                        )
                        .map(DirectoryTaskReport::Preload)
                    })
                    .await
                    .map_err(|error| format!("预下载安装任务意外停止：{error}"))?
                }
                DirectoryTaskRequest::PreloadClear { directory } => {
                    tokio::task::spawn_blocking(move || {
                        crate::game_install::preload_windows::clear(&app_data, &directory)
                            .map(|()| DirectoryTaskReport::Cleared)
                    })
                    .await
                    .map_err(|error| format!("清理预下载任务意外停止：{error}"))?
                }
            }
        })
    }

    fn discard_pending(&self, kind: crate::game_install::DirectoryTaskKind) -> Result<(), String> {
        use crate::game_install::DirectoryTaskKind;
        let app_data = self.app_data.as_ref().map_err(Clone::clone)?;
        match kind {
            DirectoryTaskKind::Install => Err("当前环境不支持取消安装任务".into()),
            DirectoryTaskKind::Update => crate::game_install::update_windows::discard(app_data),
            DirectoryTaskKind::Repair => crate::game_install::verify_windows::discard(app_data),
            DirectoryTaskKind::Preload => crate::game_install::preload_windows::discard(app_data),
        }
    }
}

fn pick_directory(title: &'static str) -> DirectoryChoice {
    Box::pin(async move {
        nsh_core::element::pick_paths(nsh_core::file_dialog::OpenDialog::folders().title(title))
            .await
            .map(|paths| paths.and_then(|paths| paths.into_iter().next()))
    })
}

/// Returns a player-safe operating-system description for local diagnostics.
pub(crate) fn system_description() -> String {
    #[cfg(target_os = "windows")]
    {
        windows_environment::system_description()
    }
    #[cfg(not(target_os = "windows"))]
    {
        format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
    }
}

#[cfg(target_os = "windows")]
mod windows_environment {
    use super::{Path, PathBuf};
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::{
            Foundation::ERROR_SUCCESS,
            System::Registry::{
                HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY,
                KEY_WOW64_64KEY, REG_SAM_FLAGS, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW,
                RegGetValueW, RegOpenKeyExW,
            },
        },
        core::{PCWSTR, PWSTR},
    };

    fn wide(value: &std::ffi::OsStr) -> Vec<u16> {
        value.encode_wide().chain(Some(0)).collect()
    }

    struct Key(HKEY);
    impl Drop for Key {
        #[expect(unsafe_code, reason = "Releases the registry handle owned by this key")]
        fn drop(&mut self) {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    #[expect(
        unsafe_code,
        reason = "Opens a registry key using live UTF-16 storage and an output handle"
    )]
    fn open(root: HKEY, path: &str, view: REG_SAM_FLAGS) -> Option<Key> {
        let name = wide(std::ffi::OsStr::new(path));
        let mut handle = HKEY::default();
        (unsafe {
            RegOpenKeyExW(
                root,
                PCWSTR(name.as_ptr()),
                None,
                KEY_READ | view,
                &raw mut handle,
            )
        } == ERROR_SUCCESS)
            .then(|| Key(handle))
    }

    #[expect(unsafe_code, reason = "Reads registry data into a sized UTF-16 buffer")]
    fn value(key: &Key, name: &str) -> Option<String> {
        let name = wide(std::ffi::OsStr::new(name));
        let mut bytes = 0;
        unsafe {
            if RegGetValueW(
                key.0,
                PCWSTR::null(),
                PCWSTR(name.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                None,
                Some(&raw mut bytes),
            ) != ERROR_SUCCESS
                || bytes > 65536
            {
                return None;
            }
            let mut buffer = vec![0_u16; bytes as usize / 2 + 1];
            if RegGetValueW(
                key.0,
                PCWSTR::null(),
                PCWSTR(name.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&raw mut bytes),
            ) != ERROR_SUCCESS
            {
                return None;
            }
            let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
            String::from_utf16(&buffer[..end]).ok()
        }
    }

    /// Reads the Windows product name, release, and build for diagnostics.
    pub(super) fn system_description() -> String {
        let fallback = format!("Windows ({})", std::env::consts::ARCH);
        let path = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
        for view in [KEY_WOW64_64KEY, REG_SAM_FLAGS(0)] {
            let Some(key) = open(HKEY_LOCAL_MACHINE, path, view) else {
                continue;
            };
            let mut parts = Vec::new();
            for (name, prefix) in [
                ("ProductName", ""),
                ("DisplayVersion", ""),
                ("CurrentBuildNumber", "build "),
            ] {
                if let Some(value) = value(&key, name)
                    .map(|value| value.trim().to_owned())
                    .filter(|value| !value.is_empty())
                {
                    parts.push(format!("{prefix}{value}"));
                }
            }
            if !parts.is_empty() {
                return parts.join(" ");
            }
        }
        fallback
    }

    #[expect(
        unsafe_code,
        reason = "Enumerates registry names into a fixed Windows key-name buffer"
    )]
    pub(super) fn registry_directories() -> Vec<PathBuf> {
        let mut result = Vec::new();
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
                let Some(uninstall) = open(
                    root,
                    "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                    view,
                ) else {
                    continue;
                };
                for index in 0..10000 {
                    let mut name = [0_u16; 256];
                    let mut length = 256_u32;
                    // Registry key names have at most 255 UTF-16 code units.
                    let status = unsafe {
                        RegEnumKeyExW(
                            uninstall.0,
                            index,
                            Some(PWSTR(name.as_mut_ptr())),
                            &raw mut length,
                            None,
                            None,
                            None,
                            None,
                        )
                    };
                    if status != ERROR_SUCCESS {
                        break;
                    }
                    let name = String::from_utf16_lossy(&name[..length as usize]);
                    let Some(key) = open(uninstall.0, &name, view) else {
                        continue;
                    };
                    if !name.starts_with("hk4e_cn")
                        && value(&key, "GameBiz").as_deref() != Some("hk4e_cn")
                        && value(&key, "DisplayName").as_deref() != Some("原神")
                    {
                        continue;
                    }
                    for field in ["InstallLocation", "InstallPath"] {
                        if let Some(path) = value(&key, field) {
                            result.push(path.into());
                        }
                    }
                    if let Some(icon) = value(&key, "DisplayIcon") {
                        let path = icon
                            .rsplit_once(',')
                            .filter(|(_, suffix)| suffix.trim().parse::<i32>().is_ok())
                            .map_or(icon.as_str(), |(path, _)| path)
                            .trim()
                            .trim_matches('"');
                        if let Some(parent) = Path::new(path).parent() {
                            result.push(parent.into());
                        }
                    }
                }
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use genshin_go_core::local_db::AppDataDir;

    fn sandbox() -> Result<PathBuf, Box<dyn std::error::Error>> {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/t01-fixtures")
            .join(format!("{}-{unique}", std::process::id()));
        fs::create_dir_all(&path)?;
        Ok(path)
    }

    fn installation(root: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let path = root.join("原神 Game");
        fs::create_dir_all(path.join("YuanShen_Data"))?;
        fs::write(path.join("YuanShen.exe"), b"fixture: never executed")?;
        fs::write(
            path.join("config.ini"),
            "[General]\ngame_version=6.0.0\nchannel=1\nsub_channel=1\ngame_biz=hk4e_cn\n",
        )?;
        Ok(path)
    }

    #[test]
    fn native_desktop_accepts_a_legacy_launcher_and_rejects_a_channel_installation()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox()?;
        let game = installation(&root)?;
        fs::write(
            root.join("config.ini"),
            "[launcher]\ngame_install_path=原神 Game\n",
        )?;
        let desktop = NativeDesktopHost::new(AppDataDir::new(&root), Settings::memory());
        let expected = desktop.validate(&game)?;
        assert_eq!(desktop.validate(&root)?, expected);
        fs::write(
            game.join("config.ini"),
            "[General]\ngame_version=6.0.0\nchannel=14\nsub_channel=0\n",
        )?;
        assert!(desktop.validate(&game).is_err());
        Ok(())
    }

    #[test]
    fn saved_default_survives_a_new_settings_reader_and_can_be_replaced()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox()?;
        let app_data = AppDataDir::new(root.join("config"))?;
        let path = app_data.settings_path();
        let first = Settings::open(&path);
        assert_eq!(first.default_directory()?, None);
        let game = installation(&root)?;
        let game = validate_installation(&game)?;
        first.set_default_directory(Some(&game))?;
        let reopened = Settings::open(&path);
        assert_eq!(reopened.default_directory()?, Some(game.clone()));
        let other = root.join("another installation");
        reopened.set_default_directory(Some(&other))?;
        assert_eq!(reopened.default_directory()?, Some(other));
        fs::write(&path, b"corrupt json")?;
        let recovered = Settings::open(&path);
        assert_eq!(recovered.default_directory()?, Some(game));
        Ok(())
    }

    #[test]
    fn native_desktop_rejects_missing_game_files() -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox()?;
        let game = installation(&root)?;
        let desktop = NativeDesktopHost::new(AppDataDir::new(&root), Settings::memory());
        fs::remove_file(game.join("YuanShen.exe"))?;
        assert!(desktop.validate(&game).is_err());
        Ok(())
    }

    #[test]
    fn capture_clock_overrides_playtime_sample_and_production_keeps_live_sample() {
        let fixed = crate::capture_clock::parse_fixed_clock(Some("1798531380"), Some("28800"));
        let live = crate::launcher::PlaytimeSample {
            running: true,
            wall_clock: std::time::UNIX_EPOCH + std::time::Duration::from_secs(42),
            active: std::time::Duration::from_secs(120),
        };
        let captured = resolve_playtime_sample(Ok(live), fixed)
            .unwrap_or_else(|error| panic!("fixed capture sample failed: {error}"));
        assert!(!captured.running);
        assert_eq!(
            captured
                .wall_clock
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|elapsed| elapsed.as_secs()),
            Some(1_798_531_380)
        );
        assert_eq!(captured.active, std::time::Duration::ZERO);
        assert_eq!(resolve_playtime_sample(Ok(live), None), Ok(live));
        assert_eq!(
            resolve_playtime_sample(Err("probe failed".into()), fixed),
            Ok(captured)
        );
    }

    #[test]
    fn sign_in_day_uses_real_beijing_date_unless_capture_override_is_set() {
        // 2026-12-29 12:34:56 at UTC+8 = 2026-12-29 04:34:56 UTC.
        let now = 1_798_518_896_u64;
        assert_eq!(
            resolved_sign_in_day(Some(now), None),
            Some(genshin_go_core::miyoushe::beijing_day(now))
        );
        assert_eq!(resolved_sign_in_day(Some(now), Some(20_816)), Some(20_816));
        assert_eq!(resolved_sign_in_day(None, Some(20_816)), Some(20_816));
        assert_eq!(resolved_sign_in_day(None, None), None);
    }

    #[test]
    fn native_desktop_never_requests_elevation_without_a_desktop_entry()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox()?;
        let desktop = NativeDesktopHost::new(AppDataDir::new(&root), Settings::memory());
        assert_eq!(
            desktop.restart_elevated(),
            Err(crate::launcher::ElevatedRestartError::Unsupported)
        );
        Ok(())
    }
}
