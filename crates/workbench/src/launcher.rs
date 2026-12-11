//! Application boundary shared by the native root and the isolated test host.

mod home;
mod icons;
mod launch;
mod settings;
mod sidebar;
#[cfg(test)]
mod tests;
mod topbar;

use crate::game_install::{InstallControl, InstallOperation, InstallSession};
use crate::game_proxy::{GameProxyAccess, GameProxyPort};
use crate::local_db::{AppDataDir, LocalDb};
use crate::role_data::RoleDataRevisions;
use genshin_go_core::settings::ThemePreference;
use home::{DirectoryControls, game_management, home};
use launch::GameLauncher;
use nsh_base::tooltip;
use nsh_core::element::{ImageSrc, svg};
use nsh_core::prelude::*;
use nsh_core::{AccessibilityState, Checked};
use settings::{SettingsRuntime, SettingsStore, settings_page};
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
#[derive(Clone)]
pub struct MaterialSyncRequest {
    /// Verified game account that owns the materials.
    pub account: crate::profile::VerifiedAccount,
    /// Web Cookie header used for the calculator endpoints.
    pub web_cookie: String,
}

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
        Box::pin(async { Err("本期仅支持 Windows 扫码授权".into()) })
    }

    /// Retrieves the current state of a QR authorization session.
    fn poll_qr(
        &self,
        _qr: crate::accounts::QrSession,
    ) -> crate::accounts::AccountOperation<crate::accounts::QrStatus> {
        Box::pin(async { Err("本期仅支持 Windows 扫码授权".into()) })
    }

    /// Resolves the unique game `UID` associated with the scanned authorization.
    fn verify_uid(
        &self,
        _authorization: crate::accounts::Authorization,
        _device_id: String,
    ) -> crate::accounts::AccountOperation<String> {
        Box::pin(async { Err("本期仅支持 Windows 账号归属验证".into()) })
    }

    /// Checks a saved account authorization with the remote `MiYouShe` service.
    fn check_authorization(
        &self,
        _authorization: crate::accounts::Authorization,
        _device_id: String,
    ) -> crate::accounts::AccountOperation<bool> {
        Box::pin(async { Err("本期仅支持 Windows 授权验证".into()) })
    }

    /// Samples the community service date and cumulative system suspend time.
    fn community_clock(&self) -> Option<crate::community_sign_in::Clock> {
        None
    }

    /// Checks or submits today's community sign-in using preloaded credentials and guard.
    fn community_sign_in(
        &self,
        _request: crate::community_sign_in::SignInRequest,
    ) -> crate::community_sign_in::Operation {
        Box::pin(async {
            Err(crate::community_sign_in::Failure::Other(
                "本期仅支持 Windows 社区签到".into(),
            ))
        })
    }

    /// Checks or submits today's Genshin game sign-in using preloaded credentials and guard.
    fn game_sign_in(
        &self,
        _request: crate::game_sign_in::GameSignInRequest,
    ) -> crate::game_sign_in::Operation {
        Box::pin(async {
            Err(crate::community_sign_in::Failure::Other(
                crate::game_sign_in::UNSUPPORTED.into(),
            ))
        })
    }

    /// Fetches the authorized UID's growth materials from the `MiYouShe` calculator.
    fn sync_mihoyo_materials(&self, _request: MaterialSyncRequest) -> MaterialSyncOperation {
        Box::pin(async { Err("本期仅支持 Windows 米游社材料同步".into()) })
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
        _control: crate::game_install::preload::PreloadControl,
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
        _control: crate::game_install::preload::PreloadControl,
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
        _control: crate::game_install::preload::PreloadControl,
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

    /// Loads the saved default game directory.
    fn load_default(&self) -> Result<Option<PathBuf>, String> {
        Ok(None)
    }

    /// Saves a default game directory.
    fn save_default(&self, _directory: &Path) -> Result<(), String> {
        Err("当前环境不支持保存默认游戏目录".into())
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
        GameLaunch::Ready(Err("本期仅支持 Windows 启动游戏".into()))
    }

    /// Opens a local directory in the system file manager.
    fn open_directory(&self, _directory: &Path) -> Result<(), String> {
        Err("当前环境不支持打开系统文件夹".into())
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
}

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
        #[cfg(target_os = "windows")]
        let miyoushe: Rc<dyn MiyoushePort> =
            Rc::new(crate::native_environment::NativeMiyousheAdapter);
        #[cfg(not(target_os = "windows"))]
        let miyoushe: Rc<dyn MiyoushePort> = Rc::new(NoopMiyoushePort);
        let desktop: Option<Rc<dyn DesktopHost>> = Some(Rc::new(
            crate::native_environment::NativeDesktopHost::new(app_data.clone()),
        ));
        Self {
            app_data,
            local_db,
            miyoushe,
            desktop,
            game_proxy: Rc::new(crate::game_proxy::NoopGameProxyPort),
        }
    }

    /// Builds a minimal companion runtime from an open [`LocalDb`] with no [`DesktopHost`].
    #[must_use]
    pub fn with_local_db(db: LocalDb) -> Self {
        Self {
            app_data: Ok(db.app_data().clone()),
            local_db: Ok(db),
            miyoushe: Rc::new(NoopMiyoushePort),
            desktop: None,
            game_proxy: Rc::new(crate::game_proxy::NoopGameProxyPort),
        }
    }

    /// Builds a headless companion runtime with deferred database initialization from `app_data`.
    #[must_use]
    pub fn headless(app_data: Result<AppDataDir, String>) -> Self {
        let local_db = app_data
            .as_ref()
            .map(|dir| LocalDb::open_deferred(dir.clone()))
            .map_err(Clone::clone);
        Self {
            app_data,
            local_db,
            miyoushe: Rc::new(NoopMiyoushePort),
            desktop: None,
            game_proxy: Rc::new(crate::game_proxy::NoopGameProxyPort),
        }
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
    message: String,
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

fn find_installations(desktop: &dyn DesktopHost) -> InstallationState {
    let mut state = InstallationState {
        directories: Vec::new(),
        candidate: None,
        saved: None,
        message: String::new(),
        editing: false,
    };
    match desktop.discover() {
        Ok(paths) => state.directories = paths,
        Err(error) => state.message = format!("自动查找失败：{error}。请选择游戏目录。"),
    }
    match desktop.load_default() {
        Ok(Some(directory)) => match desktop.validate(&directory) {
            Ok(directory) => state.saved = Some(SavedDirectory::Valid(directory)),
            Err(error) => {
                state.saved = Some(SavedDirectory::Invalid(directory));
                state.message = format!("默认目录已失效：{error}。请重新选择游戏目录。");
            }
        },
        Ok(None) => {}
        Err(error) => state.message = format!("读取默认目录失败：{error}。请重新选择游戏目录。"),
    }
    if state.message.is_empty() {
        state.message = if state.launch_directory().is_some() {
            "默认目录已载入"
        } else if state.directories.is_empty() {
            if desktop.installer().is_some() {
                "未找到游戏。可选择已有游戏目录，或下载国服官服。"
            } else {
                "未找到游戏，请先安装国服官服，再选择游戏目录。"
            }
        } else {
            "请选择游戏目录并设为默认目录。"
        }
        .into();
    }
    state
}

fn select(desktop: &dyn DesktopHost, state: Signal<InstallationState>, path: &Path) {
    let directory = match desktop.validate(path) {
        Ok(directory) => directory,
        Err(error) => {
            state.update(|s| s.message = format!("无法选择目录：{error}"));
            return;
        }
    };
    match desktop.save_default(&directory) {
        Ok(()) => set_default(state, directory),
        Err(error) => state.update(|s| s.message = format!("无法保存默认目录：{error}")),
    }
}

fn set_default(state: Signal<InstallationState>, directory: PathBuf) {
    state.update(|s| {
        s.saved = Some(SavedDirectory::Valid(directory));
        s.candidate = None;
        s.message = "默认目录已保存".into();
        s.editing = false;
    });
}

// ---------------------------------------------------------------------------
// 语义令牌（DESIGN.md 第 01/07 节）
//
// 浅色：以 DESIGN.md 第 01 节色板为准，仅按 .fig 的绿灰色相做 1–3 点的微调
//       （纸白 #fafafa → #fafbfa，发丝边 #ebebeb → #eaedeb），明度关系不变。
// 深色：DESIGN.md 未定义。推导依据：
//   1. 底色取 .fig 深色页底 #101720，卡片 #17232D，顶栏/侧栏 #151F29
//      （docs/design/fig-vs-app-style-gaps.md 第 1 节深色对照表）；
//   2. 明度关系沿用 DESIGN.md：页面 < 侧栏 < 卡片，卡片比页底亮一档，
//      文字 INK 对纸底 ≥ 12:1、MUTED_INK ≥ 4.5:1；
//   3. 色相统一收在 .fig 的冷石板蓝（200°–210°）与终端绿（ACCENT）两支，
//      不再引入绿灰以外的第三套色相。
// ---------------------------------------------------------------------------
const PAPER: AdaptiveColor = AdaptiveColor::rgb(0x00fa_fbfa, 0x0010_1720);
pub(crate) const SURFACE: AdaptiveColor = AdaptiveColor::rgb(0x00fa_fbfa, 0x0015_1f29);
pub(crate) const CARD: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x0017_232d);
pub(crate) const BORDER: AdaptiveColor = AdaptiveColor::rgb(0x00ea_edeb, 0x0030_4452);
pub(crate) const INK: AdaptiveColor = AdaptiveColor::rgb(0x0017_1717, 0x00e6_f0f5);
pub(crate) const BODY_INK: AdaptiveColor = AdaptiveColor::rgb(0x004d_4d4d, 0x00b9_c8d2);
pub(crate) const MUTED_INK: AdaptiveColor = AdaptiveColor::rgb(0x0066_6666, 0x00a6_b8c6);
pub(crate) const ACCENT: AdaptiveColor = AdaptiveColor::rgb(0x0029_7a3a, 0x0083_dfc3);
/// 主操作：浅色近黑底白字，深色亮底深字（DESIGN.md 主操作语义）。
pub(crate) const PRIMARY_BG: AdaptiveColor = AdaptiveColor::rgb(0x0017_1717, 0x00e8_eef0);
pub(crate) const PRIMARY_INK: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x0010_1720);
/// 轻控件底：用纸白与卡片之间的中性阶替代 NSH `theme()` 灰块。
pub(crate) const CONTROL: AdaptiveColor = AdaptiveColor::rgb(0x00f1_f3f2, 0x001b_2733);
/// 表头 / 输入底：浅色回到纸白中性阶，深色用卡片同族的深一档。
pub(crate) const TABLE_HEADER: AdaptiveColor = AdaptiveColor::rgb(0x00f7_f8f7, 0x001b_2733);
/// 选中浅 tint：明度关系参考 .fig `#DEF0E9/#E1EFEA`，色相按 Terminal Green。
pub(crate) const NAV_ACTIVE_BG: AdaptiveColor = AdaptiveColor::rgb(0x00e4_efe9, 0x001b_332e);
pub(crate) const NAV_ACTIVE_INK: AdaptiveColor = AdaptiveColor::rgb(0x0029_7a3a, 0x0083_dfc3);
/// 业务危险色：全仓唯一一套（DESIGN.md 01 节未定义，取 .fig 深色语义色推导）。
pub(crate) const DANGER_BG: AdaptiveColor = AdaptiveColor::rgb(0x00fa_eceb, 0x003d_2225);
pub(crate) const DANGER_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x00d8_a2a0, 0x0070_454a);
pub(crate) const DANGER_INK: AdaptiveColor = AdaptiveColor::rgb(0x00b8_3c36, 0x00f2_9b95);
pub(crate) const DANGER_SOLID_BG: AdaptiveColor = AdaptiveColor::rgb(0x00b8_3c36, 0x00a3_453f);
pub(crate) const DANGER_SOLID_INK: AdaptiveColor = AdaptiveColor::rgb(0x00ff_f0ee, 0x00ff_f0ee);
const NAV_HOVER_BG: AdaptiveColor = AdaptiveColor::rgb(0x00f3_f5f4, 0x001a_2530);
const TOOLTIP_BG: AdaptiveColor = AdaptiveColor::rgb(0x0017_1717, 0x00eb_ebeb);
const TOOLTIP_INK: AdaptiveColor = AdaptiveColor::rgb(0x00fa_fafa, 0x0017_1717);
/// Defines the shared modal scrim drawn behind every workbench dialog.
pub(crate) const DIALOG_BACKDROP: AdaptiveColor = AdaptiveColor::rgb(0x0017_1717, 0x0000_0000);
const NARROW_CONTENT_WIDTH: f32 = 560.0;
const OVERVIEW_ONE_COLUMN_WIDTH: f32 = 480.0;
const OVERVIEW_TWO_COLUMN_WIDTH: f32 = 800.0;

