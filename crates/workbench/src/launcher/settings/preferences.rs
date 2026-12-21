//! General preferences controller: appearance, close behavior, log level, and
//! data-directory status interactions.

use super::super::{DesktopHost, ElevatedRestartError, ElevationStatus, StartupElevationBlock};
use super::SettingsStore;
use crate::diagnostics::{self, DiagnosticsRequest, ResetOutcome};
use crate::error_text::{Notice, danger};
use genshin_go_core::settings::{LogLevel, OnCloseBehavior, ThemePreference, WindowSettings};
use genshin_go_ui::keyboard::FocusHandle;
use genshin_go_ui::spacing::{
    NARROW_CONTENT_WIDTH, OVERVIEW_ONE_COLUMN_WIDTH, OVERVIEW_TWO_COLUMN_WIDTH,
    SIDEBAR_COLLAPSED_WIDTH, SIDEBAR_EXPANDED_WIDTH, TIGHT_CONTENT_WIDTH,
};
use nsh_core::element::pick_save_path;
use nsh_core::file_dialog::{FileFilter, SaveDialog};
use nsh_core::prelude::*;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Opens a directory in the host file manager; a narrow seam for controller tests.
trait DirectoryOpener {
    fn open_directory(&self, directory: &Path) -> Result<(), String>;
}

struct DesktopOpener<'a>(&'a dyn DesktopHost);

impl DirectoryOpener for DesktopOpener<'_> {
    fn open_directory(&self, directory: &Path) -> Result<(), String> {
        self.0.open_directory(directory)
    }
}

/// A completed diagnostics export attempt, mapped to the player-facing message.
enum ExportOutcome {
    Saved(PathBuf),
    Cancelled,
    SavePathFailed,
    ExportFailed,
}

/// Player-facing status of the data card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct DataPanelState {
    message: Option<Notice>,
    export_busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExportStart {
    Busy,
    MissingDirectory,
    Started,
}

impl DataPanelState {
    fn begin_export(&mut self, directory: Option<&Path>) -> ExportStart {
        if self.export_busy {
            return ExportStart::Busy;
        }
        if directory.is_none() {
            self.message = Some(Notice::danger("无法确定本机数据目录"));
            return ExportStart::MissingDirectory;
        }
        self.export_busy = true;
        self.message = Some(Notice::info("正在准备诊断包…"));
        ExportStart::Started
    }

    fn finish_export(&mut self, outcome: &ExportOutcome) {
        self.export_busy = false;
        self.message = Some(match outcome {
            ExportOutcome::Saved(saved) => Notice::success(format!(
                "诊断包已保存到 {}（仅保存在本机）",
                saved.display()
            )),
            ExportOutcome::Cancelled => Notice::info("已取消导出诊断包"),
            ExportOutcome::SavePathFailed => Notice::danger("无法选择保存位置，请稍后重试。"),
            ExportOutcome::ExportFailed => Notice::danger("无法导出诊断包，请检查保存位置后重试。"),
        });
    }
}

/// Player-visible status of the administrator-launch preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LaunchAsAdminPhase {
    /// No elevation request was made in this run.
    Idle,
    /// The process already holds administrator rights.
    Elevated,
    /// A UAC request is in flight.
    Requesting,
    /// The user declined UAC in this run; automatic retry is disabled.
    Declined,
    /// Elevation failed or is unsupported in this run.
    Failed,
    /// The login item started this process; login starts stay non-elevated.
    SuppressedAtLogin,
}

/// Plain state model for the administrator-launch preference controller.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LaunchAsAdminState {
    startup_checked: bool,
    phase: LaunchAsAdminPhase,
    notice: Option<Notice>,
}

impl LaunchAsAdminState {
    fn new() -> Self {
        Self {
            startup_checked: false,
            phase: LaunchAsAdminPhase::Idle,
            notice: None,
        }
    }

    /// Plans one elevation request; returns whether the host should be called.
    fn plan_launch(
        &mut self,
        status: ElevationStatus,
        block: Option<StartupElevationBlock>,
        startup: bool,
    ) -> bool {
        if self.phase == LaunchAsAdminPhase::Requesting {
            return false;
        }
        match status {
            ElevationStatus::Elevated => {
                self.phase = LaunchAsAdminPhase::Elevated;
                self.notice = Some(Notice::info("当前已以管理员身份运行，无需重复提权。"));
                false
            }
            ElevationStatus::Unsupported => {
                self.phase = LaunchAsAdminPhase::Failed;
                self.notice = Some(Notice::warning(
                    "当前运行方式不支持以管理员身份启动，设置已保存但不会生效。",
                ));
                false
            }
            ElevationStatus::Standard => {
                if startup && let Some(block) = block {
                    match block {
                        StartupElevationBlock::LaunchedAtLogin => {
                            self.phase = LaunchAsAdminPhase::SuppressedAtLogin;
                            self.notice = Some(Notice::info(
                                "检测到开机自启启动：登录项以普通权限启动，不会在登录时弹出 UAC；手动启动启动器或点击“以管理员身份重启”可提权。",
                            ));
                        }
                        StartupElevationBlock::HandoffLoopGuard => {
                            self.phase = LaunchAsAdminPhase::Failed;
                            self.notice = Some(Notice::warning(
                                "本次已通过管理员交接启动但仍未获得管理员权限，已停止自动重试；请手动重试或检查 Windows UAC 设置。",
                            ));
                        }
                    }
                    return false;
                }
                self.phase = LaunchAsAdminPhase::Requesting;
                self.notice = Some(Notice::info("正在请求以管理员身份重启启动器…"));
                true
            }
        }
    }

