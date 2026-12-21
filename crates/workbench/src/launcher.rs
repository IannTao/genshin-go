//! Application boundary shared by the native root and the isolated test host.

pub mod embedded;
#[cfg(test)]
#[path = "launcher/tests/fixtures.rs"]
pub(crate) mod fixtures;
mod home;
pub(crate) mod home_game_bridge;
mod launch;
#[cfg(test)]
#[path = "launcher/tests/page_harness.rs"]
pub(crate) mod page_harness;
#[cfg(test)]
#[path = "launcher/presets/tests.rs"]
mod presets;
mod settings;
pub(crate) mod sidebar;
#[cfg(test)]
mod tests;
mod topbar;

use crate::error_text::{Notice, danger};
use crate::game_install::{
    DirectoryTaskControl, DirectoryTaskKind, DirectoryTaskOperation, DirectoryTaskRequest,
    InstallSession, PendingDirectoryTask,
};
use crate::game_proxy::{GameProxyAccess, GameProxyPort};
use crate::local_db::{AppDataDir, LocalDb};
use crate::role_data::RoleDataRevisions;
use crate::settings::Settings;
pub use embedded::{Workbench, WorkbenchEvent, WorkbenchProps};
use genshin_go_core::settings::{OnCloseBehavior, WindowSettings};
use genshin_go_ui::components::{action_button, hairline, vertical_hairline};
use genshin_go_ui::icons;
use genshin_go_ui::spacing::{CONTENT_MAX_WIDTH, CONTENT_NARROW_MAX_WIDTH, CONTENT_WIDE_MAX_WIDTH};
use genshin_go_ui::tokens::{INK, PAPER};
use genshin_go_ui::typography::control_text;
use home::{DirectoryControls, game_management, home};
pub use home_game_bridge::NativeHomeGame;
use launch::GameLauncher;
use nsh_core::desktop::{QuitMode, WindowAttributes, WindowKind};
use nsh_core::element::desktop::{
    MenuItem, WindowRef, current_window, on_reopen, quit, set_quit_mode, set_tray, tray,
    window as app_window,
};
use nsh_core::prelude::*;
pub use settings::NativeSettings;
use settings::SettingsBridge;
use settings::{PreferencesController, SettingsRuntime, SettingsStore, settings_page};
use sidebar::{AccountSidebarState, panel, panel_with_actions, sidebar};
use std::{
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    rc::Rc,
    time::{Duration, SystemTime},
};
use topbar::topbar;

#[cfg(feature = "fixture")]
thread_local! {
    static FIXTURE_RUNTIME: std::cell::RefCell<Option<WorkbenchRuntime>> =
        const { std::cell::RefCell::new(None) };
}

/// Installs the isolated fixture runtime used by embedded TSX workbench tests.
#[cfg(feature = "fixture")]
pub fn install_fixture_runtime(runtime: WorkbenchRuntime) {
    FIXTURE_RUNTIME.with(|slot| *slot.borrow_mut() = Some(runtime));
}

#[cfg(feature = "fixture")]
fn embedded_runtime() -> WorkbenchRuntime {
    FIXTURE_RUNTIME
        .with(|slot| slot.borrow().clone())
        .unwrap_or_else(WorkbenchRuntime::native)
}

/// Represents an asynchronous directory selection result.
pub type DirectoryChoice = Pin<Box<dyn Future<Output = Result<Option<PathBuf>, String>>>>;

/// Reports whether the game process created by this launch is still running.
pub type GameProcess = Box<dyn Fn() -> bool>;

/// Starts the game with enabled plugins and reports the resulting process handle.
pub type PluginLaunch = Pin<Box<dyn Future<Output = Result<Option<GameProcess>, String>>>>;

/// Represents the synchronous or asynchronous launch outcome from [`DesktopHost::launch_game`].
pub enum GameLaunch {
    /// Launch completed synchronously without deferred plugin injection.
    Ready(Result<Option<GameProcess>, String>),
    /// Launch requires asynchronous plugin injection on Windows.
    Pending(PluginLaunch),
}

/// Identifies why the workbench requests a native directory picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectoryPurpose {
    /// Selects an existing official `YuanShen.exe` game installation directory.
    GameInstallation,
    /// Selects a parent directory under which a new official installation is placed.
    InstallParent,
}

/// One raw Ethernet frame delivered by the built-in packet capture source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturedFrame {
    bytes: Vec<u8>,
}

impl CapturedFrame {
    /// Wraps one captured Ethernet frame.
    #[must_use]
    pub fn new(bytes: Vec<u8>) -> Self {
        Self { bytes }
    }

    /// Returns the frame bytes without consuming the frame.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// Reads the next raw frame from an active capture source.
///
/// `Ok(None)` marks a recorded fixture that has no more frames. A live helper
/// that exits early reports `Err` because an unfinished relay is a failure.
pub type CaptureRead = Pin<Box<dyn Future<Output = Result<Option<CapturedFrame>, String>>>>;

/// Owns one packet capture source and requests its cleanup when dropped.
pub struct CaptureSession {
    next: Box<dyn Fn() -> CaptureRead>,
    close: Option<Box<dyn FnOnce()>>,
}

impl CaptureSession {
    /// Creates a session from its frame reader and close request.
    pub fn new(next: impl Fn() -> CaptureRead + 'static, close: impl FnOnce() + 'static) -> Self {
        Self {
            next: Box::new(next),
            close: Some(Box::new(close)),
        }
    }

    /// Reads the next captured frame from this session.
    pub fn next_frame(&self) -> CaptureRead {
        (self.next)()
    }
}

impl Drop for CaptureSession {
    fn drop(&mut self) {
        if let Some(close) = self.close.take() {
            close();
        }
    }
}

/// Starts the elevated built-in capture helper for one sync.
#[cfg(target_os = "windows")]
pub type CaptureLaunch = Pin<Box<dyn Future<Output = Result<CaptureSession, String>>>>;

/// Preloaded credentials for one `MiYouShe` calculator material sync.
pub use genshin_go_core::miyoushe::materials::MaterialSyncRequest;

/// Outstanding `MiYouShe` calculator material sync keyed to GOOD material counts.
pub type MaterialSyncOperation = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<std::collections::BTreeMap<String, u32>, String>>>,
>;

/// Narrow remote `MiYouShe` port used for account authorization and sign-in.
pub trait MiyoushePort {
    /// Creates a new QR authorization session for the given local device identifier.
    fn create_qr(
        &self,
        _device_id: String,
    ) -> crate::accounts::AccountOperation<crate::accounts::QrSession> {
        Box::pin(async { Err("当前仅支持 Windows 扫码授权".into()) })
    }

    /// Retrieves the current state of a QR authorization session.
    fn poll_qr(
        &self,
        _qr: crate::accounts::QrSession,
    ) -> crate::accounts::AccountOperation<crate::accounts::QrStatus> {
        Box::pin(async { Err("当前仅支持 Windows 扫码授权".into()) })
    }

    /// Resolves the unique game `UID` associated with the scanned authorization.
    fn verify_uid(
        &self,
        _authorization: crate::accounts::Authorization,
        _device_id: String,
    ) -> crate::accounts::AccountOperation<String> {
        Box::pin(async { Err("当前仅支持 Windows 账号归属验证".into()) })
    }

    /// Resolves the official game role metadata associated with the scanned authorization.
    fn verify_role(
        &self,
        authorization: crate::accounts::Authorization,
        device_id: String,
    ) -> crate::accounts::AccountOperation<genshin_go_core::model::VerifiedRoleInfo> {
        let operation = self.verify_uid(authorization, device_id);
        Box::pin(async move {
            operation
                .await
                .map(|uid| genshin_go_core::model::VerifiedRoleInfo {
                    uid,
                    nickname: None,
                    region_name: None,
                    adventure_rank: None,
                })
        })
    }