const SIDEBAR_EXPANDED_WIDTH: f32 = 212.0;
const SIDEBAR_COLLAPSED_WIDTH: f32 = 72.0;

#[derive(Clone, Copy)]
struct WorkbenchAppearance {
    settings: SettingsStore,
}

impl WorkbenchAppearance {
    fn new(settings: SettingsStore) -> Self {
        let appearance = Self { settings };
        Self::apply_scheme(appearance.settings.theme_preference());
        appearance
    }

    fn apply_scheme(theme: ThemePreference) {
        set_color_scheme(match theme {
            ThemePreference::System => Appearance::System,
            ThemePreference::Light => Appearance::Light,
            ThemePreference::Dark => Appearance::Dark,
        });
    }

    fn theme_preference(self) -> ThemePreference {
        self.settings.theme_preference()
    }

    fn set_theme(self, theme: ThemePreference) {
        if self
            .settings
            .update(|settings| settings.appearance.theme = theme)
        {
            Self::apply_scheme(theme);
        }
    }

    fn is_dark() -> bool {
        dark()
    }

    fn toggle_dark(self) {
        self.set_theme(if Self::is_dark() {
            ThemePreference::Light
        } else {
            ThemePreference::Dark
        });
    }

    fn is_collapsed(self) -> bool {
        self.settings.sidebar_collapsed()
    }