    fn apply_launch_result(&mut self, result: &Result<(), ElevatedRestartError>) {
        match result {
            Ok(()) => {
                // The native host quits after Windows creates the elevated
                // process; keep the progress notice if it is still visible.
                self.phase = LaunchAsAdminPhase::Requesting;
            }
            Err(ElevatedRestartError::Cancelled) => {
                self.phase = LaunchAsAdminPhase::Declined;
                self.notice = Some(Notice::warning(
                    "已取消管理员权限请求：本次仍以普通权限运行，不会自动重试；重新启动启动器或点击“以管理员身份重启”可重试。",
                ));
            }
            Err(ElevatedRestartError::Unsupported) => {
                self.phase = LaunchAsAdminPhase::Failed;
                self.notice = Some(Notice::warning(
                    "当前运行方式不支持以管理员身份启动，设置已保存但不会生效。",
                ));
            }
            Err(ElevatedRestartError::Failed(error)) => {
                log::warn!("以管理员身份重启启动器失败：{error}");
                self.phase = LaunchAsAdminPhase::Failed;
                self.notice = Some(danger(format!(
                    "无法以管理员身份重启启动器：{error}。本次仍以普通权限运行。"
                )));
            }
        }
    }
}

/// UI state of the advanced options card, kept across page and tab changes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct AdvancedState {
    expanded: bool,
    message: Option<Notice>,
    confirming_reset: bool,
}

impl AdvancedState {
    fn new() -> Self {
        Self {
            expanded: false,
            message: None,
            confirming_reset: false,
        }
    }

    fn toggle_expanded(&mut self) {
        self.expanded = !self.expanded;
    }

    fn set_message(&mut self, message: Notice) {
        self.message = Some(message);
    }

    fn begin_reset_confirmation(&mut self) {
        if !self.confirming_reset {
            self.confirming_reset = true;
        }
    }

    fn cancel_reset_confirmation(&mut self) {
        if self.confirming_reset {
            self.confirming_reset = false;
        }
    }

    fn close_reset_confirmation(&mut self) {
        self.confirming_reset = false;
    }
}

/// Owns general application preferences and the settings page's general-tab state.
#[derive(Clone, Copy)]
pub(in crate::launcher) struct PreferencesController {
    store: SettingsStore,
    data_message: Signal<Option<Notice>>,
    window_width_draft: Signal<String>,
    window_height_draft: Signal<String>,
    window_message: Signal<Option<Notice>>,
    export_busy: Signal<bool>,
    advanced: Signal<AdvancedState>,
    reset_handle: Signal<Option<FocusHandle>>,
    launch_as_admin: Signal<LaunchAsAdminState>,
}

impl PreferencesController {
    pub(super) fn new(store: SettingsStore) -> Self {
        let window = store.settings().window_size();
        let controller = Self {
            store,
            data_message: signal(None),
            window_width_draft: signal(window.width.to_string()),
            window_height_draft: signal(window.height.to_string()),
            window_message: signal(None),
            export_busy: signal(false),
            advanced: signal(AdvancedState::new()),
            reset_handle: signal(None),
            launch_as_admin: signal(LaunchAsAdminState::new()),
        };
        Self::apply_scheme(controller.store.theme_preference());
        controller
    }

    fn color_scheme(theme: ThemePreference) -> Appearance {
        match theme {
            ThemePreference::System => Appearance::System,
            ThemePreference::Light => Appearance::Light,
            ThemePreference::Dark => Appearance::Dark,
        }
    }

    fn apply_scheme(theme: ThemePreference) {
        set_color_scheme(Self::color_scheme(theme));
    }

    pub(in crate::launcher) fn theme_preference(self) -> ThemePreference {
        self.store.theme_preference()
    }

    pub(in crate::launcher) fn set_theme(self, theme: ThemePreference) {
        if self
            .store
            .update(|settings| settings.appearance.theme = theme)
        {
            Self::apply_scheme(theme);
        }
    }

    pub(in crate::launcher) fn is_dark() -> bool {
        dark()
    }

    pub(in crate::launcher) fn toggle_dark(self) {
        self.set_theme(if Self::is_dark() {
            ThemePreference::Light
        } else {
            ThemePreference::Dark
        });
    }

