//! Application boundary shared by the native root and the isolated test host.

#[cfg(test)]
#[path = "launcher/tests/fixtures.rs"]
pub(crate) mod fixtures;
mod home;
mod launch;
#[cfg(test)]
#[path = "launcher/tests/page_harness.rs"]
pub(crate) mod page_harness;
#[cfg(test)]
#[path = "launcher/presets/tests.rs"]
mod presets;
mod settings;
mod sidebar;
#[cfg(test)]
mod tests;
mod topbar;
mod window_visibility;

use crate::error_text::{Notice, danger};
use crate::game_install::{InstallControl, InstallOperation, InstallSession};
use crate::game_proxy::{GameProxyAccess, GameProxyPort};
use crate::local_db::{AppDataDir, LocalDb};
use crate::role_data::RoleDataRevisions;
use crate::settings::Settings;
use genshin_go_core::settings::OnCloseBehavior;
use genshin_go_ui::components::{
    action_button, hairline, secondary_button_style, vertical_hairline,
};
use genshin_go_ui::icons;
use genshin_go_ui::tokens::{INK, PAPER};
use genshin_go_ui::typography::control_text;
use home::{DirectoryControls, game_management, home};
use launch::GameLauncher;
use nsh_core::desktop::{QuitMode, WindowAttributes};
use nsh_core::element::desktop::{
    MenuItem, current_window, on_reopen, quit, set_quit_mode, set_tray, tray,
};
use nsh_core::prelude::*;
use settings::{PreferencesController, SettingsRuntime, SettingsStore, settings_page};
use sidebar::{panel, panel_with_actions, sidebar};
use std::{
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    rc::Rc,
    time::{Duration, SystemTime},
};
use topbar::topbar;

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

    /// Checks a saved account authorization with the remote `MiYouShe` service.
    fn check_authorization(
        &self,
        _authorization: crate::accounts::Authorization,
        _device_id: String,
    ) -> crate::accounts::AccountOperation<bool> {
        Box::pin(async { Err("当前仅支持 Windows 授权验证".into()) })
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

/// Optional official game installation capability exposed by Windows [`DesktopHost`] adapters.
pub trait GameInstaller {
    /// Reads the destination of an unfinished installation, if present.
    fn pending_install(&self) -> Result<Option<PathBuf>, String>;

    /// Starts an installation under the given parent or resumes the saved task.
    fn install_game(&self, parent: Option<PathBuf>, control: InstallControl) -> InstallOperation;

    /// Reads the directory of an unfinished incremental update, if present.
    fn pending_update(&self) -> Result<Option<PathBuf>, String> {
        Err("当前环境不支持增量更新检查".into())
    }

    /// Checks, downloads, and applies an incremental update for `directory`.
    ///
    /// Downloading may run while the game is open; files are only rewritten
    /// after the game exits.
    fn update_game(
        &self,
        _directory: PathBuf,
        _control: crate::game_install::update::UpdateControl,
    ) -> crate::game_install::update::UpdateOperation {
        Box::pin(async { Err("当前环境不支持增量更新".into()) })
    }

    /// Reads the directory of an unfinished file repair, if present.
    fn pending_repair(&self) -> Result<Option<PathBuf>, String> {
        Err("当前环境不支持校验修复".into())
    }

    /// Scans `directory` read-only against the verified official manifest.
    ///
    /// Scanning may run while the game is open; it never writes game files.
    fn verify_game(
        &self,
        _directory: PathBuf,
        _control: crate::game_install::verify::VerifyControl,
    ) -> crate::game_install::verify::VerifyOperation {
        Box::pin(async { Err("当前环境不支持校验游戏文件".into()) })
    }

    /// Repairs exactly `files` in `directory` after the game exits.
    ///
    /// Only the selected problem files are rewritten, under the directory
    /// lock, and the installation is fully rechecked afterwards.
    fn repair_game(
        &self,
        _directory: PathBuf,
        _files: Vec<crate::game_install::verify::ExpectedFile>,
        _control: crate::game_install::verify::VerifyControl,
    ) -> crate::game_install::verify::RepairOperation {
        Box::pin(async { Err("当前环境不支持修复游戏文件".into()) })
    }

    /// Drops a repair task that waits only for administrator rights.
    ///
    /// Only a task that never touched the game files may be dropped; an
    /// already running repair is refused.
    fn discard_pending_repair(&self) -> Result<(), String> {
        Err("当前环境不支持取消修复任务".into())
    }

    /// Starts this launcher again with administrator rights and closes this
    /// instance once the restart helper owns the hand-off.
    fn restart_elevated(&self) -> Result<(), String> {
        Err("当前运行方式不支持以管理员身份重启启动器".into())
    }

    /// Reads a saved preload task for `pending_preload` callers, if present.
    fn pending_preload(
        &self,
    ) -> Result<Option<crate::game_install::preload::PendingPreload>, String> {
        Err("当前环境不支持预下载".into())
    }

    /// Discovers whether an ahead-of-release preload target exists.
    ///
    /// Discovery only reads official manifests; it downloads and installs
    /// nothing.
    fn check_preload(
        &self,
        _directory: PathBuf,
        _control: crate::game_install::update::UpdateControl,
    ) -> crate::game_install::preload::PreloadOperation {
        Box::pin(async { Err("当前环境不支持预下载检查".into()) })
    }

    /// Downloads preload bundles into independent staging without applying.
    ///
    /// Downloading may run while the game is open; a finished download is
    /// staged only and never installs itself.
    fn download_preload(
        &self,
        _directory: PathBuf,
        _control: crate::game_install::update::UpdateControl,
    ) -> crate::game_install::preload::PreloadOperation {
        Box::pin(async { Err("当前环境不支持预下载".into()) })
    }

    /// Installs staged preload bundles once the target is released.
    ///
    /// Installing reuses the verified staged bundles and rewrites files only
    /// after the game exits, under the same directory lock as an update.
    fn install_preload(
        &self,
        _directory: PathBuf,
        _control: crate::game_install::update::UpdateControl,
    ) -> crate::game_install::preload::PreloadOperation {
        Box::pin(async { Err("当前环境不支持安装预下载".into()) })
    }

    /// Clears staged preload bundles and their saved task.
    fn clear_preload(
        &self,
        _directory: PathBuf,
    ) -> crate::game_install::preload::ClearPreloadOperation {
        Box::pin(async { Err("当前环境不支持清理预下载".into()) })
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
    if state.message.is_none() {
        state.message = Some(if state.launch_directory().is_some() {
            Notice::success("默认目录已载入")
        } else if state.directories.is_empty() {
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
    Community,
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
        Self::Community,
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
            Self::Community => PageMeta {
                test_id: "nav-community",
                icon: icons::CALENDAR,
                label: "米游社",
            },
            Self::Profile => PageMeta {
                test_id: "nav-profile",
                icon: icons::USERS,
                label: "角色资料",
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

    /// 页面级说明，作为页头副标题（DESIGN.md `caption` 13px）。
    pub(crate) fn subtitle(self) -> &'static str {
        match self {
            Self::Home => "国服官服工作台入口，集中启动、签到与本地数据。",
            Self::Game => "游戏目录、下载安装与运行状态。",
            Self::Community => "米哈游账号、社区签到与游戏福利。",
            Self::Profile => "本机 UID 数据空间、已拥有角色与养成计划。",
            #[cfg(target_os = "windows")]
            Self::Wishes => "四池总览、保底水位与抽卡明细。",
            #[cfg(target_os = "windows")]
            Self::Inventory => "武器、圣遗物与材料快照。",
            #[cfg(target_os = "windows")]
            Self::Achievements => "成就进度、合辑筛选与 UIAF 导入导出。",
            Self::Encyclopedia => "原神简体中文资料，离线也能随时查阅。",
            Self::Plugins => "插件注入、游戏内代理与风险确认。",
            Self::Settings => "常规、更新、资料库与关于。",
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

struct LibraryLinks {
    navigation: crate::encyclopedia::ui::Navigation,
    open: Rc<dyn Fn(Page, crate::encyclopedia::EntryRef)>,
    return_to: Rc<dyn Fn()>,
}

/// Creates the shared cross-page encyclopedia jump and return state.
fn library_links(page: Signal<Page>) -> LibraryLinks {
    let navigation = crate::encyclopedia::ui::Navigation {
        pending: signal(None),
        origin: signal(None),
    };
    let open: Rc<dyn Fn(Page, crate::encyclopedia::EntryRef)> = Rc::new(move |origin, entry| {
        navigation.origin.set(Some(origin));
        navigation.pending.set(Some(entry));
        page.set(Page::Encyclopedia);
    });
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
fn install_startup_behaviour(store: SettingsStore) {
    let window = current_window();
    let mut attributes = WindowAttributes::default();
    attributes.close_on_press = Some(false);
    window.set(attributes);
    set_quit_mode(QuitMode::Explicit);

    window.on_close_press(move |_reason| match store.settings().startup.on_close {
        OnCloseBehavior::Quit => quit(),
        OnCloseBehavior::Tray => {
            if let Err(error) = window_visibility::hide_main_window() {
                log::warn!("隐藏主窗口失败：{error}");
            }
        }
    });

    on_reopen(|| {
        if let Err(error) = window_visibility::show_main_window() {
            log::warn!("唤回主窗口失败：{error}");
        }
    });

    effect(move || {
        if store.settings().startup.on_close != OnCloseBehavior::Tray {
            set_tray(None);
            return;
        }
        set_tray(
            tray()
                .tooltip("Genshin-Go")
                .menu([
                    MenuItem::new("显示主窗口").on_select(|| {
                        if let Err(error) = window_visibility::show_main_window() {
                            log::warn!("显示主窗口失败：{error}");
                        }
                    }),
                    MenuItem::separator(),
                    MenuItem::new("退出").on_select(quit),
                ])
                .on_click(|_| {
                    if let Err(error) = window_visibility::show_main_window() {
                        log::warn!("显示主窗口失败：{error}");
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

/// Renders the workbench shell with explicit [`WorkbenchRuntime`] adapters.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "one shell assembles the page signal, runtime adapters, and shared services"
)]
pub fn launcher(runtime: WorkbenchRuntime) -> impl IntoElement {
    let _keyboard = genshin_go_ui::keyboard::KeyboardFocus::install();
    let WorkbenchRuntime {
        app_data,
        local_db,
        miyoushe,
        desktop,
        game_proxy: proxy_port,
        settings: settings_module,
    } = runtime;
    let library = open_library(&app_data);
    let settings = SettingsRuntime::new(&settings_module, &app_data, library.clone());
    #[cfg(target_os = "windows")]
    let settings = {
        let mut settings = settings;
        let app_update = start_app_update(&app_data, &settings);
        settings.set_app_update(app_update);
        settings
    };
    if startup_behaviour_supported() {
        install_startup_behaviour(settings.store());
    }
    #[cfg(all(target_os = "windows", not(test)))]
    settings.auto_refresh_if_needed();
    let (encyclopedia, image_cache) = library.map_or((None, None), |services| {
        (services.encyclopedia.ok(), Some(services.image_cache))
    });
    #[cfg(target_os = "windows")]
    crate::instance::mark_current_main_window();
    let page = signal(if desktop.is_some() {
        Page::Home
    } else {
        Page::Community
    });
    let appearance = settings.preferences();
    let library = library_links(page);
    let game_panel = element_ref();
    let open_install = move || {
        page.set(Page::Game);
        game_panel.scroll_to_offset(px(0.0), false);
    };
    let (profile, profile_error) = load_profile(local_db.as_ref());
    let revisions = RoleDataRevisions::new();
    #[cfg(target_os = "windows")]
    let playtime_db = local_db.clone();
    let desktop_host = desktop.clone();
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
    #[cfg(target_os = "windows")]
    let auto_wear = crate::presets::auto_wear::AutoWearSession::new(
        local_db.as_ref().ok().cloned(),
        game_proxy.clone(),
        encyclopedia.clone(),
    );
    let session = WorkbenchSession {
        page,
        appearance,
        local_db,
        miyoushe,
        profile,
        profile_error,
        revisions,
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
    let content = workbench_content(session, game_panel, open_install);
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
                .child(sidebar(page, appearance, has_desktop, download_status))
                .child(vertical_hairline())
                .child(content),
        )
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
            || {
                Some(secondary_button_style(action_button(
                    "管理游戏",
                    move || page.set(Page::Game),
                )))
            },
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

#[expect(
    clippy::too_many_lines,
    reason = "the content root mounts every page panel from one shared workbench session"
)]
fn workbench_content(
    session: WorkbenchSession,
    game_panel: ElementRef,
    open_install: impl Fn() + Copy + 'static,
) -> View {
    let WorkbenchSession {
        page,
        appearance,
        local_db,
        miyoushe,
        profile,
        profile_error,
        revisions,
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
    let community_db = local_db.clone();
    let community_miyoushe = miyoushe.clone();
    let community_error = profile_error.clone();
    let profile_db = local_db.clone();
    let (community_sign_in, game_sign_in) =
        sign_in_sessions(&community_db, &community_miyoushe, profile);
    #[cfg(target_os = "windows")]
    let records = record_pages(
        page,
        appearance,
        &local_db,
        profile,
        revisions,
        encyclopedia.clone(),
        community_miyoushe.clone(),
        &library.open,
    );
    #[cfg(not(target_os = "windows"))]
    let records: [Scroll; 0] = {
        let _ = (local_db, miyoushe);
        []
    };
    let settings = panel(page, Page::Settings, appearance, move || {
        settings_page(appearance, settings_runtime, desktop_host)
    });
    let mut root = view().test_id("launcher-content").flex_1().min_w(px(0.0));
    if let Some(ui) = &desktop {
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
    } else {
        let _ = (game_panel, open_install);
    }
    #[cfg(target_os = "windows")]
    let has_desktop = desktop.is_some();
    root = root
        .child(panel(page, Page::Community, appearance, || {
            view()
                .gap_4()
                .child(community_error.map(control_text))
                .child(crate::accounts::community_page(
                    community_db,
                    community_miyoushe,
                    profile,
                    &community_sign_in,
                    &game_sign_in,
                ))
        }))
        .child(profile_panel(
            page,
            appearance,
            ProfilePageContext {
                db: profile_db,
                profile,
                revisions,
                error: profile_error,
                encyclopedia: encyclopedia.clone(),
                library_open: library.open.clone(),
                game_proxy: game_proxy.clone(),
                #[cfg(target_os = "windows")]
                auto_wear,
                #[cfg(target_os = "windows")]
                has_desktop,
            },
        ));
    if let Some(ui) = desktop {
        let plugin_proxy = game_proxy;
        root = root.child(panel(page, Page::Plugins, appearance, move || {
            crate::plugins::section(&ui.plugins, &plugin_proxy, move || {
                matches!(page.get(), Page::Plugins | Page::Home)
            })
        }));
    }
    root.children(records.into_iter().map(IntoElement::into_element))
        .child(panel(page, Page::Encyclopedia, appearance, move || {
            crate::encyclopedia::ui::section(
                encyclopedia,
                image_cache,
                Rc::new(move || appearance.overview_columns()),
                library.navigation,
                library.return_to,
            )
        }))
        .child(settings)
}

struct ProfilePageContext {
    db: Result<LocalDb, String>,
    profile: Signal<crate::profile::Profile>,
    revisions: RoleDataRevisions,
    error: Option<String>,
    encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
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
    let _ = (&page, &game_proxy);
    #[cfg(target_os = "windows")]
    let roster_encyclopedia = encyclopedia.clone();
    let open_library: Rc<dyn Fn(crate::encyclopedia::EntryRef)> =
        Rc::new(move |entry| library_open(Page::Profile, entry));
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
        crate::profile::spaces(profile_db, profile, revisions, profile_error, panels)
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
    miyoushe: Rc<dyn MiyoushePort>,
    library_open: &Rc<dyn Fn(Page, crate::encyclopedia::EntryRef)>,
) -> [Scroll; 3] {
    let inventory_db = (*local_db).clone();
    let inventory_opened = signal(false);
    effect(move || {
        if page.get() == Page::Inventory {
            inventory_opened.set(true);
        }
    });
    let wishes_db = (*local_db).clone();
    let achievements_db = (*local_db).clone();
    let wishes_encyclopedia = encyclopedia.clone();
    let wishes_library_open = {
        let library_open = library_open.clone();
        Rc::new(move |entry| library_open(Page::Wishes, entry))
            as Rc<dyn Fn(crate::encyclopedia::EntryRef)>
    };
    let inventory_encyclopedia = encyclopedia.clone();
    let inventory_library_open = {
        let library_open = library_open.clone();
        Rc::new(move |entry| library_open(Page::Inventory, entry))
            as Rc<dyn Fn(crate::encyclopedia::EntryRef)>
    };
    [
        panel(page, Page::Wishes, appearance, move || {
            crate::wishes::section(crate::wishes::WishesContext {
                db: wishes_db,
                profile,
                revision: revisions.wishes,
                open_profile: Rc::new(move || page.set(Page::Profile)),
                overview_columns: Rc::new(move || appearance.overview_columns()),
                encyclopedia: wishes_encyclopedia,
                open_library: wishes_library_open,
            })
        }),
        panel(page, Page::Inventory, appearance, move || {
            when(
                move || inventory_opened.get(),
                move || {
                    crate::inventory::section(crate::inventory::InventoryContext {
                        db: inventory_db.clone(),
                        profile,
                        revision: revisions.inventory,
                        encyclopedia: inventory_encyclopedia.clone(),
                        miyoushe: miyoushe.clone(),
                        open_profile: Rc::new(move || page.set(Page::Profile)),
                        open_library: inventory_library_open.clone(),
                    })
                },
            )
        }),
        panel(page, Page::Achievements, appearance, move || {
            crate::achievements::section(crate::achievements::AchievementsContext {
                db: achievements_db,
                profile,
                revision: revisions.achievements,
                is_narrow: Rc::new(move || appearance.narrow_content()),
                open_profile: Rc::new(move || page.set(Page::Profile)),
                encyclopedia,
            })
        }),
    ]
}