    fn set_sidebar_collapsed(self, collapsed: bool) {
        self.settings
            .update(|settings| settings.appearance.sidebar_collapsed = collapsed);
    }

    fn toggle_sidebar(self) {
        self.set_sidebar_collapsed(!self.is_collapsed());
    }

    fn sidebar_width(self) -> f32 {
        if self.is_collapsed() {
            SIDEBAR_COLLAPSED_WIDTH
        } else {
            SIDEBAR_EXPANDED_WIDTH
        }
    }

    fn content_width(self) -> f32 {
        (window().width.0 - self.sidebar_width() - 1.0).max(0.0)
    }

    fn narrow_content(self) -> bool {
        self.content_width() < NARROW_CONTENT_WIDTH
    }

    fn overview_columns(self) -> u16 {
        match self.content_width() {
            width if width < OVERVIEW_ONE_COLUMN_WIDTH => 1,
            width if width < OVERVIEW_TWO_COLUMN_WIDTH => 2,
            _ => 4,
        }
    }

    fn tight_content(self) -> bool {
        self.content_width() < 280.0
    }
}

fn icon_svg(markup: &'static str, size: f32) -> Svg {
    svg(ImageSrc::svg_markup(markup)).w(px(size)).h(px(size))
}

fn styled_tooltip<M>(
    placement: Placement,
    offset: f32,
    disabled: impl nsh_core::element::IntoProp<bool, M>,
    label: impl IntoReactive<SharedString>,
) -> nsh_base::TooltipElement {
    tooltip()
        .placement(placement)
        .offset(px(offset))
        .delay(150.0)
        .disabled(disabled)
        .px_2()
        .py_1()
        .rounded(px(6.0))
        .bg(TOOLTIP_BG)
        .text_color(TOOLTIP_INK)
        .child(text(label).text_size(px(12.0)))
}