    pub(in crate::launcher) fn is_collapsed(self) -> bool {
        self.store.sidebar_collapsed()
    }

    pub(in crate::launcher) fn set_sidebar_collapsed(self, collapsed: bool) {
        self.store
            .update(|settings| settings.appearance.sidebar_collapsed = collapsed);
    }

    pub(in crate::launcher) fn toggle_sidebar(self) {
        genshin_go_ui::motion::animate_layout_once();
        self.set_sidebar_collapsed(!self.is_collapsed());
    }

    pub(in crate::launcher) fn sidebar_width(self) -> f32 {
        if self.is_collapsed() {
            SIDEBAR_COLLAPSED_WIDTH
        } else {
            SIDEBAR_EXPANDED_WIDTH
        }
    }

    pub(in crate::launcher) fn content_width(self) -> f32 {
        (window().width.0 - self.sidebar_width() - 1.0).max(0.0)
    }

    pub(in crate::launcher) fn effective_content_width(self, max_width: f32) -> f32 {
        self.content_width().min(max_width)
    }

    pub(in crate::launcher) fn narrow_content(self) -> bool {
        self.content_width() < NARROW_CONTENT_WIDTH
    }

    pub(in crate::launcher) fn overview_columns(self) -> u16 {
        match self.content_width() {
            width if width < OVERVIEW_ONE_COLUMN_WIDTH => 1,
            width if width < OVERVIEW_TWO_COLUMN_WIDTH => 2,
            _ => 4,
        }
    }

    pub(in crate::launcher) fn wish_overview_columns(self) -> u16 {
        if self.narrow_content() {
            1
        } else {
            self.overview_columns()
        }
    }

    pub(in crate::launcher) fn tight_content(self) -> bool {
        self.content_width() < TIGHT_CONTENT_WIDTH
    }

    pub(super) fn notice(self) -> Option<Notice> {
        self.store.notice()
    }

    pub(super) fn close_behavior(self) -> OnCloseBehavior {
        self.store.settings().startup.on_close
    }

    pub(super) fn set_close_behavior(self, behavior: OnCloseBehavior) -> bool {
        self.store
            .update(|settings| settings.startup.on_close = behavior)
    }

    pub(super) fn window_size(self) -> WindowSettings {
        self.store.settings().window_size()
    }

    pub(super) fn window_width_draft(self) -> Signal<String> {
        self.window_width_draft
    }

    pub(super) fn window_height_draft(self) -> Signal<String> {
        self.window_height_draft
    }

    pub(super) fn window_size_message(self) -> Signal<Option<Notice>> {
        self.window_message
    }

    pub(super) fn set_window_size(self, window: WindowSettings) -> bool {
        let window = window.clamped();
        self.store.update(|settings| settings.window = window)
    }

    pub(super) fn log_level(self) -> LogLevel {
        self.store.settings().logging.level
    }

    pub(super) fn set_log_level(self, level: LogLevel) -> bool {
        persist_log_level(
            level,
            |level| self.store.update(|settings| settings.logging.level = level),
            crate::logging::set_level,
        )
    }

    pub(super) fn launch_as_admin_enabled(self) -> bool {
        self.store.settings().startup.launch_as_admin
    }

    pub(super) fn launch_as_admin_phase(self) -> LaunchAsAdminPhase {
        self.launch_as_admin.get().phase
    }

    pub(super) fn launch_as_admin_notice(self) -> Option<Notice> {
        self.launch_as_admin.get().notice
    }

    pub(super) fn launch_as_admin_busy(self) -> bool {
        self.launch_as_admin.get().phase == LaunchAsAdminPhase::Requesting
    }

    pub(super) fn launch_as_admin_status_text(self, host: Option<&dyn DesktopHost>) -> String {
        let status = host.map_or(ElevationStatus::Unsupported, DesktopHost::elevation_status);
        match (status, self.launch_as_admin_phase()) {
            (ElevationStatus::Unsupported, _) => {
                "当前运行方式不支持以管理员身份启动（仅 Windows 桌面版可用）。".to_owned()
            }
            (ElevationStatus::Elevated, _) => "当前已以管理员身份运行，无需再次提权。".to_owned(),
            (ElevationStatus::Standard, LaunchAsAdminPhase::SuppressedAtLogin) => {
                "本次由开机自启启动，保持普通权限；手动启动或点击“以管理员身份重启”可提权。"
                    .to_owned()
            }
            (ElevationStatus::Standard, LaunchAsAdminPhase::Requesting) => {
                "正在请求管理员身份…".to_owned()
            }
            (ElevationStatus::Standard, LaunchAsAdminPhase::Declined) => {
                "当前为普通权限运行（本次管理员请求已取消）。".to_owned()
            }
            (ElevationStatus::Standard, _) => {
                "当前为普通权限运行；开启后启动器会通过 Windows UAC 提权重启自身。".to_owned()
            }
        }
    }