    /// Checks a saved account authorization with the remote `MiYouShe` service.
    fn check_authorization(
        &self,
        _authorization: crate::accounts::Authorization,
        _device_id: String,
    ) -> crate::accounts::AccountOperation<bool> {
        Box::pin(async { Err("当前仅支持 Windows 授权验证".into()) })
    }

    /// Fetches the battle chronicle overview for the authorized account's UID.
    fn fetch_account_profile(
        &self,
        _request: genshin_go_core::miyoushe::game_record::GameRecordRequest,
    ) -> genshin_go_core::miyoushe::game_record::GameRecordOperation {
        Box::pin(async {
            Err(
                genshin_go_core::miyoushe::game_record::GameRecordFailure::Other(
                    "当前仅支持 Windows 米游社战绩同步".into(),
                ),
            )
        })
    }

    /// Samples the shared sign-in clock (Beijing day and cumulative suspend time).
    fn sign_in_clock(&self) -> Option<crate::sign_in::Clock> {
        None
    }

    /// Checks or submits today's community sign-in using preloaded credentials and guard.
    fn community_sign_in(
        &self,
        _request: genshin_go_core::miyoushe::community_sign_in::SignInRequest,
    ) -> genshin_go_core::miyoushe::community_sign_in::Operation {
        Box::pin(async {
            Err(crate::sign_in::Failure::Other(
                "当前仅支持 Windows 社区签到".into(),
            ))
        })
    }

    /// Checks or submits today's Genshin game sign-in using preloaded credentials and guard.
    fn game_sign_in(
        &self,
        _request: crate::game_sign_in::GameSignInRequest,
    ) -> crate::game_sign_in::Operation {
        Box::pin(async {
            Err(crate::sign_in::Failure::Other(
                crate::game_sign_in::UNSUPPORTED.into(),
            ))
        })
    }

    /// Fetches the authorized UID's growth materials from the `MiYouShe` calculator.
    fn sync_mihoyo_materials(&self, _request: MaterialSyncRequest) -> MaterialSyncOperation {
        Box::pin(async { Err("当前仅支持 Windows 米游社材料同步".into()) })
    }
}

/// Default [`MiyoushePort`] adapter returning unsupported errors for all remote actions.
#[derive(Clone, Copy, Default)]
pub struct NoopMiyoushePort;

impl MiyoushePort for NoopMiyoushePort {}

/// Unified official game directory-task capability exposed by Windows [`DesktopHost`] adapters.
pub trait GameInstaller {
    /// Reads the saved unfinished task for `kind`, if present.
    fn pending(&self, _kind: DirectoryTaskKind) -> Result<Option<PendingDirectoryTask>, String> {
        Ok(None)
    }

    /// Runs one install, update, verify, repair, or preload operation.
    fn run(
        &self,
        _request: DirectoryTaskRequest,
        _control: DirectoryTaskControl,
    ) -> DirectoryTaskOperation {
        Box::pin(async { Err("当前环境不支持该目录任务".into()) })
    }

    /// Drops a saved task that waits only for administrator rights.
    ///
    /// Only a task that never touched the game files may be dropped; an
    /// already running task is refused.
    fn discard_pending(&self, _kind: DirectoryTaskKind) -> Result<(), String> {
        Err("当前环境不支持取消待处理任务".into())
    }
}

/// The elevation state of the currently running launcher process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElevationStatus {
    /// The process already holds an administrator token.
    Elevated,
    /// The process runs with a standard user token.
    Standard,
    /// This environment has no Windows elevation support.
    Unsupported,
}

/// Why an administrator restart did not happen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ElevatedRestartError {
    /// The user declined the Windows UAC prompt.
    Cancelled,
    /// This environment cannot request elevation.
    Unsupported,
    /// Windows could not start the elevated launcher.
    Failed(String),
}

impl ElevatedRestartError {
    /// Returns the player-facing reason for the failed restart.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Cancelled => "已取消管理员权限请求".to_owned(),
            Self::Unsupported => "当前运行方式不支持以管理员身份启动".to_owned(),
            Self::Failed(error) => error.clone(),
        }
    }
}

/// Why automatic elevation on startup must not run in this process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupElevationBlock {
    /// The login item started this process; login starts stay non-elevated.
    LaunchedAtLogin,
    /// This process is already an elevated hand-off that still lacks a token.
    HandoffLoopGuard,
}

/// One read-only sample of the game process and both system clocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaytimeSample {
    /// Whether at least one local `YuanShen.exe` process is alive.
    pub running: bool,
    /// System wall clock at sampling time.
    pub wall_clock: SystemTime,
    /// Windows unbiased running time since boot, excluding sleep and hibernation.
    pub active: Duration,
}

/// Narrow desktop environment seam for game directories, launching, folders, capture, and playtime.
pub trait DesktopHost {
    /// Discovers supported official game installations on the local machine.
    fn discover(&self) -> Result<Vec<PathBuf>, String> {
        Ok(Vec::new())
    }

    /// Validates and normalizes a candidate game installation directory.
    fn validate(&self, _directory: &Path) -> Result<PathBuf, String> {
        Err("当前环境不支持校验游戏目录".into())
    }

    /// Opens the platform directory picker for the specified [`DirectoryPurpose`].
    fn pick_directory(&self, _purpose: DirectoryPurpose) -> DirectoryChoice {
        Box::pin(async { Err("当前环境不支持选择本地目录".into()) })
    }

    /// Requests a game launch from a validated directory, optionally with ordered plugin DLLs.
    fn launch_game(&self, _directory: &Path, _plugins: &[PathBuf]) -> GameLaunch {
        GameLaunch::Ready(Err("当前仅支持 Windows 启动游戏".into()))
    }

    /// Opens a local directory in the system file manager.
    fn open_directory(&self, _directory: &Path) -> Result<(), String> {
        Err("当前环境不支持打开系统文件夹".into())
    }

    /// Opens an HTTPS page in the user's default browser.
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Err("当前环境不支持打开浏览器".into())
    }

    /// Starts the elevated built-in capture helper, or returns an unsupported error.
    ///
    /// A failure here only ends packet capture; callers keep the normal game
    /// launch path available.
    #[cfg(target_os = "windows")]
    fn start_capture(&self) -> CaptureLaunch {
        Box::pin(async { Err("当前环境不支持内置抓包".into()) })
    }

    /// Returns the optional [`GameInstaller`] adapter supported by this desktop host.
    fn installer(&self) -> Option<&dyn GameInstaller> {
        None
    }

    /// Samples whether the local game process is alive and the system clocks used for playtime.
    fn playtime_sample(&self) -> Result<PlaytimeSample, String> {
        Err("当前环境不支持检测原神运行状态".into())
    }

    /// Reads the system's login-item state for this app.
    fn login_item(&self) -> LoginItemRead {
        Box::pin(async { LoginItemState::Unavailable })
    }

    /// Changes the system's login-item state for this app.
    fn set_login_item(&self, _enabled: bool) -> LoginItemWrite {
        Box::pin(async { Err("当前环境不支持开机自启".into()) })
    }

    /// Reports whether this launcher process already holds administrator rights.
    fn elevation_status(&self) -> ElevationStatus {
        ElevationStatus::Unsupported
    }

    /// Requests a UAC elevated restart of this launcher with its original
    /// arguments and working directory.
    ///
    /// On success the current process exits after the elevated instance takes
    /// over; on cancellation or failure this instance stays usable.
    fn restart_elevated(&self) -> Result<(), ElevatedRestartError> {
        Err(ElevatedRestartError::Unsupported)
    }

    /// Reports whether a startup start should skip automatic elevation.
    fn startup_elevation_block(&self) -> Option<StartupElevationBlock> {
        None
    }
}

/// The system's login-item state for the running application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginItemState {
    /// The app opens when the user logs in.
    Enabled,
    /// No login item starts this copy of the app.
    Disabled,
    /// This run has no login item (development host, embedded view, or an unsupported platform).
    Unavailable,
}