fn button_frame(label: impl Into<String>) -> View {
    view()
        .px(px(16.0))
        .py(px(8.0))
        .rounded(px(6.0))
        .role(AccessibilityRole::Button)
        .child(text(label.into()).text_size(px(14.0)).min_w(px(0.0)))
}

pub(crate) fn action_button(label: impl Into<String>, action: impl Fn() + 'static) -> View {
    action_button_with(label, action, None).0
}

fn reactive_action_button(
    label: impl IntoReactive<SharedString>,
    action: impl Fn() + 'static,
) -> View {
    let base = view()
        .px(px(16.0))
        .py(px(8.0))
        .rounded(px(6.0))
        .role(AccessibilityRole::Button)
        .child(text(label).text_size(px(14.0)).min_w(px(0.0)));
    crate::keyboard::register_button(base, Rc::new(action), None).0
}

pub(crate) fn action_button_with(
    label: impl Into<String>,
    action: impl Fn() + 'static,
    enabled: Option<Rc<dyn Fn() -> bool>>,
) -> (View, Option<crate::keyboard::FocusHandle>) {
    crate::keyboard::register_button(button_frame(label), Rc::new(action), enabled)
}

/// 次操作：白底（深色为卡片底）+ 发丝边 + 正文色文字，替代旧的灰绿实心底。
pub(crate) fn button(label: impl Into<String>, action: impl Fn() + 'static) -> impl IntoElement {
    secondary_button_style(action_button(label, action))
}

