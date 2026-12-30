//! Shared desktop extensions, native service host, and application boundary.

pub(crate) mod home_game_bridge;
mod launch;
mod settings;

pub use home_game_bridge::NativeHomeGame;
pub use settings::NativeSettings;

use crate::error_text::{Notice, danger};
use crate::game_install::{
    DirectoryTaskControl, DirectoryTaskKind, DirectoryTaskOperation, DirectoryTaskRequest,
    InstallSession, PendingDirectoryTask,
};
use crate::role_data::RoleDataRevisions;
use crate::settings::Settings;
use genshin_go_core::game_proxy::{GameProxyAccess, GameProxyPort};
use genshin_go_core::local_db::{AppDataDir, LocalDb};
use genshin_go_core::settings::OnCloseBehavior;
use launch::GameLauncher;
use nsh_core::desktop::QuitMode;
use nsh_core::element::desktop::{
    MenuItem, WindowRef, current_window, on_reopen, quit, set_quit_mode, set_tray, tray,
};
use nsh_core::prelude::*;
use settings::SettingsBridge;
use settings::{SettingsRuntime, SettingsStore};
use std::{
    cell::{Cell, RefCell},
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    rc::Rc,
    time::{Duration, SystemTime},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the four capture categories are independent progress flags projected to four TSX chips"
)]
/// Built-in capture categories already received in the current login session.
pub(crate) struct CaptureProgress {
    pub uid: bool,
    pub roster: bool,
    pub inventory: bool,
    pub achievements: bool,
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
    saved_error: Option<Notice>,
    manual_error: Option<Notice>,
    receipt: Option<Notice>,
    receipt_seq: u32,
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

#[derive(Clone)]
struct DirectoryControls {
    desktop: Rc<dyn DesktopHost>,
    settings: Settings,
    state: Signal<InstallationState>,
    picking: Signal<bool>,
    launcher: GameLauncher,
}

impl DirectoryControls {
    fn new(
        desktop: Rc<dyn DesktopHost>,
        settings: Settings,
        state: Signal<InstallationState>,
        launcher: GameLauncher,
    ) -> Self {
        Self {
            desktop,
            settings,
            state,
            picking: signal(false),
            launcher,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SignInOutcome {
    Signed,
    Pending,
    Failed,
}

impl SignInOutcome {
    fn from_flags(signed: bool, failed: bool) -> Self {
        if signed {
            Self::Signed
        } else if failed {
            Self::Failed
        } else {
            Self::Pending
        }
    }
}

/// Resolves the home sign-in badge and semantic tone from real sign-in outcomes.
fn sign_in_badge(
    account_bound: bool,
    community: SignInOutcome,
    game: SignInOutcome,
) -> (&'static str, crate::tone::Tone) {
    use crate::tone::Tone;
    if !account_bound {
        return ("未绑定米哈游账号", Tone::Neutral);
    }
    if community == SignInOutcome::Signed && game == SignInOutcome::Signed {
        return ("双项已签到", Tone::Accent);
    }
    if community == SignInOutcome::Failed || game == SignInOutcome::Failed {
        return ("签到异常", Tone::Danger);
    }
    if community == SignInOutcome::Pending && game == SignInOutcome::Pending {
        ("今日待签到", Tone::Neutral)
    } else {
        ("部分已签到", Tone::Warning)
    }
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

    /// Fetches the real-time daily note for the authorized account's UID.
    fn fetch_daily_note(
        &self,
        _request: genshin_go_core::miyoushe::daily_note::DailyNoteRequest,
    ) -> genshin_go_core::miyoushe::daily_note::DailyNoteOperation {
        Box::pin(async {
            Err(
                genshin_go_core::miyoushe::daily_note::DailyNoteFailure::Other(
                    "当前仅支持 Windows 米游社实时便签同步".into(),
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

    /// Reads the installed client version from `config.ini`.
    fn client_version(&self, directory: &Path) -> Option<String> {
        crate::game_install::client_version(directory)
    }

    /// Reads the free space of the volume holding an installation directory.
    fn available_space(&self, directory: &Path) -> Option<u64> {
        #[cfg(target_os = "windows")]
        {
            crate::game_install::available_bytes(directory).ok()
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = directory;
            None
        }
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
    /// This run has no login item (development host, native bridge host, or an unsupported platform).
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
    #[cfg(target_os = "windows")]
    /// Optional scripted wish-sync port installed by the isolated fixture host.
    pub(crate) wish_sync: Option<Rc<dyn crate::wishes::port::WishSyncPort>>,
    /// Optional image-cache origin override installed by the isolated fixture host.
    #[cfg(feature = "fixture")]
    pub(crate) image_cache_origin: Option<String>,
    /// Optional bridge observation callbacks installed only by the fixture host.
    #[cfg(feature = "fixture")]
    pub(crate) bridge_observers: crate::bridge_observers::BridgeObservers,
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
            Rc::new(crate::native_environment::NativeMiyousheAdapter::new());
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
            game_proxy: Rc::new(genshin_go_core::game_proxy::NoopGameProxyPort),
            settings,
            #[cfg(target_os = "windows")]
            wish_sync: None,
            #[cfg(feature = "fixture")]
            image_cache_origin: None,
            #[cfg(feature = "fixture")]
            bridge_observers: crate::bridge_observers::BridgeObservers::default(),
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
            game_proxy: Rc::new(genshin_go_core::game_proxy::NoopGameProxyPort),
            settings,
            #[cfg(target_os = "windows")]
            wish_sync: None,
            #[cfg(feature = "fixture")]
            image_cache_origin: None,
            #[cfg(feature = "fixture")]
            bridge_observers: crate::bridge_observers::BridgeObservers::default(),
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
            game_proxy: Rc::new(genshin_go_core::game_proxy::NoopGameProxyPort),
            settings,
            #[cfg(target_os = "windows")]
            wish_sync: None,
            #[cfg(feature = "fixture")]
            image_cache_origin: None,
            #[cfg(feature = "fixture")]
            bridge_observers: crate::bridge_observers::BridgeObservers::default(),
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
fn find_installations(desktop: &dyn DesktopHost, settings: &Settings) -> InstallationState {
    let mut state = InstallationState {
        directories: Vec::new(),
        candidate: None,
        saved: None,
        message: None,
        saved_error: None,
        manual_error: None,
        receipt: None,
        receipt_seq: 0,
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
                let notice = danger(format!("默认目录已失效：{error}。请重新选择游戏目录。"));
                state.message = Some(notice.clone());
                state.saved_error = Some(notice);
            }
        },
        Ok(None) => {}
        Err(error) => {
            log::warn!("读取默认游戏目录失败：{error}");
            let notice = danger(format!("读取默认目录失败：{error}。请重新选择游戏目录。"));
            state.message = Some(notice.clone());
            state.saved_error = Some(notice);
        }
    }
    if state.message.is_none() && state.launch_directory().is_none() {
        state.message = Some(if state.directories.is_empty() {
            if desktop.installer().is_some() {
                Notice::warning("未找到游戏。可选择已有游戏目录，或在游戏管理下载国服官服。")
            } else {
                Notice::warning("未找到游戏，请先安装国服官服，再选择游戏目录。")
            }
        } else {
            Notice::info("请选择游戏目录并设为默认目录。")
        });
    }
    state
}

fn bump_receipt(state: &mut InstallationState, notice: Notice) {
    state.receipt = Some(notice);
    state.receipt_seq = state.receipt_seq.wrapping_add(1);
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
            state.update(|s| {
                let notice = danger(format!("无法选择目录：{error}"));
                s.manual_error = Some(notice.clone());
                bump_receipt(s, notice);
            });
            return;
        }
    };
    match settings.set_default_directory(Some(&directory)) {
        Ok(_) => set_default(state, directory),
        Err(error) => {
            log::warn!("保存默认游戏目录失败：{error}");
            state.update(|s| {
                let notice = danger(format!("无法保存默认目录：{error}"));
                s.manual_error = Some(notice.clone());
                bump_receipt(s, notice);
            });
        }
    }
}

fn set_default(state: Signal<InstallationState>, directory: PathBuf) {
    let Some(mut next) = state.try_get() else {
        return;
    };
    next.saved = Some(SavedDirectory::Valid(directory));
    next.candidate = None;
    next.saved_error = None;
    next.manual_error = None;
    let notice = Notice::success("默认目录已保存");
    next.message = Some(notice.clone());
    bump_receipt(&mut next, notice);
    next.editing = false;
    let _ = state.try_set(next);
}
/// Runtime services shared by the encyclopedia page and the Settings library tab.
#[derive(Clone)]
struct LibraryServices {
    encyclopedia: Result<crate::encyclopedia::Encyclopedia, String>,
    image_cache: crate::image_cache::ImageCache,
}

/// Opens the encyclopedia and the image cache once so every page observes the same state.
fn open_library(
    app_data: &Result<AppDataDir, String>,
    image_cache_origin: Option<&str>,
) -> Option<LibraryServices> {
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
        image_cache: crate::image_cache::ImageCache::open_configured(directory, image_cache_origin),
    })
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

thread_local! {
    /// The chosen close behavior for the main window in the app's lifecycle.
    static CLOSE_BEHAVIOR: RefCell<Option<Rc<Cell<OnCloseBehavior>>>> = const { RefCell::new(None) };
}

/// Returns what a main-window close press should do in this run: `"quit"`,
/// `"tray"`, or `"close"` for hosts that keep their own window lifecycle
/// (headless test hosts and plain `cargo run`).
///
/// NSH 0.10.1 gives Rust components inside a JS `<Window>` a `WindowRef` whose
/// `on_close_press` reads the hidden host's main-window close signal rather
/// than the app window's, so the TSX `<Window onClosePress>` asks here and
/// carries out the action with JS desktop calls instead.
pub(crate) fn close_action() -> String {
    match CLOSE_BEHAVIOR
        .with(|slot| slot.borrow().clone())
        .map(|behavior| behavior.get())
    {
        Some(OnCloseBehavior::Quit) => "quit".to_owned(),
        Some(OnCloseBehavior::Tray) => "tray".to_owned(),
        None => "close".to_owned(),
    }
}

/// Applies the window lifecycle the player chose: close-to-tray, tray menu and
/// second-launch wake-up. The tray only exists while the player chose it, and
/// quitting is explicit so hiding the window never ends the process.
fn install_startup_behaviour(store: SettingsStore, window: WindowRef) {
    set_quit_mode(QuitMode::Explicit);
    let close_behavior = Rc::new(Cell::new(store.settings().startup.on_close));
    CLOSE_BEHAVIOR.with(|slot| *slot.borrow_mut() = Some(Rc::clone(&close_behavior)));

    let reopen_window = window.clone();
    on_reopen(move || {
        reopen_window.show();
        reopen_window.focus();
    });

    effect(move || {
        let window = window.clone();
        let behavior = store.settings().startup.on_close;
        close_behavior.set(behavior);
        if behavior != OnCloseBehavior::Tray {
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
struct DesktopUi {
    plugins: crate::plugins::PluginsSession,
    directory: DirectoryControls,
    install: Rc<InstallSession>,
    #[cfg(target_os = "windows")]
    playtime: crate::playtime::PlaytimeSession,
}

/// Installs the shared workbench services and native bridge projections.
///
/// The bridge host calls this inside its component body so every bridge and
/// notification effect is owned by the mounted TSX application.
#[expect(
    clippy::too_many_lines,
    reason = "one shell assembles the shared services, native bridges and notification effects"
)]
pub(crate) fn install_bridge_runtime(runtime: WorkbenchRuntime) {
    let WorkbenchRuntime {
        app_data,
        local_db,
        miyoushe,
        desktop,
        game_proxy: proxy_port,
        settings: settings_module,
        #[cfg(target_os = "windows")]
            wish_sync: fixture_wish_sync,
        #[cfg(feature = "fixture")]
        image_cache_origin,
        #[cfg(feature = "fixture")]
        bridge_observers,
    } = runtime;
    #[cfg(feature = "fixture")]
    let library = open_library(&app_data, image_cache_origin.as_deref());
    #[cfg(not(feature = "fixture"))]
    let library = open_library(&app_data, None);
    let revisions = RoleDataRevisions::new();
    let mut settings =
        SettingsRuntime::new(&settings_module, &app_data, library.clone(), revisions);
    #[cfg(target_os = "windows")]
    {
        let app_update = start_app_update(&app_data, &settings);
        settings.set_app_update(app_update);
    }
    if startup_behaviour_supported() {
        install_startup_behaviour(settings.store(), current_window());
    }
    #[cfg(all(target_os = "windows", not(test)))]
    settings.auto_refresh_if_needed();
    let (encyclopedia, image_cache) = library.map_or((None, None), |services| {
        (services.encyclopedia.ok(), Some(services.image_cache))
    });
    crate::encyclopedia::bridge::install(encyclopedia.clone(), local_db.as_ref().ok().cloned());
    crate::icon_bridge::install(encyclopedia.clone(), image_cache.clone());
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
    let (profile, profile_error) = load_profile(local_db.as_ref());
    #[cfg(target_os = "windows")]
    {
        crate::inventory::bridge::install(crate::inventory::bridge::BridgeServices {
            db: local_db.clone(),
            revision: revisions.inventory,
            encyclopedia: encyclopedia.clone(),
            miyoushe: miyoushe.clone(),
            #[cfg(feature = "fixture")]
            observers: bridge_observers.clone(),
        });
        crate::achievements::bridge::install(crate::achievements::bridge::BridgeServices {
            db: local_db.clone(),
            revision: revisions.achievements,
            encyclopedia: encyclopedia.clone(),
            #[cfg(feature = "fixture")]
            observers: bridge_observers.clone(),
        });
    }
    #[cfg(target_os = "windows")]
    let playtime_db = local_db.clone();
    let desktop_host = desktop.clone();
    let settings_bridge = SettingsBridge::new(settings.clone(), desktop_host.clone());
    #[cfg(target_os = "windows")]
    let wish_sync_port: Rc<dyn crate::wishes::port::WishSyncPort> = fixture_wish_sync
        .unwrap_or_else(|| {
            Rc::new(crate::wishes::port::RealWishSync::new(
                settings_module.clone(),
                desktop.clone(),
            ))
        });
    #[cfg(target_os = "windows")]
    let wishes_bridge = crate::wishes::bridge::WishesBridge::new(
        local_db.clone(),
        profile,
        revisions.wishes,
        encyclopedia.clone(),
        wish_sync_port,
        settings_module.clone(),
    );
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
            plugins.clone(),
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
    let plugins_bridge = desktop_ui
        .as_ref()
        .map(|ui| crate::plugins::PluginsBridge::new(ui.plugins.clone(), game_proxy.clone()));
    #[cfg(target_os = "windows")]
    let auto_wear = crate::presets::auto_wear::AutoWearSession::new(
        local_db.as_ref().ok().cloned(),
        game_proxy.clone(),
        encyclopedia.clone(),
        revisions,
    );
    let (community_sign_in, game_sign_in) = sign_in_sessions(&local_db, &miyoushe, profile);
    let daily_note =
        crate::daily_note::DailyNoteSession::new(local_db.clone(), Rc::clone(&miyoushe), profile);
    let account_controls = crate::accounts::AccountControls::new(profile);
    let account_overview = crate::accounts::AccountOverviewSession::new(
        local_db.clone(),
        miyoushe.clone(),
        profile,
        revisions,
        #[cfg(target_os = "windows")]
        image_cache.clone(),
    );
    let home_overview = account_overview.clone();
    let account_bridge = crate::accounts::AccountBridge::new(
        account_controls,
        local_db.clone(),
        Rc::clone(&miyoushe),
        profile,
        revisions,
        account_overview,
        community_sign_in.clone(),
        game_sign_in.clone(),
    );
    #[cfg(target_os = "windows")]
    let home_game_bridge = home_game_bridge::HomeGameBridge::new(
        desktop_ui.as_ref().map(|ui| ui.directory.clone()),
        desktop_ui.as_ref().map(|ui| Rc::clone(&ui.install)),
        profile,
        home_overview,
        community_sign_in.clone(),
        game_sign_in.clone(),
        game_proxy.clone(),
        desktop_ui.as_ref().map(|ui| ui.playtime.clone()),
        Some(auto_wear.clone()),
        daily_note.clone(),
    );
    #[cfg(not(target_os = "windows"))]
    let home_game_bridge = home_game_bridge::HomeGameBridge::new(
        desktop_ui.as_ref().map(|ui| ui.directory.clone()),
        desktop_ui.as_ref().map(|ui| Rc::clone(&ui.install)),
        profile,
        home_overview,
        game_proxy.clone(),
        daily_note,
    );
    #[cfg(target_os = "windows")]
    let profile_bridge = crate::profile_bridge::ProfileBridge::new(
        local_db.clone(),
        profile,
        profile_error,
        revisions,
        encyclopedia.clone(),
        game_proxy.clone(),
        auto_wear,
    );
    #[cfg(feature = "fixture")]
    let profile_bridge = profile_bridge.with_observers(bridge_observers);
    settings_bridge.install();
    settings::mount_notifications();
    account_bridge.install();
    crate::accounts::mount_notifications();
    home_game_bridge.install();
    home_game_bridge::mount_notifications();
    #[cfg(target_os = "windows")]
    {
        wishes_bridge.install();
        crate::wishes::bridge::mount_notifications();
        profile_bridge.install();
        crate::profile_bridge::mount_notifications();
    }
    if let Some(bridge) = plugins_bridge {
        bridge.install();
    }
    crate::plugins::mount_notifications();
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

#[cfg(test)]
mod tests {
    use super::*;

    struct DirectoryHost;

    impl DesktopHost for DirectoryHost {
        fn discover(&self) -> Result<Vec<PathBuf>, String> {
            Ok(vec![PathBuf::from("D:/原神")])
        }

        fn validate(&self, directory: &Path) -> Result<PathBuf, String> {
            if directory == Path::new("D:/原神") {
                Ok(directory.to_path_buf())
            } else {
                Err("不是国服官服游戏目录".into())
            }
        }
    }

    #[test]
    fn invalid_saved_default_uses_a_dedicated_saved_error() -> Result<(), String> {
        let settings = Settings::memory();
        settings
            .set_default_directory(Some(Path::new("D:/已失效")))
            .map_err(|error| error.clone())?;
        let state = find_installations(&DirectoryHost, &settings);
        assert!(matches!(state.saved, Some(SavedDirectory::Invalid(_))));
        assert!(state.saved_error.is_some());
        assert!(state.manual_error.is_none());
        assert_eq!(state.receipt_seq, 0);
        assert_eq!(state.message, state.saved_error);
        Ok(())
    }
}