/// Asynchronous read of [`LoginItemState`].
pub type LoginItemRead = Pin<Box<dyn Future<Output = LoginItemState>>>;

/// Asynchronous change of the app's login item, reporting the state afterwards.
pub type LoginItemWrite = Pin<Box<dyn Future<Output = Result<LoginItemState, String>>>>;

/// Default [`DesktopHost`] adapter returning empty discovery state and unsupported write errors.
#[derive(Clone, Copy, Default)]
pub struct NoopDesktopHost;

impl DesktopHost for NoopDesktopHost {}

/// Composable runtime dependencies supplied to [`launcher`].
#[derive(Clone)]
pub struct WorkbenchRuntime {
    /// Resolved local application data directory, or resolution error.
    pub app_data: Result<AppDataDir, String>,
    /// Handle to the local `SQLite` store, or initialization error.
    pub local_db: Result<LocalDb, String>,
    /// Remote `MiYouShe` port adapter used for account, sign-in, and sync calls.
    pub miyoushe: Rc<dyn MiyoushePort>,
    /// Optional desktop host adapter enabling home, game install, and plugin panels.
    pub desktop: Option<Rc<dyn DesktopHost>>,
    /// First-party in-game agent port used by preset and proxy status views.
    pub game_proxy: Rc<dyn GameProxyPort>,
    /// Single writer of `settings.json` shared by the shell and install tasks.
    pub settings: Settings,
}

impl WorkbenchRuntime {
    /// Builds the default native runtime backed by the platform `AppDataDir` and adapters.
    #[must_use]
    pub fn native() -> Self {
        let app_data = AppDataDir::resolve_default();
        let local_db = app_data
            .as_ref()
            .map(|dir| LocalDb::open_deferred(dir.clone()))
            .map_err(Clone::clone);
        let settings = app_data.as_ref().map_or_else(
            |_| Settings::memory(),
            |dir| Settings::open(&dir.settings_path()),
        );
        #[cfg(target_os = "windows")]
        let miyoushe: Rc<dyn MiyoushePort> =
            Rc::new(crate::native_environment::NativeMiyousheAdapter);
        #[cfg(not(target_os = "windows"))]
        let miyoushe: Rc<dyn MiyoushePort> = Rc::new(NoopMiyoushePort);
        let desktop: Option<Rc<dyn DesktopHost>> = Some(Rc::new(
            crate::native_environment::NativeDesktopHost::new(app_data.clone(), settings.clone()),
        ));
        Self {
            app_data,
            local_db,
            miyoushe,
            desktop,
            game_proxy: Rc::new(crate::game_proxy::NoopGameProxyPort),
            settings,
        }
    }

    /// Builds a minimal companion runtime from an open [`LocalDb`] with no [`DesktopHost`].
    #[must_use]
    pub fn with_local_db(db: LocalDb) -> Self {
        let settings = Settings::open(&db.app_data().settings_path());
        Self {
            app_data: Ok(db.app_data().clone()),
            local_db: Ok(db),
            miyoushe: Rc::new(NoopMiyoushePort),
            desktop: None,
            game_proxy: Rc::new(crate::game_proxy::NoopGameProxyPort),
            settings,
        }
    }

    /// Builds a headless companion runtime with deferred database initialization from `app_data`.
    #[must_use]
    pub fn headless(app_data: Result<AppDataDir, String>) -> Self {
        let local_db = app_data
            .as_ref()
            .map(|dir| LocalDb::open_deferred(dir.clone()))
            .map_err(Clone::clone);
        let settings = app_data.as_ref().map_or_else(
            |_| Settings::memory(),
            |dir| Settings::open(&dir.settings_path()),
        );
        Self {
            app_data,
            local_db,
            miyoushe: Rc::new(NoopMiyoushePort),
            desktop: None,
            game_proxy: Rc::new(crate::game_proxy::NoopGameProxyPort),
            settings,
        }
    }

    /// Keeps appearance preferences in memory: layout tests do not persist them.
    ///
    /// Layout tests drive hundreds of sidebar and theme presses; persisting each
    /// one lets a transient Windows file-replace failure turn a press into a
    /// no-op. Swapping the shared module keeps every writer (UI thread and
    /// install tasks) on the same in-memory snapshot.
    #[cfg(test)]
    #[must_use]
    pub fn with_in_memory_settings(mut self) -> Self {
        self.settings = Settings::memory();
        self
    }

    /// Replaces the [`MiyoushePort`] adapter on this runtime.
    #[must_use]
    pub fn with_miyoushe(mut self, miyoushe: Rc<dyn MiyoushePort>) -> Self {
        self.miyoushe = miyoushe;
        self
    }

    /// Replaces the [`GameProxyPort`] adapter on this runtime.
    #[must_use]
    pub fn with_game_proxy(mut self, game_proxy: Rc<dyn GameProxyPort>) -> Self {
        self.game_proxy = game_proxy;
        self
    }

    /// Attaches a [`DesktopHost`] adapter to enable desktop management pages.
    #[must_use]
    pub fn with_desktop(mut self, desktop: Rc<dyn DesktopHost>) -> Self {
        self.desktop = Some(desktop);
        self
    }
}

#[derive(Clone, PartialEq)]
enum SavedDirectory {
    Valid(PathBuf),
    Invalid(PathBuf),
}

#[derive(Clone, PartialEq)]
struct InstallationState {
    directories: Vec<PathBuf>,
    candidate: Option<PathBuf>,
    saved: Option<SavedDirectory>,
    message: Option<Notice>,
    editing: bool,
}

impl InstallationState {
    fn launch_directory(&self) -> Option<&Path> {
        match &self.saved {
            Some(SavedDirectory::Valid(path)) => Some(path),
            _ => None,
        }
    }

    fn chosen_candidate(&self) -> Option<&Path> {
        if let [only] = self.directories.as_slice() {
            Some(only)
        } else {
            self.candidate.as_deref()
        }
    }
}

fn find_installations(desktop: &dyn DesktopHost, settings: &Settings) -> InstallationState {
    let mut state = InstallationState {
        directories: Vec::new(),
        candidate: None,
        saved: None,
        message: None,
        editing: false,
    };
    match desktop.discover() {
        Ok(paths) => state.directories = paths,
        Err(error) => {
            log::warn!("自动查找游戏目录失败：{error}");
            state.message = Some(danger(format!("自动查找失败：{error}。请选择游戏目录。")));
        }
    }
    match settings.default_directory() {
        Ok(Some(directory)) => match desktop.validate(&directory) {
            Ok(directory) => state.saved = Some(SavedDirectory::Valid(directory)),
            Err(error) => {
                log::warn!("默认游戏目录已失效：{error}");
                state.saved = Some(SavedDirectory::Invalid(directory));
                state.message = Some(danger(format!(
                    "默认目录已失效：{error}。请重新选择游戏目录。"
                )));
            }
        },
        Ok(None) => {}
        Err(error) => {
            log::warn!("读取默认游戏目录失败：{error}");
            state.message = Some(danger(format!(
                "读取默认目录失败：{error}。请重新选择游戏目录。"
            )));
        }
    }
    if state.message.is_none() && state.launch_directory().is_none() {
        state.message = Some(if state.directories.is_empty() {
            if desktop.installer().is_some() {
                Notice::warning("未找到游戏。可选择已有游戏目录，或下载国服官服。")
            } else {
                Notice::warning("未找到游戏，请先安装国服官服，再选择游戏目录。")
            }
        } else {
            Notice::info("请选择游戏目录并设为默认目录。")
        });
    }
    state
}

fn select(
    desktop: &dyn DesktopHost,
    settings: &Settings,
    state: Signal<InstallationState>,
    path: &Path,
) {
    let directory = match desktop.validate(path) {
        Ok(directory) => directory,
        Err(error) => {
            log::warn!("校验游戏目录失败：{error}");
            state.update(|s| s.message = Some(danger(format!("无法选择目录：{error}"))));
            return;
        }
    };
    match settings.set_default_directory(Some(&directory)) {
        Ok(_) => set_default(state, directory),
        Err(error) => {
            log::warn!("保存默认游戏目录失败：{error}");
            state.update(|s| s.message = Some(danger(format!("无法保存默认目录：{error}"))));
        }
    }
}