pub(crate) fn secondary_button_style(button: View) -> View {
    button
        .bg(CARD)
        .text_color(INK)
        .border_1()
        .border_color(BORDER)
}

/// 唯一高权重主操作：浅色近黑底白字，深色亮底深字。
pub(crate) fn primary_button(label: impl Into<String>, action: impl Fn() + 'static) -> View {
    let button = primary_button_style(button_frame(label));
    crate::keyboard::register_button(button, Rc::new(action), None).0
}

pub(crate) fn primary_button_style(button: View) -> View {
    button.bg(PRIMARY_BG).text_color(PRIMARY_INK)
}

/// 一组不可再分内容的卡片表面：`CARD` + 发丝边 + `6px` 圆角 + `16px` 内边距。
pub(crate) fn card_surface() -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .p(px(16.0))
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .gap_2()
}

/// 卡片与区块标题：`16px` / `SEMIBOLD` / `INK`。
pub(crate) fn card_heading(label: impl Into<SharedString>) -> impl IntoElement {
    text(label.into())
        .text_size(px(16.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(INK)
}

/// 一行「标签：值」，标签固定宽度并弱化为 `MUTED_INK`。
pub(crate) fn property_line(label: &'static str, value: impl IntoReactive<SharedString>) -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_baseline()
        .gap_2()
        .child(
            text(label)
                .w(px(96.0))
                .flex_shrink_0()
                .text_size(px(13.0))
                .text_color(MUTED_INK),
        )
        .child(
            text(value)
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(13.0))
                .text_color(INK),
        )
}

/// 页内状态条：一条发丝边卡片容纳 UID、来源、时间与条目数。
pub(crate) fn status_strip(
    entries: impl IntoIterator<Item = (SharedString, SharedString)>,
) -> View {
    status_strip_with_id("page-status-strip", entries)
}

/// Builds the shared metadata strip with a page-specific test identifier.
pub(crate) fn status_strip_with_id(
    test_id: &'static str,
    entries: impl IntoIterator<Item = (SharedString, SharedString)>,
) -> View {
    view()
        .test_id(test_id)
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .children(entries.into_iter().map(|(label, value)| {
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(text(label).text_size(px(12.0)).text_color(MUTED_INK))
                .child(
                    text(value)
                        .text_size(px(13.0))
                        .text_color(INK)
                        .tabular_nums(),
                )
                .into_element()
        }))
}

/// 轻量标签：默认中性底，不抢主操作权重。
pub(crate) fn quiet_badge(label: impl Into<SharedString>) -> View {
    view()
        .flex_shrink_0()
        .px(px(8.0))
        .py(px(2.0))
        .rounded_full()
        .bg(CONTROL)
        .child(
            text(label.into())
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(MUTED_INK),
        )
}

/// 页面内的一行发丝分隔线。
pub(crate) fn hairline() -> View {
    view().w_full().h(px(1.0)).bg(BORDER)
}

pub(crate) fn focusable_button(
    label: impl Into<String>,
    action: impl Fn(Option<crate::keyboard::FocusHandle>) + 'static,
) -> (View, Option<crate::keyboard::FocusHandle>) {
    let base = secondary_button_style(button_frame(label));
    crate::keyboard::register_button_with_handle(base, action, None)
}

const SWITCH_OFF_TRACK: AdaptiveColor = AdaptiveColor::rgb(0x00e4_e6e5, 0x002a_3a48);
const SWITCH_ON_TRACK: AdaptiveColor = AdaptiveColor::rgb(0x0029_7a3a, 0x0083_dfc3);
const SWITCH_OFF_THUMB: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x00e6_f0f5);
const SWITCH_ON_THUMB: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x0014_2821);