    /// Persists the switch and applies it immediately when enabling.
    pub(super) fn set_launch_as_admin(self, enabled: bool, host: Option<&dyn DesktopHost>) -> bool {
        if !self.store.update(|settings| {
            settings.startup.launch_as_admin = enabled;
        }) {
            return false;
        }
        if enabled {
            self.attempt_launch_as_admin(host, false);
        } else {
            self.modify_launch_as_admin(|state| {
                state.phase = LaunchAsAdminPhase::Idle;
                state.notice = Some(Notice::info(
                    "已关闭以管理员身份启动，下次启动不会自动请求管理员权限。",
                ));
            });
        }
        true
    }

    /// Explicitly retries the elevated restart after a decline or failure.
    pub(super) fn retry_launch_as_admin(self, host: Option<&dyn DesktopHost>) {
        if !self.launch_as_admin_enabled() {
            return;
        }
        self.attempt_launch_as_admin(host, false);
    }

    /// Checks the startup preference once and elevates automatically if due.
    pub(super) fn evaluate_startup_launch(self, host: Option<&dyn DesktopHost>) {
        let Some(mut state) = self.launch_as_admin.try_get() else {
            return;
        };
        if state.startup_checked {
            return;
        }
        state.startup_checked = true;
        let _ = self.launch_as_admin.try_set(state);
        if self.store.launch_as_admin() {
            self.attempt_launch_as_admin(host, true);
        }
    }

    /// Schedules the one-time startup evaluation after the window mounts.
    pub(in crate::launcher) fn mount_startup_launch(
        self,
        host: Option<std::rc::Rc<dyn DesktopHost>>,
    ) {
        effect(move || {
            let controller = self;
            let target = host.clone();
            spawn(async move {
                controller.evaluate_startup_launch(target.as_deref());
            });
        });
    }

    fn attempt_launch_as_admin(self, host: Option<&dyn DesktopHost>, startup: bool) {
        let status = host.map_or(ElevationStatus::Unsupported, DesktopHost::elevation_status);
        let block = host.and_then(DesktopHost::startup_elevation_block);
        let should_request = {
            let Some(mut state) = self.launch_as_admin.try_get() else {
                return;
            };
            let request = state.plan_launch(status, block, startup);
            let _ = self.launch_as_admin.try_set(state);
            request
        };
        if !should_request {
            return;
        }
        let result = match host {
            Some(host) => host.restart_elevated(),
            None => Err(ElevatedRestartError::Unsupported),
        };
        let Some(mut state) = self.launch_as_admin.try_get() else {
            return;
        };
        state.apply_launch_result(&result);
        let _ = self.launch_as_admin.try_set(state);
    }

    fn modify_launch_as_admin(self, change: impl FnOnce(&mut LaunchAsAdminState)) {
        let Some(mut state) = self.launch_as_admin.try_get() else {
            return;
        };
        change(&mut state);
        let _ = self.launch_as_admin.try_set(state);
    }

    #[cfg(not(target_os = "windows"))]
    pub(super) fn app_auto_check(self) -> bool {
        self.store.settings().updates.app.auto_check
    }

    pub(super) fn data_dir(self) -> Option<PathBuf> {
        self.store.data_dir()
    }

    pub(super) fn logs_dir(self) -> Option<PathBuf> {
        self.data_dir().map(|directory| directory.join("logs"))
    }

    pub(super) fn database_size_text(self) -> String {
        self.data_dir().as_deref().map_or_else(
            || "不可用".to_owned(),
            |directory| format_database_size(database_bytes(directory)),
        )
    }

    pub(super) fn data_message_signal(self) -> Signal<Option<Notice>> {
        self.data_message
    }

    pub(super) fn is_export_busy(self) -> bool {
        self.export_busy.get()
    }

    fn data_snapshot(self) -> DataPanelState {
        DataPanelState {
            message: self.data_message.get_untracked(),
            export_busy: self.export_busy.get_untracked(),
        }
    }

    fn write_data(self, state: DataPanelState) {
        let _ = self.data_message.try_set(state.message);
        let _ = self.export_busy.try_set(state.export_busy);
    }

    pub(super) fn open_data_directory(self, desktop: Option<&dyn DesktopHost>) {
        let opener = desktop.map(DesktopOpener);
        let message = open_data_directory_result(opener.as_ref(), self.data_dir().as_deref());
        let _ = self.data_message.try_set(Some(message));
    }

    pub(super) fn open_log_directory_in_data(self, desktop: Option<&dyn DesktopHost>) {
        let opener = desktop.map(DesktopOpener);
        let message = open_log_directory_result(opener.as_ref(), self.logs_dir().as_deref());
        let _ = self.data_message.try_set(Some(message));
    }

    pub(super) fn open_log_directory_in_advanced(self, desktop: Option<&dyn DesktopHost>) {
        let opener = desktop.map(DesktopOpener);
        let message = open_log_directory_result(opener.as_ref(), self.logs_dir().as_deref());
        self.modify_advanced(|state| state.set_message(message));
    }