fn set_default(state: Signal<InstallationState>, directory: PathBuf) {
    let Some(mut next) = state.try_get() else {
        return;
    };
    next.saved = Some(SavedDirectory::Valid(directory));
    next.candidate = None;
    next.message = Some(Notice::success("默认目录已保存"));
    next.editing = false;
    let _ = state.try_set(next);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Home,
    Game,
    Account,
    Profile,
    #[cfg(target_os = "windows")]
    Wishes,
    #[cfg(target_os = "windows")]
    Inventory,
    #[cfg(target_os = "windows")]
    Achievements,
    Encyclopedia,
    Plugins,
    Settings,
}

#[derive(Clone, Copy)]
struct PageMeta {
    test_id: &'static str,
    icon: &'static str,
    label: &'static str,
}

impl Page {
    const MAIN: &'static [Self] = &[
        Self::Home,
        Self::Game,
        Self::Profile,
        #[cfg(target_os = "windows")]
        Self::Wishes,
        #[cfg(target_os = "windows")]
        Self::Inventory,
        #[cfg(target_os = "windows")]
        Self::Achievements,
        Self::Encyclopedia,
        Self::Plugins,
    ];

    fn meta(self) -> PageMeta {
        match self {
            Self::Home => PageMeta {
                test_id: "nav-home",
                icon: icons::HOME,
                label: "首页",
            },
            Self::Game => PageMeta {
                test_id: "nav-game",
                icon: icons::GAMEPAD,
                label: "游戏管理",
            },
            Self::Account => PageMeta {
                test_id: "nav-account",
                icon: icons::USER,
                label: "账号管理",
            },
            Self::Profile => PageMeta {
                test_id: "nav-profile",
                icon: icons::USERS,
                label: "已拥有角色",
            },
            #[cfg(target_os = "windows")]
            Self::Wishes => PageMeta {
                test_id: "nav-wishes",
                icon: icons::SPARKLES,
                label: "祈愿分析",
            },
            #[cfg(target_os = "windows")]
            Self::Inventory => PageMeta {
                test_id: "nav-inventory",
                icon: icons::PACKAGE,
                label: "背包仓库",
            },
            #[cfg(target_os = "windows")]
            Self::Achievements => PageMeta {
                test_id: "nav-achievements",
                icon: icons::TROPHY,
                label: "成就管理",
            },
            Self::Encyclopedia => PageMeta {
                test_id: "nav-encyclopedia",
                icon: icons::DATABASE,
                label: "游戏资料库",
            },
            Self::Plugins => PageMeta {
                test_id: "nav-plugins",
                icon: icons::PUZZLE,
                label: "插件管理",
            },
            Self::Settings => PageMeta {
                test_id: "nav-settings",
                icon: icons::SETTINGS,
                label: "系统设置",
            },
        }
    }

    fn requires_desktop(self) -> bool {
        matches!(self, Self::Home | Self::Game | Self::Plugins)
    }

    pub(crate) fn label(self) -> &'static str {
        self.meta().label
    }

    /// Content shell max width tier for this page.
    pub(super) const fn max_width(self) -> f32 {
        match self {
            Self::Settings => CONTENT_NARROW_MAX_WIDTH,
            #[cfg(target_os = "windows")]
            Self::Account
            | Self::Wishes
            | Self::Inventory
            | Self::Achievements
            | Self::Encyclopedia => CONTENT_WIDE_MAX_WIDTH,
            #[cfg(not(target_os = "windows"))]
            Self::Account | Self::Encyclopedia => CONTENT_WIDE_MAX_WIDTH,
            _ => CONTENT_MAX_WIDTH,
        }
    }

    /// 可选页面级副标题；仅在存在真实上下文补充（非复读导航项）时返回。
    pub(crate) const fn subtitle(self) -> Option<&'static str> {
        let _ = self;
        None
    }

    /// Stable page key shared with the TSX shell navigation.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Game => "game",
            Self::Account => "account",
            Self::Profile => "profile",
            #[cfg(target_os = "windows")]
            Self::Wishes => "wishes",
            #[cfg(target_os = "windows")]
            Self::Inventory => "inventory",
            #[cfg(target_os = "windows")]
            Self::Achievements => "achievements",
            Self::Encyclopedia => "encyclopedia",
            Self::Plugins => "plugins",
            Self::Settings => "settings",
        }
    }

    /// Parses a page key from the TSX shell navigation.
    pub(crate) fn from_key(key: &str) -> Option<Self> {
        match key {
            "home" => Some(Self::Home),
            "game" => Some(Self::Game),
            "account" => Some(Self::Account),
            "profile" => Some(Self::Profile),
            #[cfg(target_os = "windows")]
            "wishes" => Some(Self::Wishes),
            #[cfg(target_os = "windows")]
            "inventory" => Some(Self::Inventory),
            #[cfg(target_os = "windows")]
            "achievements" => Some(Self::Achievements),
            "encyclopedia" => Some(Self::Encyclopedia),
            "plugins" => Some(Self::Plugins),
            "settings" => Some(Self::Settings),
            _ => None,
        }
    }
}

struct DesktopUi {
    plugins: crate::plugins::PluginsSession,
    directory: DirectoryControls,
    install: Rc<InstallSession>,
    #[cfg(target_os = "windows")]
    playtime: crate::playtime::PlaytimeSession,
}

struct WorkbenchSession {
    page: Signal<Page>,
    appearance: PreferencesController,
    local_db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    profile: Signal<crate::profile::Profile>,
    profile_error: Option<String>,
    revisions: RoleDataRevisions,
    community_sign_in: crate::community_sign_in::CommunitySignIn,
    game_sign_in: crate::game_sign_in::GameSignIn,
    account_controls: crate::accounts::AccountControls,
    account_overview: crate::accounts::AccountOverviewSession,
    settings: SettingsRuntime,
    encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    image_cache: Option<crate::image_cache::ImageCache>,
    library: LibraryLinks,
    desktop: Option<DesktopUi>,
    desktop_host: Option<Rc<dyn DesktopHost>>,
    game_proxy: GameProxyAccess,
    #[cfg(target_os = "windows")]
    auto_wear: crate::presets::auto_wear::AutoWearSession,
}

/// Runtime services shared by the encyclopedia page and the Settings library tab.
#[derive(Clone)]
struct LibraryServices {
    encyclopedia: Result<crate::encyclopedia::Encyclopedia, String>,
    image_cache: crate::image_cache::ImageCache,
}