pub(crate) fn toggle_switch(
    test_id: &str,
    accessibility_label: impl Into<String>,
    checked: impl Fn() -> bool + 'static,
    on_toggle: impl Fn() + 'static,
) -> (View, Option<crate::keyboard::FocusHandle>) {
    toggle_switch_sized(
        test_id,
        accessibility_label,
        checked,
        on_toggle,
        (44.0, 24.0, 3.0, 18.0),
    )
}

pub(crate) fn toggle_switch_sized(
    test_id: &str,
    accessibility_label: impl Into<String>,
    checked: impl Fn() -> bool + 'static,
    on_toggle: impl Fn() + 'static,
    (width, height, padding, thumb): (f32, f32, f32, f32),
) -> (View, Option<crate::keyboard::FocusHandle>) {
    let checked: Rc<dyn Fn() -> bool> = Rc::new(checked);
    let checked_state = checked.clone();
    let checked_bg = checked.clone();
    let checked_end = checked.clone();
    let checked_start = checked.clone();
    let checked_thumb = checked;
    let track = view()
        .test_id(test_id)
        .w(px(width))
        .h(px(height))
        .p(px(padding))
        .rounded_full()
        .flex_row()
        .items_center()
        .role(AccessibilityRole::Switch)
        .label(accessibility_label.into())
        .accessibility_state(move || AccessibilityState {
            checked: Some(if checked_state() {
                Checked::True
            } else {
                Checked::False
            }),
            ..Default::default()
        })
        .bg(move || {
            if checked_bg() {
                SWITCH_ON_TRACK
            } else {
                SWITCH_OFF_TRACK
            }
        })
        .style_when(move || checked_end(), Styled::justify_end)
        .style_when(move || !checked_start(), Styled::justify_start)
        .child(view().w(px(thumb)).h(px(thumb)).rounded_full().bg(move || {
            if checked_thumb() {
                SWITCH_ON_THUMB
            } else {
                SWITCH_OFF_THUMB
            }
        }));
    crate::keyboard::register_button_with_handle(track, move |_| on_toggle(), None)
}

pub(crate) fn selectable_button(
    test_id: &'static str,
    label: impl Into<String>,
    selected: impl Fn() -> bool + Copy + 'static,
    action: impl Fn() + 'static,
) -> View {
    action_button(label, action)
        .test_id(test_id)
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            ..Default::default()
        })
        .border_1()
        .border_color(BORDER)
        .bg(move || if selected() { NAV_ACTIVE_BG } else { CARD })
        .text_color(move || {
            if selected() {
                NAV_ACTIVE_INK
            } else {
                MUTED_INK
            }
        })
        .style_when(selected, |style| style.font_weight(FontWeight::SEMIBOLD))
}

/// 分段控件轨道：浅色轨道 + 白色选中段，替代「两个实心主色按钮」。
pub(crate) fn segmented_control(segments: impl IntoIterator<Item = View>) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .p(px(2.0))
        .gap(px(2.0))
        .rounded(px(6.0))
        .bg(CONTROL)
        .border_1()
        .border_color(BORDER)
        .children(segments)
}