    pub(super) fn export_diagnostics(self, encyclopedia_version: Option<String>) {
        let mut state = self.data_snapshot();
        let Some(app_data) = self.data_dir() else {
            let _ = state.begin_export(None);
            self.write_data(state);
            return;
        };
        if state.begin_export(self.data_dir().as_deref()) != ExportStart::Started {
            self.write_data(state);
            return;
        }
        self.write_data(state);
        let request = DiagnosticsRequest {
            app_data,
            app_version: crate::app_version::version(),
            system: crate::native_environment::system_description(),
            encyclopedia_version,
        };
        let controller = self;
        spawn(async move {
            let picked = pick_save_path(
                SaveDialog::new()
                    .title("保存诊断包")
                    .file_name(diagnostics::suggested_archive_name())
                    .filter(FileFilter::new("ZIP 压缩包", ["zip"])),
            )
            .await;
            let outcome = match picked {
                Ok(Some(path)) => match diagnostics::export_async(request, path).await {
                    Ok(saved) => ExportOutcome::Saved(saved),
                    Err(error) => {
                        log::warn!("导出诊断包失败：{error}");
                        ExportOutcome::ExportFailed
                    }
                },
                Ok(None) => ExportOutcome::Cancelled,
                Err(error) => {
                    log::warn!("选择诊断包保存位置失败：{error}");
                    ExportOutcome::SavePathFailed
                }
            };
            let mut state = controller.data_snapshot();
            state.finish_export(&outcome);
            controller.write_data(state);
        });
    }

    pub(super) fn advanced_expanded(self) -> bool {
        self.advanced.get().expanded
    }

    pub(super) fn toggle_advanced(self) {
        self.modify_advanced(AdvancedState::toggle_expanded);
    }

    pub(super) fn advanced_message(self) -> String {
        self.advanced
            .get()
            .message
            .as_ref()
            .map_or_else(String::new, |notice| notice.message().to_owned())
    }

    pub(super) fn advanced_notice(self) -> Option<Notice> {
        self.advanced.get().message.clone()
    }

    pub(super) fn confirming_reset_update(self) -> bool {
        self.advanced.get().confirming_reset
    }

    pub(super) fn request_reset_update(self) {
        self.modify_advanced(AdvancedState::begin_reset_confirmation);
    }

    pub(super) fn cancel_reset_update(self) {
        self.modify_advanced(AdvancedState::cancel_reset_confirmation);
    }

    pub(super) fn confirm_reset_update(self) {
        let directory = self.store.data_dir();
        let message = reset_update_state_message(directory.as_deref());
        self.modify_advanced(|state| {
            state.close_reset_confirmation();
            state.set_message(message);
        });
    }

    pub(super) fn set_advanced_reset_handle(self, handle: Option<FocusHandle>) {
        let _ = self.reset_handle.try_set(handle);
    }

    pub(super) fn advanced_reset_restore_target(self) -> Option<FocusHandle> {
        self.reset_handle.get_untracked()
    }

    fn modify_advanced(self, change: impl FnOnce(&mut AdvancedState)) {
        let Some(mut state) = self.advanced.try_get() else {
            return;
        };
        change(&mut state);
        let _ = self.advanced.try_set(state);
    }
}

fn persist_log_level(
    level: LogLevel,
    persist: impl FnOnce(LogLevel) -> bool,
    apply: impl FnOnce(LogLevel),
) -> bool {
    let saved = persist(level);
    if saved {
        apply(level);
    }
    saved
}

/// Parses the two custom width/height fields and clamps them to the supported
/// range. `Ok((size, clamped))` keeps whether the input needed adjustment so
/// the Settings notice can explain what was saved.
pub(super) fn parse_window_size_input(
    width: &str,
    height: &str,
) -> Result<(WindowSettings, bool), &'static str> {
    let width = width
        .trim()
        .parse::<u32>()
        .map_err(|_| "窗口宽度需为正整数像素")?;
    let height = height
        .trim()
        .parse::<u32>()
        .map_err(|_| "窗口高度需为正整数像素")?;
    let requested = WindowSettings { width, height };
    let clamped = requested.clamped();
    Ok((clamped, clamped != requested))
}

fn open_data_directory_result<O: DirectoryOpener>(
    opener: Option<&O>,
    directory: Option<&Path>,
) -> Notice {
    let result = match (opener, directory) {
        (Some(opener), Some(directory)) => opener.open_directory(directory),
        (None, _) => Err("当前环境不支持打开数据目录".into()),
        (_, None) => Err("无法确定本机数据目录".into()),
    };
    match result {
        Ok(()) => Notice::success("已在文件管理器中打开数据目录"),
        Err(error) => {
            log::warn!("打开数据目录失败：{error}");
            Notice::danger("无法打开数据目录，请检查系统权限后重试。")
        }
    }
}