/// Opens the encyclopedia and the image cache once so every page observes the same state.
fn open_library(app_data: &Result<AppDataDir, String>) -> Option<LibraryServices> {
    let directory = app_data.as_ref().ok()?;
    let encyclopedia = crate::encyclopedia::Encyclopedia::open(directory);
    match &encyclopedia {
        Ok(encyclopedia) => {
            let status = encyclopedia.status();
            log::info!(
                "游戏资料包来源：{:?}，版本 {}",
                status.source,
                status.game_version
            );
            if let Some(warning) = status.warning {
                log::warn!("{warning}");
            }
        }
        Err(error) => log::warn!("游戏资料包加载失败：{error}"),
    }
    Some(LibraryServices {
        encyclopedia,
        image_cache: crate::image_cache::ImageCache::open(directory),
    })
}

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each field names one independent legacy page panel kept for the Rust root"
)]
struct BuildOptions {
    /// When set, the legacy Rust encyclopedia panel is omitted and cross-page
    /// library links route to the TSX page through this callback instead.
    external_encyclopedia_open: Option<Rc<dyn Fn(crate::encyclopedia::EntryRef)>>,
    /// Whether the legacy Rust Settings panel stays in the workbench; the TSX
    /// shell renders Settings itself and consumes `settings_bridge` instead.
    include_settings_page: bool,
    /// Whether the legacy Rust Account panel stays in the workbench; the TSX
    /// shell renders Account itself and consumes `account_bridge` instead.
    include_account_page: bool,
    /// Whether the legacy Rust Home and Game Management panels stay in the
    /// workbench; the TSX shell renders them itself and consumes
    /// `home_game_bridge` instead.
    include_home_game_pages: bool,
    /// Whether the legacy Rust wishes panel stays in the workbench; the TSX
    /// shell renders wishes itself and consumes `wishes_bridge` instead.
    include_wishes_page: bool,
    /// Whether the legacy Rust Plugins panel stays in the workbench; the TSX
    /// shell renders Plugins itself and consumes `plugins_bridge` instead.
    include_plugins_page: bool,
    /// Whether the legacy Rust inventory and achievements panels stay in the
    /// workbench; the TSX shell renders both pages and uses their bridges instead.
    embed_data_pages: bool,
    /// Whether the legacy Rust Owned Character panel stays in the workbench;
    /// the TSX shell renders it itself and consumes `profile_bridge` instead.
    include_profile_page: bool,
}

struct LibraryLinks {
    navigation: crate::encyclopedia::ui::Navigation,
    open: Rc<dyn Fn(Page, crate::encyclopedia::EntryRef)>,
    return_to: Rc<dyn Fn()>,
}

/// Creates the shared cross-page encyclopedia jump and return state.
fn library_links(
    page: Signal<Page>,
    external: Option<Rc<dyn Fn(crate::encyclopedia::EntryRef)>>,
) -> LibraryLinks {
    let navigation = crate::encyclopedia::ui::Navigation {
        pending: signal(None),
        origin: signal(None),
    };
    let open: Rc<dyn Fn(Page, crate::encyclopedia::EntryRef)> = match external {
        Some(external) => Rc::new(move |_origin, entry| external(entry)),
        None => Rc::new(move |origin, entry| {
            navigation.origin.set(Some(origin));
            navigation.pending.set(Some(entry));
            page.set(Page::Encyclopedia);
        }),
    };
    let return_to: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(origin) = navigation.origin.get_untracked() {
            page.set(origin);
        }
        navigation.origin.set(None);
    });
    LibraryLinks {
        navigation,
        open,
        return_to,
    }
}

/// Whether this process is a run whose window lifecycle is the app's:
/// `nsh run` (`NSH_APP_DIR`) or the packaged standalone app (`nsh/app.json`
/// beside the executable). Headless test hosts and plain `cargo run` keep
/// their own window lifecycle and must not install close-to-tray behavior.
fn startup_behaviour_supported() -> bool {
    std::env::var_os("NSH_APP_DIR").is_some()
        || std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("nsh/app.json").is_file()))
            .unwrap_or(false)
}

/// Applies the window lifecycle the player chose: close-to-tray, tray menu and
/// second-launch wake-up. The tray only exists while the player chose it, and
/// quitting is explicit so hiding the window never ends the process.
fn install_startup_behaviour(store: SettingsStore, window: WindowRef) {
    let mut attributes = WindowAttributes::default();
    attributes.close_on_press = Some(false);
    window.set(attributes);
    set_quit_mode(QuitMode::Explicit);

    let close_window = window.clone();
    window.on_close_press(move |_reason| match store.settings().startup.on_close {
        OnCloseBehavior::Quit => quit(),
        OnCloseBehavior::Tray => close_window.hide(),
    });

    let reopen_window = window.clone();
    on_reopen(move || {
        reopen_window.show();
        reopen_window.focus();
    });

    effect(move || {
        let window = window.clone();
        if store.settings().startup.on_close != OnCloseBehavior::Tray {
            set_tray(None);
            return;
        }
        set_tray(
            tray()
                .tooltip("Genshin-Go")
                .menu([
                    MenuItem::new("显示主窗口").on_select({
                        let window = window.clone();
                        move || {
                            window.show();
                            window.focus();
                        }
                    }),
                    MenuItem::separator(),
                    MenuItem::new("退出").on_select(quit),
                ])
                .on_click({
                    let window = window.clone();
                    move |_| {
                        window.show();
                        window.focus();
                    }
                }),
        );
    });
}

/// Opens the application-update session and, in the packaged app, schedules the
/// delayed automatic check. The session is shared with the Settings update tab.
#[cfg(target_os = "windows")]
fn start_app_update(
    app_data: &Result<AppDataDir, String>,
    settings: &SettingsRuntime,
) -> Option<crate::app_update::AppUpdateService> {
    #[cfg(not(test))]
    {
        crate::app_update::start_background(app_data, settings.store().app_update())
    }
    #[cfg(test)]
    {
        let _ = settings;
        let directory = app_data.as_ref().ok()?;
        crate::app_update::AppUpdateService::open(directory).ok()
    }
}

/// Renders the workbench shell as the app's main window.
///
/// NSH 0.10.1's window model v2 leaves the app root as an invisible host: a plain
/// root renders there but never shows a window. The app declares its real
/// `main` window with [`app_window`] (TS `<Window id="main">`), which inherits
/// `nsh.json` `"window"` through `Root::main_window` and shows once its first
/// frame is drawn. Off desktops (headless tests) the same element renders its
/// content inline, so callers keep one tree.
#[must_use]
pub fn launcher(runtime: WorkbenchRuntime) -> impl IntoElement {
    let window_size = main_window_content_size(runtime.settings.snapshot().window_size());
    app_window()
        .id("main")
        .kind(WindowKind::Normal)
        .title("Genshin-Go")
        .default_size(window_size)
        .content(move || launcher_content(runtime.clone()))
}

/// Converts the saved window preference into the main window's opening size.
#[expect(
    clippy::cast_precision_loss,
    reason = "窗口尺寸被限制在 16384 点以内，f32 可精确表示"
)]
fn main_window_content_size(window: WindowSettings) -> Size<Points> {
    let window = window.clamped();
    size(px(window.width as f32), px(window.height as f32))
}

/// Session services and page content shared by the Rust root and the TSX shell.
struct BuiltWorkbench {
    page: Signal<Page>,
    appearance: PreferencesController,
    account_sidebar: AccountSidebarState,
    has_desktop: bool,
    download_status: Option<View>,
    content: View,
    settings_bridge: Option<SettingsBridge>,
    account_bridge: Option<crate::accounts::AccountBridge>,
    home_game_bridge: Option<home_game_bridge::HomeGameBridge>,
    #[cfg(target_os = "windows")]
    wishes_bridge: Option<crate::wishes::bridge::WishesBridge>,
    plugins_bridge: Option<crate::plugins::PluginsBridge>,
    #[cfg(target_os = "windows")]
    profile_bridge: Option<crate::profile_bridge::ProfileBridge>,
}

/// Renders the workbench content inside the declared main window.
#[must_use]
fn launcher_content(runtime: WorkbenchRuntime) -> impl IntoElement {
    let _keyboard = genshin_go_ui::keyboard::KeyboardFocus::install();
    let BuiltWorkbench {
        page,
        appearance,
        account_sidebar,
        has_desktop,
        download_status,
        content,
        settings_bridge: _,
        account_bridge: _,
        home_game_bridge: _,
        #[cfg(target_os = "windows")]
            wishes_bridge: _,
        plugins_bridge: _,
        #[cfg(target_os = "windows")]
            profile_bridge: _,
    } = build_workbench(
        runtime,
        BuildOptions {
            include_settings_page: true,
            include_account_page: true,
            include_home_game_pages: true,
            include_wishes_page: true,
            include_plugins_page: true,
            embed_data_pages: true,
            include_profile_page: true,
            ..BuildOptions::default()
        },
    );
    view()
        .flex_1()
        .min_h(px(0.0))
        .bg(PAPER)
        .text_color(INK)
        .child(topbar(appearance))
        .child(hairline())
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(sidebar(
                    page,
                    appearance,
                    has_desktop,
                    download_status,
                    &account_sidebar,
                ))
                .child(vertical_hairline())
                .child(content),
        )
}