pub(crate) fn segment_button(
    test_id: &'static str,
    label: impl Into<String>,
    selected: impl Fn() -> bool + Copy + 'static,
    action: impl Fn() + 'static,
) -> View {
    let base = view()
        .test_id(test_id)
        .px(px(12.0))
        .py(px(5.0))
        .rounded(px(6.0))
        .role(AccessibilityRole::Button)
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            ..Default::default()
        })
        .bg(move || {
            if selected() {
                CARD
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .border_1()
        .border_color(BORDER)
        .text_color(move || if selected() { INK } else { MUTED_INK })
        .style_when(selected, |style| style.font_weight(FontWeight::SEMIBOLD))
        .child(text(label.into()).text_size(px(13.0)).min_w(px(0.0)));
    crate::keyboard::register_button(base, Rc::new(action), None).0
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
            Self::Community => "米游社账号、社区签到与游戏福利。",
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
    appearance: WorkbenchAppearance,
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

/// Builds the captured material item ID to GOOD key index from the game data pack.
#[cfg(target_os = "windows")]
fn capture_material_keys(
    encyclopedia: Option<&crate::encyclopedia::Encyclopedia>,
) -> std::collections::BTreeMap<u32, String> {
    let Some(data) = encyclopedia.and_then(|encyclopedia| encyclopedia.data().ok()) else {
        return std::collections::BTreeMap::new();
    };
    data.entries(crate::encyclopedia::Category::Materials)
        .iter()
        .filter_map(|entry| {
            let id = u32::try_from(entry.internal_id()?).ok()?;
            Some((id, entry.good_key()?.to_owned()))
        })
        .collect()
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

/// Renders the workbench shell with explicit [`WorkbenchRuntime`] adapters.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "one shell assembles the page signal, runtime adapters, and shared services"
)]
pub fn launcher(runtime: WorkbenchRuntime) -> impl IntoElement {
    let _keyboard = crate::keyboard::KeyboardFocus::install();
    let WorkbenchRuntime {
        app_data,
        local_db,
        miyoushe,
        desktop,
        game_proxy: proxy_port,
    } = runtime;
    let library = open_library(&app_data);
    let settings = SettingsRuntime::new(&app_data, library.clone());
    #[cfg(all(target_os = "windows", not(test)))]
    settings.auto_refresh_if_needed();
    let (encyclopedia, image_cache) = library.map_or((None, None), |services| {
        (services.encyclopedia.ok(), Some(services.image_cache))
    });
    let page = signal(if desktop.is_some() {
        Page::Home
    } else {
        Page::Community
    });
    let appearance = WorkbenchAppearance::new(settings.store());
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
    let desktop_ui = desktop.map(|host| {
        let state = signal(find_installations(host.as_ref()));
        let plugins = crate::plugins::PluginsSession::new(local_db.as_ref().ok(), host.clone());
        #[cfg(target_os = "windows")]
        let material_keys = {
            let encyclopedia = encyclopedia.clone();
            Rc::new(move || capture_material_keys(encyclopedia.as_ref()))
                as Rc<dyn Fn() -> std::collections::BTreeMap<u32, String>>
        };
        #[cfg(target_os = "windows")]
        let capture = crate::capture::sync::Sync::new(
            local_db.clone(),
            host.clone(),
            profile,
            revisions,
            material_keys,
        );
        #[cfg(target_os = "windows")]
        let playtime = crate::playtime::PlaytimeSession::new(playtime_db.clone(), host.clone());
        let launch = GameLauncher::new(
            host.clone(),
            state,
            Rc::new(plugins.clone()),
            #[cfg(target_os = "windows")]
            capture,
        );
        let directory = DirectoryControls::new(host.clone(), state, launch);
        let install = InstallSession::new(host, move |path| set_default(state, path));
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
        .child(view().h(px(1.0)).bg(BORDER))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(sidebar(page, appearance, has_desktop, download_status))
                .child(view().w(px(1.0)).bg(BORDER))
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
    appearance: WorkbenchAppearance,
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
                .child(community_error.map(text))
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
    appearance: WorkbenchAppearance,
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
            Some(format!("读取本机数据失败：{error}")),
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
    appearance: WorkbenchAppearance,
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