fn open_log_directory_result<O: DirectoryOpener>(
    opener: Option<&O>,
    logs: Option<&Path>,
) -> Notice {
    if let Some(logs) = logs
        && let Err(error) = fs::create_dir_all(logs)
    {
        log::warn!("创建日志目录失败：{error}");
        return Notice::danger("无法创建日志目录，请检查系统权限后重试。");
    }
    let result = match (opener, logs) {
        (Some(opener), Some(logs)) => opener.open_directory(logs),
        (None, _) => Err("当前环境不支持打开日志文件夹".into()),
        (_, None) => Err("无法确定本机日志目录".into()),
    };
    match result {
        Ok(()) => Notice::success("已在文件管理器中打开日志文件夹"),
        Err(error) => {
            log::warn!("打开日志文件夹失败：{error}");
            Notice::danger("无法打开日志文件夹，请检查系统权限后重试。")
        }
    }
}

fn reset_update_state_message(directory: Option<&Path>) -> Notice {
    let Some(directory) = directory else {
        return Notice::danger("无法确定本机数据目录");
    };
    reset_update_state_result(diagnostics::reset_update_state(directory))
}

fn reset_update_state_result(result: Result<ResetOutcome, String>) -> Notice {
    match result {
        Ok(outcome) if outcome.removed => Notice::success(format!(
            "已重置更新状态，保留 {} 个已下载安装包；重启启动器后生效。",
            outcome.archives
        )),
        Ok(outcome) => Notice::info(format!(
            "没有可重置的更新状态，已保留 {} 个已下载安装包。",
            outcome.archives
        )),
        Err(error) => danger(error),
    }
}

fn database_bytes(directory: &Path) -> u64 {
    [
        "launcher.sqlite3",
        "launcher.sqlite3-wal",
        "launcher.sqlite3-shm",
    ]
    .iter()
    .filter_map(|name| fs::metadata(directory.join(name)).ok())
    .map(|metadata| metadata.len())
    .sum()
}

fn format_database_size(bytes: u64) -> String {
    const KILOBYTE: u64 = 1024;
    const MEGABYTE: u64 = 1024 * 1024;
    if bytes >= MEGABYTE {
        super::format_megabytes(bytes)
    } else if bytes >= KILOBYTE {
        format!("{} KB", bytes / KILOBYTE)
    } else {
        format!("{bytes} B")
    }
}