/// Builds the shared workbench session, page signal, appearance and content.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "one shell assembles the page signal, runtime adapters, and shared services"
)]
fn build_workbench(runtime: WorkbenchRuntime, options: BuildOptions) -> BuiltWorkbench {
    let WorkbenchRuntime {
        app_data,
        local_db,
        miyoushe,
        desktop,
        game_proxy: proxy_port,
        settings: settings_module,
    } = runtime;
    let library = open_library(&app_data);
    let embed_encyclopedia = options.external_encyclopedia_open.is_none();
    let include_settings_page = options.include_settings_page;
    let include_account_page = options.include_account_page;
    let include_home_game_pages = options.include_home_game_pages;
    let include_wishes_page = options.include_wishes_page;
    let include_plugins_page = options.include_plugins_page;
    let embed_data_pages = options.embed_data_pages;
    let include_profile_page = options.include_profile_page;
    let settings = SettingsRuntime::new(&settings_module, &app_data, library.clone());
    #[cfg(target_os = "windows")]
    let settings = {
        let mut settings = settings;
        let app_update = start_app_update(&app_data, &settings);
        settings.set_app_update(app_update);
        settings
    };
    if startup_behaviour_supported() {
        install_startup_behaviour(settings.store(), current_window());
    }
    #[cfg(all(target_os = "windows", not(test)))]
    settings.auto_refresh_if_needed();
    let (encyclopedia, image_cache) = library.map_or((None, None), |services| {
        (services.encyclopedia.ok(), Some(services.image_cache))
    });
    crate::encyclopedia::bridge::install(encyclopedia.clone(), image_cache.clone());
    // The native window opens after this first render commits, so mark it once
    // the platform reports its state (it is shown by then), not before it has
    // an HWND. `mark_current_main_window` defers the window calls to the UI
    // thread from this engine-thread effect.
    #[cfg(target_os = "windows")]
    {
        let window = current_window();
        let marked = signal(false);
        effect(move || {
            if marked.get() || window.state().is_none() {
                return;
            }
            crate::instance::mark_current_main_window();
            marked.set(true);
        });
    }
    let page = signal(if desktop.is_some() {
        Page::Home
    } else {
        Page::Account
    });
    let appearance = settings.preferences();
    let library = library_links(page, options.external_encyclopedia_open);
    let game_panel = element_ref();
    let open_install = move || {
        page.set(Page::Game);
        game_panel.scroll_to_offset(px(0.0), false);
    };
    let (profile, profile_error) = load_profile(local_db.as_ref());
    let revisions = RoleDataRevisions::new();
    #[cfg(target_os = "windows")]
    {
        crate::inventory::bridge::install(crate::inventory::bridge::BridgeServices {
            db: local_db.clone(),
            revision: revisions.inventory,
            encyclopedia: encyclopedia.clone(),
            image_cache: image_cache.clone(),
            miyoushe: miyoushe.clone(),
        });
        crate::achievements::bridge::install(crate::achievements::bridge::BridgeServices {
            db: local_db.clone(),
            revision: revisions.achievements,
            encyclopedia: encyclopedia.clone(),
        });
    }
    #[cfg(target_os = "windows")]
    let playtime_db = local_db.clone();
    let desktop_host = desktop.clone();
    let settings_bridge = if include_settings_page {
        None
    } else {
        Some(SettingsBridge::new(settings.clone(), desktop_host.clone()))
    };
    #[cfg(target_os = "windows")]
    let wishes_bridge = if include_wishes_page {
        None
    } else {
        Some(crate::wishes::bridge::WishesBridge::new(
            local_db.clone(),
            profile,
            revisions.wishes,
            encyclopedia.clone(),
            image_cache.clone(),
        ))
    };
    settings
        .preferences()
        .mount_startup_launch(desktop_host.clone());
    let state_settings = settings_module.clone();
    let directory_settings = settings_module.clone();
    let install_settings = settings_module;
    let desktop_ui = desktop.map(|host| {
        let state = signal(find_installations(host.as_ref(), &state_settings));
        let plugins = crate::plugins::PluginsSession::new(local_db.as_ref().ok(), host.clone());
        #[cfg(target_os = "windows")]
        let capture =
            crate::capture::sync::Sync::new(local_db.clone(), host.clone(), profile, revisions);
        #[cfg(target_os = "windows")]
        let playtime = crate::playtime::PlaytimeSession::new(playtime_db.clone(), host.clone());
        let launch = GameLauncher::new(
            host.clone(),
            state,
            Rc::new(plugins.clone()),
            #[cfg(target_os = "windows")]
            capture,
        );
        let directory = DirectoryControls::new(host.clone(), directory_settings, state, launch);
        let install = InstallSession::new(host, &install_settings, move |path| {
            set_default(state, path);
        });
        DesktopUi {
            plugins,
            directory,
            install,
            #[cfg(target_os = "windows")]
            playtime,
        }
    });
    let has_desktop = desktop_ui.is_some();
    let download_status = desktop_ui
        .as_ref()
        .map(|ui| ui.install.sidebar_status(open_install));
    let injection_plugins = desktop_ui.as_ref().map(|ui| ui.plugins.clone());
    let agent_plugins = injection_plugins.clone();
    let game_proxy = GameProxyAccess::new(
        proxy_port,
        Rc::new(move || {
            injection_plugins
                .as_ref()
                .is_some_and(crate::plugins::PluginsSession::is_injection_enabled)
        }),
        Rc::new(move || {
            agent_plugins
                .as_ref()
                .is_none_or(crate::plugins::PluginsSession::is_builtin_agent_enabled)
        }),
    );
    let plugins_bridge = if include_plugins_page {
        None
    } else {
        desktop_ui
            .as_ref()
            .map(|ui| crate::plugins::PluginsBridge::new(ui.plugins.clone(), game_proxy.clone()))
    };
    #[cfg(target_os = "windows")]
    let auto_wear = crate::presets::auto_wear::AutoWearSession::new(
        local_db.as_ref().ok().cloned(),
        game_proxy.clone(),
        encyclopedia.clone(),
    );
    let (community_sign_in, game_sign_in) = sign_in_sessions(&local_db, &miyoushe, profile);
    let account_controls = crate::accounts::AccountControls::new(profile);
    let account_overview = crate::accounts::AccountOverviewSession::new(
        local_db.clone(),
        miyoushe.clone(),
        profile,
        revisions,
        #[cfg(target_os = "windows")]
        image_cache.clone(),
    );
    let account_sidebar = account_overview.sidebar_state(&community_sign_in, &game_sign_in);
    let account_bridge = if include_account_page {
        None
    } else {
        Some(crate::accounts::AccountBridge::new(
            account_controls,
            local_db.clone(),
            Rc::clone(&miyoushe),
            profile,
            revisions,
            account_overview.clone(),
            community_sign_in.clone(),
            game_sign_in.clone(),
        ))
    };
    let home_game_bridge = if include_home_game_pages {
        None
    } else {
        #[cfg(target_os = "windows")]
        let bridge = home_game_bridge::HomeGameBridge::new(
            desktop_ui.as_ref().map(|ui| ui.directory.clone()),
            desktop_ui.as_ref().map(|ui| Rc::clone(&ui.install)),
            profile,
            community_sign_in.clone(),
            game_sign_in.clone(),
            game_proxy.clone(),
            desktop_ui.as_ref().map(|ui| ui.playtime.clone()),
            Some(auto_wear.clone()),
        );
        #[cfg(not(target_os = "windows"))]
        let bridge = home_game_bridge::HomeGameBridge::new(
            desktop_ui.as_ref().map(|ui| ui.directory.clone()),
            desktop_ui.as_ref().map(|ui| Rc::clone(&ui.install)),
            profile,
            game_proxy.clone(),
        );
        Some(bridge)
    };
    #[cfg(target_os = "windows")]
    let profile_bridge = if include_profile_page {
        None
    } else {
        Some(crate::profile_bridge::ProfileBridge::new(
            local_db.clone(),
            profile,
            profile_error.clone(),
            revisions,
            encyclopedia.clone(),
            image_cache.clone(),
            game_proxy.clone(),
            auto_wear.clone(),
        ))
    };
    let session = WorkbenchSession {
        page,
        appearance,
        local_db,
        miyoushe,
        profile,
        profile_error,
        revisions,
        community_sign_in,
        game_sign_in,
        account_controls,
        account_overview,
        settings,
        encyclopedia,
        image_cache,
        library,
        desktop: desktop_ui,
        desktop_host,
        game_proxy,
        #[cfg(target_os = "windows")]
        auto_wear,
    };
    let content = workbench_content(
        session,
        game_panel,
        open_install,
        WorkbenchContentOptions {
            embed_encyclopedia,
            include_settings_page,
            include_account_page,
            include_home_game_pages,
            include_wishes_page,
            include_plugins_page,
            embed_data_pages,
            include_profile_page,
        },
    );
    BuiltWorkbench {
        page,
        appearance,
        account_sidebar,
        has_desktop,
        download_status,
        content,
        settings_bridge,
        account_bridge,
        home_game_bridge,
        #[cfg(target_os = "windows")]
        wishes_bridge,
        plugins_bridge,
        #[cfg(target_os = "windows")]
        profile_bridge,
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "the desktop pages render from the shared workbench services in one place"
)]
fn desktop_pages(
    ui: &DesktopUi,
    page: Signal<Page>,
    appearance: PreferencesController,
    game_panel: ElementRef,
    open_install: impl Fn() + Copy + 'static,
    profile: Signal<crate::profile::Profile>,
    community_sign_in: &crate::community_sign_in::CommunitySignIn,
    game_sign_in: &crate::game_sign_in::GameSignIn,
    game_proxy: &GameProxyAccess,
    #[cfg(target_os = "windows")] auto_wear: &crate::presets::auto_wear::AutoWearSession,
) -> Vec<Scroll> {
    #[cfg(target_os = "windows")]
    let playtime_summary = Some(ui.playtime.summary(move || page.set(Page::Game)));
    #[cfg(not(target_os = "windows"))]
    let playtime_summary = None::<View>;
    vec![
        panel_with_actions(
            page,
            Page::Home,
            appearance,
            || Some(action_button("管理游戏", move || page.set(Page::Game))),
            || {
                home(
                    page,
                    appearance,
                    &ui.directory,
                    &ui.install,
                    profile,
                    community_sign_in,
                    game_sign_in,
                    playtime_summary,
                    open_install,
                    game_proxy,
                    #[cfg(target_os = "windows")]
                    auto_wear,
                )
            },
        ),
        panel(page, Page::Game, appearance, || {
            #[cfg(target_os = "windows")]
            let playtime = Some(ui.playtime.section());
            #[cfg(not(target_os = "windows"))]
            let playtime = None::<View>;
            game_management(&ui.directory, &ui.install, playtime)
        })
        .element_ref(&game_panel),
    ]
}

fn sign_in_sessions(
    db: &Result<LocalDb, String>,
    miyoushe: &Rc<dyn MiyoushePort>,
    profile: Signal<crate::profile::Profile>,
) -> (
    crate::community_sign_in::CommunitySignIn,
    crate::game_sign_in::GameSignIn,
) {
    (
        crate::community_sign_in::CommunitySignIn::new(db.clone(), miyoushe, profile),
        crate::game_sign_in::GameSignIn::new(db.clone(), miyoushe, profile),
    )
}

#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the content root toggles independent legacy page panels from one option set"
)]
struct WorkbenchContentOptions {
    embed_encyclopedia: bool,
    include_settings_page: bool,
    include_account_page: bool,
    include_home_game_pages: bool,
    include_wishes_page: bool,
    include_plugins_page: bool,
    embed_data_pages: bool,
    include_profile_page: bool,
}

#[expect(
    clippy::too_many_lines,
    reason = "the content root mounts every page panel from one shared workbench session"
)]
fn workbench_content(
    session: WorkbenchSession,
    game_panel: ElementRef,
    open_install: impl Fn() + Copy + 'static,
    options: WorkbenchContentOptions,
) -> View {
    let WorkbenchContentOptions {
        embed_encyclopedia,
        include_settings_page,
        include_account_page,
        include_home_game_pages,
        include_wishes_page,
        include_plugins_page,
        embed_data_pages,
        include_profile_page,
    } = options;
    let WorkbenchSession {
        page,
        appearance,
        local_db,
        miyoushe,
        profile,
        profile_error,
        revisions,
        community_sign_in,
        game_sign_in,
        account_controls,
        account_overview,
        settings: settings_runtime,
        encyclopedia,
        image_cache,
        library,
        desktop,
        desktop_host,
        game_proxy,
        #[cfg(target_os = "windows")]
        auto_wear,
    } = session;
    let account_db = local_db.clone();
    let account_miyoushe = miyoushe.clone();
    let account_error = profile_error.clone();
    let header_db = local_db.clone();
    let header_miyoushe = miyoushe.clone();
    let header_overview = account_overview.clone();
    let header_community = community_sign_in.clone();
    let header_game = game_sign_in.clone();
    let profile_db = local_db.clone();
    #[cfg(target_os = "windows")]
    let records = record_pages(
        page,
        appearance,
        &local_db,
        profile,
        revisions,
        encyclopedia.clone(),
        image_cache.clone(),
        miyoushe.clone(),
        &library.open,
        include_wishes_page,
        embed_data_pages,
    );
    #[cfg(not(target_os = "windows"))]
    let records: [Scroll; 0] = {
        let _ = (local_db, miyoushe, include_wishes_page, embed_data_pages);
        []
    };
    let settings = include_settings_page.then(|| {
        panel(page, Page::Settings, appearance, move || {
            settings_page(appearance, settings_runtime, desktop_host)
        })
    });
    let mut root = view().test_id("launcher-content").flex_1().min_w(px(0.0));
    if let Some(ui) = &desktop {
        if include_home_game_pages {
            root = root.children(desktop_pages(
                ui,
                page,
                appearance,
                game_panel,
                open_install,
                profile,
                &community_sign_in,
                &game_sign_in,
                &game_proxy,
                #[cfg(target_os = "windows")]
                &auto_wear,
            ));
        }
    } else {
        let _ = (game_panel, open_install);
    }
    #[cfg(target_os = "windows")]
    let has_desktop = desktop.is_some();
    if include_account_page {
        root = root.child(panel_with_actions(
            page,
            Page::Account,
            appearance,
            move || {
                Some(crate::accounts::account_header_actions(
                    account_controls,
                    header_db,
                    header_miyoushe,
                    header_overview,
                    &header_community,
                    &header_game,
                ))
            },
            || {
                view().gap_4().child(account_error.map(control_text)).child(
                    crate::accounts::account_page(
                        account_controls,
                        account_db,
                        account_miyoushe,
                        page,
                        revisions,
                        account_overview,
                        &community_sign_in,
                        &game_sign_in,
                    ),
                )
            },
        ));
    } else {
        let _ = (
            account_controls,
            header_db,
            header_miyoushe,
            header_overview,
            header_community,
            header_game,
            account_db,
            account_miyoushe,
            account_error,
            account_overview,
        );
    }
    if include_profile_page {
        root = root.child(profile_panel(
            page,
            appearance,
            ProfilePageContext {
                db: profile_db,
                profile,
                revisions,
                error: profile_error,
                encyclopedia: encyclopedia.clone(),
                image_cache: image_cache.clone(),
                library_open: library.open.clone(),
                game_proxy: game_proxy.clone(),
                #[cfg(target_os = "windows")]
                auto_wear,
                #[cfg(target_os = "windows")]
                has_desktop,
            },
        ));
    } else {
        #[cfg(target_os = "windows")]
        let _ = auto_wear;
        let _ = (
            profile_db,
            profile,
            revisions,
            profile_error,
            encyclopedia.clone(),
            image_cache.clone(),
            game_proxy.clone(),
            #[cfg(target_os = "windows")]
            has_desktop,
        );
    }
    if include_plugins_page && let Some(ui) = desktop {
        let plugin_proxy = game_proxy;
        root = root.child(panel(page, Page::Plugins, appearance, move || {
            crate::plugins::section(&ui.plugins, &plugin_proxy, move || {
                matches!(page.get(), Page::Plugins | Page::Home)
            })
        }));
    }
    root = root.children(records.into_iter().map(IntoElement::into_element));
    if embed_encyclopedia {
        root = root.child(panel(page, Page::Encyclopedia, appearance, move || {
            crate::encyclopedia::ui::section(
                encyclopedia,
                image_cache,
                Rc::new(move || appearance.overview_columns()),
                library.navigation,
                library.return_to,
            )
        }));
    }
    match settings {
        Some(settings) => root.child(settings),
        None => root,
    }
}