pub(super) fn log_level_label(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Error => "错误",
        LogLevel::Warn => "警告",
        LogLevel::Info => "信息",
        LogLevel::Debug => "调试",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeOpener {
        result: Result<(), String>,
        opened: std::cell::RefCell<Vec<PathBuf>>,
    }

    impl FakeOpener {
        fn ok() -> Self {
            Self {
                result: Ok(()),
                opened: std::cell::RefCell::new(Vec::new()),
            }
        }

        fn failing(message: &str) -> Self {
            Self {
                result: Err(message.to_owned()),
                opened: std::cell::RefCell::new(Vec::new()),
            }
        }
    }

    impl DirectoryOpener for FakeOpener {
        fn open_directory(&self, directory: &Path) -> Result<(), String> {
            self.opened.borrow_mut().push(directory.to_path_buf());
            self.result.clone()
        }
    }

    #[test]
    fn log_level_side_effect_only_runs_after_a_successful_save() {
        let applied = std::cell::Cell::new(None);
        let saved = persist_log_level(LogLevel::Debug, |_| false, |level| applied.set(Some(level)));
        assert!(!saved);
        assert_eq!(applied.get(), None);

        let saved = persist_log_level(
            LogLevel::Warn,
            |level| level == LogLevel::Warn,
            |level| applied.set(Some(level)),
        );
        assert!(saved);
        assert_eq!(applied.get(), Some(LogLevel::Warn));
    }

    #[test]
    fn window_size_input_parses_and_clamps_to_supported_bounds() {
        assert_eq!(
            parse_window_size_input(" 1280 ", " 800 "),
            Ok((
                WindowSettings {
                    width: 1280,
                    height: 800,
                },
                false,
            ))
        );
        assert_eq!(
            parse_window_size_input("100", "80"),
            Ok((
                WindowSettings {
                    width: 760,
                    height: 600,
                },
                true,
            ))
        );
        assert_eq!(
            parse_window_size_input("999999", "999999"),
            Ok((
                WindowSettings {
                    width: 16384,
                    height: 16384,
                },
                true,
            ))
        );
        assert!(parse_window_size_input("", "600").is_err());
        assert!(parse_window_size_input("1920", "abc").is_err());
        assert!(parse_window_size_input("-1920", "1080").is_err());
        assert!(parse_window_size_input("1920.5", "1080").is_err());
    }

    #[test]
    fn launch_as_admin_elevated_and_unsupported_statuses_never_request_restart() {
        let mut state = LaunchAsAdminState::new();
        assert!(!state.plan_launch(ElevationStatus::Elevated, None, false));
        assert_eq!(state.phase, LaunchAsAdminPhase::Elevated);
        assert!(
            notice_text(state.notice.as_ref()).contains("无需重复提权"),
            "{:?}",
            state.notice
        );

        let mut state = LaunchAsAdminState::new();
        assert!(!state.plan_launch(ElevationStatus::Unsupported, None, true));
        assert_eq!(state.phase, LaunchAsAdminPhase::Failed);
        assert!(notice_text(state.notice.as_ref()).contains("不支持以管理员身份启动"));
    }

    #[test]
    fn launch_as_admin_startup_blocks_login_and_handoff_loops() {
        let mut login = LaunchAsAdminState::new();
        assert!(!login.plan_launch(
            ElevationStatus::Standard,
            Some(StartupElevationBlock::LaunchedAtLogin),
            true,
        ));
        assert_eq!(login.phase, LaunchAsAdminPhase::SuppressedAtLogin);
        assert!(notice_text(login.notice.as_ref()).contains("开机自启启动"));
        assert!(notice_text(login.notice.as_ref()).contains("不会在登录时弹出 UAC"));

        let mut handoff = LaunchAsAdminState::new();
        assert!(!handoff.plan_launch(
            ElevationStatus::Standard,
            Some(StartupElevationBlock::HandoffLoopGuard),
            true,
        ));
        assert_eq!(handoff.phase, LaunchAsAdminPhase::Failed);
        assert!(notice_text(handoff.notice.as_ref()).contains("已停止自动重试"));
    }

    #[test]
    fn launch_as_admin_standard_request_is_single_flight_and_retryable() {
        let mut state = LaunchAsAdminState::new();
        assert!(state.plan_launch(ElevationStatus::Standard, None, true));
        assert_eq!(state.phase, LaunchAsAdminPhase::Requesting);
        assert!(notice_text(state.notice.as_ref()).contains("正在请求以管理员身份重启启动器"));
        assert!(!state.plan_launch(ElevationStatus::Standard, None, false));

        state.apply_launch_result(&Ok(()));
        assert_eq!(state.phase, LaunchAsAdminPhase::Requesting);

        state.apply_launch_result(&Err(ElevatedRestartError::Cancelled));
        assert_eq!(state.phase, LaunchAsAdminPhase::Declined);
        let declined = notice_text(state.notice.as_ref()).to_owned();
        assert!(declined.contains("已取消管理员权限请求"), "{declined}");
        assert!(declined.contains("普通权限运行"), "{declined}");
        assert!(declined.contains("不会自动重试"), "{declined}");
        assert!(declined.contains("以管理员身份重启"), "{declined}");

        // Only an explicit action may retry after a decline.
        assert!(state.plan_launch(ElevationStatus::Standard, None, false));
        state.apply_launch_result(&Err(ElevatedRestartError::Failed("系统拒绝".into())));
        assert_eq!(state.phase, LaunchAsAdminPhase::Failed);
        assert!(
            notice_text(state.notice.as_ref()).contains("无法以管理员身份重启启动器：系统拒绝"),
            "{:?}",
            state.notice
        );
        assert!(notice_text(state.notice.as_ref()).contains("本次仍以普通权限运行"));
    }

    #[test]
    fn theme_preferences_map_to_host_color_schemes() {
        assert!(matches!(
            PreferencesController::color_scheme(ThemePreference::System),
            Appearance::System
        ));
        assert!(matches!(
            PreferencesController::color_scheme(ThemePreference::Light),
            Appearance::Light
        ));
        assert!(matches!(
            PreferencesController::color_scheme(ThemePreference::Dark),
            Appearance::Dark
        ));
    }

    #[test]
    fn open_data_directory_reports_success_unsupported_and_missing_directory() {
        let opener = FakeOpener::ok();
        let directory = Path::new("C:/data");
        assert_eq!(
            open_data_directory_result(Some(&opener), Some(directory)),
            Notice::success("已在文件管理器中打开数据目录")
        );
        assert_eq!(opener.opened.borrow().as_slice(), [directory.to_path_buf()]);

        let none: Option<&FakeOpener> = None;
        assert_eq!(
            open_data_directory_result(none, Some(directory)),
            Notice::danger("无法打开数据目录，请检查系统权限后重试。")
        );
        let failing = FakeOpener::failing("denied");
        assert_eq!(
            open_data_directory_result(Some(&failing), Some(directory)),
            Notice::danger("无法打开数据目录，请检查系统权限后重试。")
        );
        assert_eq!(
            open_data_directory_result(Some(&opener), None),
            Notice::danger("无法打开数据目录，请检查系统权限后重试。")
        );
    }

    #[test]
    fn open_log_directory_reports_success_missing_and_creation_failure() {
        let opener = FakeOpener::ok();
        let logs = std::env::temp_dir().join(format!(
            "genshin-go-settings-log-open-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&logs);
        assert_eq!(
            open_log_directory_result(Some(&opener), Some(&logs)),
            Notice::success("已在文件管理器中打开日志文件夹")
        );
        assert_eq!(opener.opened.borrow().len(), 1);
        assert_eq!(opener.opened.borrow()[0], logs);

        let blocking = std::env::temp_dir().join(format!(
            "genshin-go-settings-log-block-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&blocking);
        if let Err(error) = fs::write(&blocking, b"file") {
            panic!("create blocking file: {error}");
        }
        let blocked_logs = blocking.join("logs");
        assert_eq!(
            open_log_directory_result(Some(&opener), Some(&blocked_logs)),
            Notice::danger("无法创建日志目录，请检查系统权限后重试。")
        );
        let _ = fs::remove_file(&blocking);
        let _ = fs::remove_dir_all(&logs);

        let none: Option<&FakeOpener> = None;
        assert_eq!(
            open_log_directory_result(none, Some(Path::new("C:/logs"))),
            Notice::danger("无法打开日志文件夹，请检查系统权限后重试。")
        );
        let failing = FakeOpener::failing("denied");
        assert_eq!(
            open_log_directory_result(Some(&failing), Some(Path::new("C:/logs"))),
            Notice::danger("无法打开日志文件夹，请检查系统权限后重试。")
        );
    }

    fn notice_text(message: Option<&Notice>) -> &str {
        message.map_or("", Notice::message)
    }

    #[test]
    fn export_flow_guards_reentry_and_maps_every_outcome() {
        let mut state = DataPanelState::default();
        assert_eq!(state.begin_export(None), ExportStart::MissingDirectory);
        assert_eq!(state.message, Some(Notice::danger("无法确定本机数据目录")));
        assert!(!state.export_busy);

        let directory = Path::new("C:/data");
        assert_eq!(state.begin_export(Some(directory)), ExportStart::Started);
        assert!(state.export_busy);
        assert_eq!(state.message, Some(Notice::info("正在准备诊断包…")));
        assert_eq!(state.begin_export(Some(directory)), ExportStart::Busy);

        let saved = PathBuf::from("C:/out/diagnostics.zip");
        state.finish_export(&ExportOutcome::Saved(saved));
        assert!(!state.export_busy);
        assert!(
            notice_text(state.message.as_ref()).contains("诊断包已保存到 C:/out/diagnostics.zip")
        );
        assert!(notice_text(state.message.as_ref()).contains("仅保存在本机"));

        state.finish_export(&ExportOutcome::Cancelled);
        assert_eq!(state.message, Some(Notice::info("已取消导出诊断包")));
        state.finish_export(&ExportOutcome::SavePathFailed);
        assert_eq!(
            state.message,
            Some(Notice::danger("无法选择保存位置，请稍后重试。"))
        );
        state.finish_export(&ExportOutcome::ExportFailed);
        assert_eq!(
            state.message,
            Some(Notice::danger("无法导出诊断包，请检查保存位置后重试。"))
        );
    }

    #[test]
    fn advanced_reset_confirmation_and_messages_follow_the_dialog_flow() {
        let mut state = AdvancedState::new();
        assert_eq!(state.message, None);
        state.toggle_expanded();
        assert!(state.expanded);
        state.toggle_expanded();
        assert!(!state.expanded);

        state.begin_reset_confirmation();
        assert!(state.confirming_reset);
        state.begin_reset_confirmation();
        assert!(state.confirming_reset);
        state.cancel_reset_confirmation();
        assert!(!state.confirming_reset);

        state.begin_reset_confirmation();
        state.close_reset_confirmation();
        assert!(!state.confirming_reset);
        state.set_message(Notice::success("已重置"));
        assert_eq!(state.message, Some(Notice::success("已重置")));
    }

    #[test]
    fn reset_update_state_copy_reports_removed_kept_and_errors() {
        assert_eq!(
            reset_update_state_result(Ok(ResetOutcome {
                removed: true,
                archives: 2,
            })),
            Notice::success("已重置更新状态，保留 2 个已下载安装包；重启启动器后生效。")
        );
        assert_eq!(
            reset_update_state_result(Ok(ResetOutcome {
                removed: false,
                archives: 1,
            })),
            Notice::info("没有可重置的更新状态，已保留 1 个已下载安装包。")
        );
        assert_eq!(
            reset_update_state_result(Err("无法重置更新状态：权限不足".into())),
            danger("无法重置更新状态：权限不足")
        );
        assert_eq!(
            reset_update_state_message(None),
            Notice::danger("无法确定本机数据目录")
        );
    }

    #[test]
    fn database_size_copy_uses_compact_units() {
        assert_eq!(format_database_size(512), "512 B");
        assert_eq!(format_database_size(2048), "2 KB");
        assert_eq!(format_database_size(3 * 1024 * 1024), "3.0 MB");
        assert_eq!(format_database_size(20 * 1024 * 1024), "20 MB");
        assert_eq!(log_level_label(LogLevel::Error), "错误");
        assert_eq!(log_level_label(LogLevel::Warn), "警告");
        assert_eq!(log_level_label(LogLevel::Info), "信息");
        assert_eq!(log_level_label(LogLevel::Debug), "调试");
    }
}