struct ProfilePageContext {
    db: Result<LocalDb, String>,
    profile: Signal<crate::profile::Profile>,
    revisions: RoleDataRevisions,
    error: Option<String>,
    encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    image_cache: Option<crate::image_cache::ImageCache>,
    library_open: Rc<dyn Fn(Page, crate::encyclopedia::EntryRef)>,
    game_proxy: GameProxyAccess,
    #[cfg(target_os = "windows")]
    auto_wear: crate::presets::auto_wear::AutoWearSession,
    #[cfg(target_os = "windows")]
    has_desktop: bool,
}

fn profile_panel(
    page: Signal<Page>,
    appearance: PreferencesController,
    context: ProfilePageContext,
) -> impl IntoElement {
    let ProfilePageContext {
        db: profile_db,
        profile,
        revisions,
        error: profile_error,
        encyclopedia,
        image_cache,
        library_open,
        game_proxy,
        #[cfg(target_os = "windows")]
        auto_wear,
        #[cfg(target_os = "windows")]
        has_desktop,
    } = context;
    #[cfg(target_os = "windows")]
    let roster_db = profile_db.clone();
    #[cfg(target_os = "windows")]
    let growth_db = profile_db.clone();
    #[cfg(not(target_os = "windows"))]
    let _ = (&profile_db, &revisions, &game_proxy);
    #[cfg(target_os = "windows")]
    let roster_encyclopedia = encyclopedia.clone();
    #[cfg(target_os = "windows")]
    let roster_image_cache = image_cache;
    let open_library: Rc<dyn Fn(crate::encyclopedia::EntryRef)> =
        Rc::new(move |entry| library_open(Page::Profile, entry));
    let open_account: Rc<dyn Fn()> = Rc::new(move || page.set(Page::Account));
    panel(page, Page::Profile, appearance, || {
        #[cfg(target_os = "windows")]
        let panels = Some(crate::profile::ProfilePanels {
            roster: {
                let open_home =
                    has_desktop.then(|| Rc::new(move || page.set(Page::Home)) as Rc<dyn Fn()>);
                let open_library = open_library.clone();
                Box::new(move || {
                    crate::roster::section(crate::roster::RosterContext {
                        db: roster_db,
                        profile,
                        revision: revisions.roster,
                        encyclopedia: roster_encyclopedia,
                        image_cache: roster_image_cache,
                        open_home,
                        open_library,
                        game_proxy,
                        auto_wear,
                    })
                })
            },
            growth: Box::new(move || {
                crate::growth::section(crate::growth::GrowthContext {
                    db: growth_db,
                    profile,
                    plan_revision: revisions.growth,
                    inventory_revision: revisions.inventory,
                    encyclopedia,
                    open_inventory: Rc::new(move || page.set(Page::Inventory)),
                    open_library,
                })
            }),
        });
        #[cfg(not(target_os = "windows"))]
        let panels = None::<crate::profile::ProfilePanels>;
        crate::profile::spaces(profile, profile_error, panels, &open_account)
    })
}

fn load_profile(
    local_db: Result<&LocalDb, &String>,
) -> (Signal<crate::profile::Profile>, Option<String>) {
    match local_db
        .map_err(Clone::clone)
        .and_then(LocalDb::load_profile)
    {
        Ok(profile) => (signal(profile), None),
        Err(error) => (
            signal(crate::profile::Profile::default()),
            Some(format!(
                "读取本机数据失败：{}",
                crate::error_text::local_db(&error)
            )),
        ),
    }
}

#[cfg(target_os = "windows")]
#[expect(
    clippy::too_many_arguments,
    reason = "one table lists the record pages sharing the workbench session"
)]
fn record_pages(
    page: Signal<Page>,
    appearance: PreferencesController,
    local_db: &Result<LocalDb, String>,
    profile: Signal<crate::profile::Profile>,
    revisions: RoleDataRevisions,
    encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    image_cache: Option<crate::image_cache::ImageCache>,
    miyoushe: Rc<dyn MiyoushePort>,
    library_open: &Rc<dyn Fn(Page, crate::encyclopedia::EntryRef)>,
    include_wishes_page: bool,
    embed_data_pages: bool,
) -> Vec<Scroll> {
    let wishes_db = (*local_db).clone();
    let wishes_encyclopedia = encyclopedia.clone();
    let wishes_image_cache = image_cache.clone();
    let wishes_library_open = {
        let library_open = library_open.clone();
        Rc::new(move |entry| library_open(Page::Wishes, entry))
            as Rc<dyn Fn(crate::encyclopedia::EntryRef)>
    };
    let mut pages = Vec::with_capacity(3);
    if include_wishes_page {
        pages.push(panel(page, Page::Wishes, appearance, move || {
            crate::wishes::section(crate::wishes::WishesContext {
                db: wishes_db,
                profile,
                revision: revisions.wishes,
                open_profile: Rc::new(move || page.set(Page::Account)),
                overview_columns: Rc::new(move || appearance.wish_overview_columns()),
                encyclopedia: wishes_encyclopedia,
                image_cache: wishes_image_cache,
                open_library: wishes_library_open,
            })
        }));
    }
    if embed_data_pages {
        let inventory_db = (*local_db).clone();
        let inventory_opened = signal(false);
        effect(move || {
            if page.get() == Page::Inventory {
                inventory_opened.set(true);
            }
        });
        let achievements_db = (*local_db).clone();
        let inventory_image_cache = image_cache;
        let inventory_encyclopedia = encyclopedia.clone();
        let inventory_library_open = {
            let library_open = library_open.clone();
            Rc::new(move |entry| library_open(Page::Inventory, entry))
                as Rc<dyn Fn(crate::encyclopedia::EntryRef)>
        };
        pages.push(panel(page, Page::Inventory, appearance, move || {
            when(
                move || inventory_opened.get(),
                move || {
                    crate::inventory::section(crate::inventory::InventoryContext {
                        db: inventory_db.clone(),
                        profile,
                        revision: revisions.inventory,
                        encyclopedia: inventory_encyclopedia.clone(),
                        image_cache: inventory_image_cache.clone(),
                        miyoushe: miyoushe.clone(),
                        open_profile: Rc::new(move || page.set(Page::Account)),
                        open_library: inventory_library_open.clone(),
                    })
                },
            )
        }));
        pages.push(panel(page, Page::Achievements, appearance, move || {
            crate::achievements::section(crate::achievements::AchievementsContext {
                db: achievements_db,
                profile,
                revision: revisions.achievements,
                is_narrow: Rc::new(move || appearance.narrow_content()),
                open_profile: Rc::new(move || page.set(Page::Account)),
                encyclopedia,
            })
        }));
    }
    pages
}
