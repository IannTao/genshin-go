use super::{DesktopHost, LibraryServices, LoginItemState, WorkbenchAppearance};
use crate::diagnostics::{self, DiagnosticsRequest};
use crate::error_text::{
    banner_for_text, banner_for_text_with_id, local_db, status_banner, status_banner_with_id,
};
use crate::local_db::AppDataDir;
#[cfg(target_os = "windows")]
use crate::{
    app_update::{AppUpdateService, InstallOutcome, UpdatePhase, UpdateState},
    encyclopedia::{Encyclopedia, RefreshOutcome, Source, Status},
    image_cache::{CacheLimit, ImageCache},
};
#[cfg(target_os = "windows")]
use genshin_go_core::settings::UpdateChannel;
use genshin_go_core::settings::{
    AppUpdateSettings, LauncherSettings, LogLevel, OnCloseBehavior, ThemePreference, load_at,
    save_at,
};
use genshin_go_ui::components::{
    BadgeTone, ConfirmDialogProps, action_button_with, alert_banner_with_id, card_surface,
    confirm_dialog, focusable_button, hairline, pill_badge_with_text_id, segment_button,
    segmented_control, toggle_switch,
};
use genshin_go_ui::keyboard::FocusHandle;
use genshin_go_ui::tokens::{
    ACCENT, BORDER, CARD, CONTROL, INK, MUTED_INK, PRIMARY_BG, PRIMARY_INK, Tone,
};
use genshin_go_ui::typography::{body_text, card_heading, control_text, meta_text, muted_text};
use nsh_base::progress;
use nsh_core::element::desktop::current_window;
#[cfg(target_os = "windows")]
use nsh_core::element::desktop::quit;
use nsh_core::element::pick_save_path;
use nsh_core::file_dialog::{FileFilter, SaveDialog};
use nsh_core::prelude::*;
use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

#[cfg(target_os = "windows")]
const CACHE_LIMIT_OPTIONS: [(CacheLimit, &str, &str); 4] = [
    (CacheLimit::Mb128, "image-cache-limit-128", "128 MB"),
    (CacheLimit::Mb256, "image-cache-limit-256", "256 MB"),
    (CacheLimit::Mb512, "image-cache-limit-512", "512 MB"),
    (CacheLimit::Mb1024, "image-cache-limit-1024", "1 GB"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Updates,
    Library,
    About,
}

/// Copyable handle to the shared preferences signal and their persistence path.
#[derive(Clone, Copy)]
pub(super) struct SettingsStore {
    settings: Signal<LauncherSettings>,
    path: Signal<Option<PathBuf>>,
    data_dir: Signal<Option<PathBuf>>,
    load_notice: Signal<Option<String>>,
    load_is_error: bool,
    save_error: Signal<Option<String>>,
    read_only: bool,
}

impl SettingsStore {
    pub(super) fn settings(self) -> LauncherSettings {
        self.settings.get()
    }

    pub(super) fn theme_preference(self) -> ThemePreference {
        self.settings.get().appearance.theme
    }

    /// Reads the application-update preferences without subscribing the caller
    /// to settings changes; startup wiring must not re-render the whole shell.
    #[cfg_attr(
        not(all(target_os = "windows", not(test))),
        expect(
            dead_code,
            reason = "startup update wiring only runs in the native Windows build"
        )
    )]
    pub(super) fn app_update(self) -> AppUpdateSettings {
        self.settings.get_untracked().updates.app
    }

    pub(super) fn sidebar_collapsed(self) -> bool {
        self.settings.get().appearance.sidebar_collapsed
    }

    pub(super) fn data_dir(self) -> Option<PathBuf> {
        self.data_dir.get_untracked()
    }

    pub(super) fn notice(self) -> Option<(Tone, String)> {
        if let Some(error) = self.save_error.get() {
            return Some((Tone::Danger, local_db(&error).to_owned()));
        }
        self.load_notice.get().map(|notice| {
            let tone = if self.load_is_error {
                Tone::Danger
            } else {
                Tone::Warning
            };
            (tone, local_db(&notice).to_owned())
        })
    }

    /// Applies a change to the in-memory settings and persists it.
    ///
    /// The signal is only updated after a successful write, so a failed save
    /// leaves the UI showing the value that is actually on disk.
    pub(super) fn update(self, change: impl FnOnce(&mut LauncherSettings)) -> bool {
        if self.read_only {
            self.save_error
                .try_set(Some("设置来自更新版本，请升级启动器后再修改。".into()));
            return false;
        }
        let Some(mut next) = self.settings.try_get() else {
            return false;
        };
        change(&mut next);
        let Some(path) = self.path.try_get().flatten() else {
            return self.settings.try_set(next);
        };
        match save_at(&path, &next) {
            Ok(()) => {
                let stored = self.settings.try_set(next);
                self.save_error.try_set(None);
                stored
            }
            Err(error) => {
                self.save_error
                    .try_set(Some(format!("设置未保存：{error}")));
                false
            }
        }
    }
}

/// Owns the shared runtime services needed by the Settings page.
#[derive(Clone)]
pub(super) struct SettingsRuntime {
    store: SettingsStore,
    advanced: AdvancedSettingsUi,
    #[cfg(target_os = "windows")]
    update: Option<UpdateRuntime>,
    #[cfg(target_os = "windows")]
    library: Option<LibraryRuntime>,
}

/// UI state that must survive page re-renders and tab switches.
#[derive(Clone, Copy)]
struct AdvancedSettingsUi {
    expanded: Signal<bool>,
    message: Signal<String>,
    confirming_reset: Signal<bool>,
    reset_handle: Signal<Option<FocusHandle>>,
}

/// Application-update state mirrored into the Settings page.
///
/// The service is the source of truth; the signal is refreshed by a light
/// background poll so download progress and helper results appear without the
/// UI duplicating any update logic.
#[cfg(target_os = "windows")]
#[derive(Clone)]
struct UpdateRuntime {
    service: AppUpdateService,
    state: Signal<UpdateState>,
    notes_expanded: Signal<bool>,
    confirming_beta: Signal<bool>,
    confirming_rollback: Signal<bool>,
    beta_handle: Rc<std::cell::Cell<Option<FocusHandle>>>,
    rollback_handle: Rc<std::cell::Cell<Option<FocusHandle>>>,
    message: Signal<String>,
}

#[cfg(target_os = "windows")]
impl UpdateRuntime {
    fn new(service: AppUpdateService) -> Self {
        let state = signal(service.state());
        let polled = state;
        let polled_service = service.clone();
        spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                let Some(current) = polled.try_get() else {
                    break;
                };
                let next = polled_service.state();
                if current != next && !polled.try_set(next) {
                    break;
                }
            }
        });
        Self {
            service,
            state,
            notes_expanded: signal(false),
            confirming_beta: signal(false),
            confirming_rollback: signal(false),
            beta_handle: Rc::new(std::cell::Cell::new(None)),
            rollback_handle: Rc::new(std::cell::Cell::new(None)),
            message: signal(String::new()),
        }
    }

    fn refresh(&self) {
        let _ = self.state.try_set(self.service.state());
    }

    fn check(&self, channel: UpdateChannel) {
        self.run_check(channel, false);
    }

    fn switch_channel(&self, channel: UpdateChannel) {
        self.run_check(channel, true);
    }

    fn run_check(&self, channel: UpdateChannel, after_switch: bool) {
        let update = self.clone();
        let _ = update.message.try_set(String::new());
        spawn(async move {
            let result = if after_switch {
                update.service.check_after_channel_switch(channel).await
            } else {
                update.service.check_now(channel).await
            };
            if let Err(error) = result {
                log::debug!("应用更新检查失败：{error}");
            }
            update.refresh();
        });
    }

    fn cancel(&self) {
        if !self.service.cancel() {
            let _ = self.message.try_set("当前没有正在进行的更新下载。".into());
        }
    }

    fn skip(&self, version: &str) {
        self.service.skip_version(version);
        self.refresh();
    }

    fn install(&self, quit_after_start: bool) {
        let update = self.clone();
        match update.service.install_downloaded() {
            Ok(InstallOutcome::Simulated) => {
                update.refresh();
                let _ = update.message.try_set("已模拟安装更新包。".into());
            }
            Ok(InstallOutcome::Started) => {
                update.refresh();
                let _ = update
                    .message
                    .try_set("正在退出并安装更新，重启后会运行新版本。".into());
                if quit_after_start {
                    quit();
                }
            }
            Err(error) => {
                update.refresh();
                let _ = update.message.try_set(friendly_update_failure(&error));
            }
        }
    }

    fn rollback(&self) {
        let update = self.clone();
        match update.service.rollback() {
            Ok(InstallOutcome::Simulated) => {
                update.refresh();
                let _ = update.message.try_set("已模拟回滚。".into());
            }
            Ok(InstallOutcome::Started) => {
                update.refresh();
                let _ = update
                    .message
                    .try_set("正在退出并回滚，重启后会运行旧版本。".into());
                quit();
            }
            Err(error) => {
                update.refresh();
                let _ = update.message.try_set(friendly_update_failure(&error));
            }
        }
    }
}

impl SettingsRuntime {
    pub(super) fn new(
        app_data: &Result<AppDataDir, String>,
        library: Option<LibraryServices>,
    ) -> Self {
        Self::build(app_data, library, true)
    }

    /// Keeps appearance preferences in memory, without reading or writing
    /// `settings.json`: layout tests exercise the UI, not persistence.
    #[cfg(test)]
    pub(super) fn in_memory(
        app_data: &Result<AppDataDir, String>,
        library: Option<LibraryServices>,
    ) -> Self {
        Self::build(app_data, library, false)
    }

    fn build(
        app_data: &Result<AppDataDir, String>,
        library: Option<LibraryServices>,
        persist: bool,
    ) -> Self {
        let (path, data_dir, settings, notice, read_only, load_is_error) = match app_data {
            Ok(directory) if persist => {
                let path = directory.settings_path();
                let loaded = load_at(&path);
                let notice = loaded.notice_message();
                (
                    Some(path),
                    Some(directory.root().to_path_buf()),
                    loaded.settings,
                    notice,
                    loaded.read_only,
                    false,
                )
            }
            Ok(directory) => (
                None,
                Some(directory.root().to_path_buf()),
                LauncherSettings::default(),
                None,
                false,
                false,
            ),
            Err(error) => {
                log::warn!("启动器数据目录不可用：{error}");
                (
                    None,
                    None,
                    LauncherSettings::default(),
                    Some(
                        "无法访问启动器数据目录，设置将不会保存；请检查系统权限后重试。".to_owned(),
                    ),
                    false,
                    true,
                )
            }
        };
        let store = SettingsStore {
            settings: signal(settings),
            path: signal(path),
            data_dir: signal(data_dir),
            load_notice: signal(notice),
            load_is_error,
            save_error: signal(None),
            read_only,
        };
        let advanced = AdvancedSettingsUi {
            expanded: signal(false),
            message: signal("暂无操作结果。".to_owned()),
            confirming_reset: signal(false),
            reset_handle: signal(None),
        };
        #[cfg(target_os = "windows")]
        {
            Self {
                store,
                advanced,
                update: None,
                library: library.map(LibraryRuntime::open),
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = library;
            Self { store, advanced }
        }
    }

    /// Attaches the application-update session opened by the shell.
    #[cfg(target_os = "windows")]
    pub(super) fn set_app_update(&mut self, service: Option<AppUpdateService>) {
        self.update = service.map(UpdateRuntime::new);
    }

    #[cfg(target_os = "windows")]
    fn update(&self) -> Option<UpdateRuntime> {
        self.update.clone()
    }

    pub(super) fn store(&self) -> SettingsStore {
        self.store
    }

    fn advanced(&self) -> AdvancedSettingsUi {
        self.advanced
    }

    /// Returns the loaded encyclopedia pack version for local diagnostics.
    pub(super) fn encyclopedia_version(&self) -> Option<String> {
        #[cfg(target_os = "windows")]
        {
            self.library.as_ref().and_then(|library| {
                library
                    .status
                    .get_untracked()
                    .map(|status| status.game_version)
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }

    #[cfg(all(target_os = "windows", not(test)))]
    pub(super) fn auto_refresh_if_needed(&self) {
        if let Some(library) = &self.library {
            library.auto_refresh(self.store.settings().updates.encyclopedia.auto_check);
        }
    }
}

#[cfg(all(target_os = "windows", not(test)))]
const ENCYCLOPEDIA_AUTO_REFRESH_ENV: &str = "GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH";

/// Resolves the startup check from the saved preference and the developer override.
///
/// The test/development environment variable wins when it is set; otherwise the
/// saved setting decides, and the settings default is already `true`.
#[cfg(any(target_os = "windows", test))]
fn resolve_auto_refresh(configured: bool, override_value: Option<&str>) -> bool {
    override_value.map_or(configured, |value| {
        !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "off" | "none" | "false" | "0"
        )
    })
}

#[cfg(target_os = "windows")]
#[derive(Clone)]
struct LibraryRuntime {
    encyclopedia: Result<Encyclopedia, String>,
    image_cache: ImageCache,
    status: Signal<Option<Status>>,
    refreshing: Signal<bool>,
    refresh_message: Signal<String>,
    used_bytes: Signal<u64>,
    limit: Signal<CacheLimit>,
    cache_message: Signal<String>,
    confirming_reset: Signal<bool>,
    reset_handle: Signal<Option<FocusHandle>>,
}

#[cfg(target_os = "windows")]
impl LibraryRuntime {
    fn open(services: LibraryServices) -> Self {
        let LibraryServices {
            encyclopedia,
            image_cache,
        } = services;
        let status = encyclopedia.as_ref().ok().map(Encyclopedia::status);
        let refresh_message = encyclopedia.as_ref().err().cloned().unwrap_or_default();
        let used_bytes = image_cache.used_bytes();
        let limit = image_cache.limit();
        Self {
            encyclopedia,
            image_cache,
            status: signal(status),
            refreshing: signal(false),
            refresh_message: signal(refresh_message),
            used_bytes: signal(used_bytes),
            limit: signal(limit),
            cache_message: signal(String::new()),
            confirming_reset: signal(false),
            reset_handle: signal(None),
        }
    }

    #[cfg(not(test))]
    fn auto_refresh(&self, configured: bool) {
        let override_value = std::env::var(ENCYCLOPEDIA_AUTO_REFRESH_ENV).ok();
        let enabled = resolve_auto_refresh(configured, override_value.as_deref());
        if enabled
            && self
                .encyclopedia
                .as_ref()
                .is_ok_and(Encyclopedia::needs_refresh)
        {
            self.refresh();
        }
    }

    fn refresh(&self) {
        let Ok(encyclopedia) = self.encyclopedia.clone() else {
            return;
        };
        if self.refreshing.get_untracked() {
            return;
        }
        self.refreshing.set(true);
        let status = self.status;
        let refreshing = self.refreshing;
        let message = self.refresh_message;
        spawn(async move {
            let outcome = encyclopedia.refresh().await;
            let next = encyclopedia.status();
            status.set(Some(next.clone()));
            refreshing.set(false);
            message.set(match outcome {
                RefreshOutcome::Updated => {
                    format!("资料包已更新到版本 {}", next.game_version)
                }
                RefreshOutcome::Failed(_) => String::new(),
                RefreshOutcome::LocalOverride => "当前使用自定义资料包，无需在线更新".into(),
                RefreshOutcome::Busy => "正在检查更新，请稍候".into(),
            });
        });
    }

    fn set_limit(&self, limit: CacheLimit) {
        match self.image_cache.set_limit(limit) {
            Ok(()) => {
                self.limit.set(self.image_cache.limit());
                self.used_bytes.set(self.image_cache.used_bytes());
                self.cache_message.set(String::new());
            }
            Err(error) => self.cache_message.set(error),
        }
    }

    fn clear_cache(&self) {
        match self.image_cache.clear() {
            Ok(()) => {
                self.used_bytes.set(self.image_cache.used_bytes());
                self.cache_message.set("已清理图片缓存".into());
            }
            Err(error) => self.cache_message.set(error),
        }
    }

    fn confirm_reset_encyclopedia(&self) {
        if !self.confirming_reset.get_untracked() {
            self.confirming_reset.set(true);
        }
    }

    fn cancel_reset_encyclopedia(&self) {
        if self.confirming_reset.get_untracked() {
            self.confirming_reset.set(false);
        }
    }

    fn perform_reset_encyclopedia(&self) {
        self.confirming_reset.set(false);
        self.reset_encyclopedia();
    }

    fn reset_encyclopedia(&self) {
        let result = match self.encyclopedia.as_ref() {
            Ok(encyclopedia) => encyclopedia.reset_cache(),
            Err(error) => Err(error.clone()),
        };
        match result {
            Ok(()) => {
                if let Ok(encyclopedia) = &self.encyclopedia {
                    self.status.set(Some(encyclopedia.status()));
                }
                self.refresh_message
                    .set("已重置资料包缓存，当前使用内置资料".into());
            }
            Err(error) => self
                .refresh_message
                .set(format!("重置资料包缓存失败：{error}")),
        }
    }
}

fn settings_card(title: &'static str, description: &'static str, controls: View) -> View {
    card_surface()
        .gap_2()
        .child(card_heading(title))
        .child(muted_text(description))
        .child(controls)
}

fn settings_tab(
    test_id: &'static str,
    indicator_id: &'static str,
    label: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    action: impl Fn() + 'static,
) -> View {
    let button = view()
        .test_id(test_id)
        .pt_2()
        .gap_2()
        .role(AccessibilityRole::Tab)
        .label(label)
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            ..Default::default()
        })
        .hover(|style| style.bg(CONTROL))
        .child(
            control_text(label)
                .px_3()
                .text_color(move || if selected() { INK } else { MUTED_INK })
                .style_when(selected, |style| style.font_weight(FontWeight::SEMIBOLD)),
        )
        .child(
            view()
                .test_id(indicator_id)
                .h(px(2.0))
                .w_full()
                .rounded(px(2.0))
                .bg(move || {
                    if selected() {
                        ACCENT
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                }),
        );
    genshin_go_ui::keyboard::register_button(button, Rc::new(action), None).0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoginItemView {
    Loading,
    Enabled,
    Disabled,
    Unavailable,
}

impl From<LoginItemState> for LoginItemView {
    fn from(state: LoginItemState) -> Self {
        match state {
            LoginItemState::Enabled => Self::Enabled,
            LoginItemState::Disabled => Self::Disabled,
            LoginItemState::Unavailable => Self::Unavailable,
        }
    }
}

fn login_item_status(view: LoginItemView) -> &'static str {
    match view {
        LoginItemView::Loading => "正在读取 Windows 登录项…",
        LoginItemView::Enabled => "已开启：登录 Windows 后会自动启动 Genshin-Go。",
        LoginItemView::Disabled => "未开启。",
        LoginItemView::Unavailable => {
            "不可用：当前运行方式没有系统登录项，只有打包后的独立应用可以设置。"
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one card keeps close behavior, login startup and their explanations together"
)]
fn startup_settings_card(store: SettingsStore, desktop: Option<Rc<dyn DesktopHost>>) -> View {
    let login_state = signal(LoginItemView::Loading);
    let login_message = signal(String::new());
    let busy = signal(false);
    let refresh = signal(0_u64);

    current_window().on_focus_change(move |focused| {
        if focused && let Some(value) = refresh.try_get() {
            refresh.try_set(value.wrapping_add(1));
        }
    });

    let refresh_host = desktop.clone();
    effect(move || {
        let _ = refresh.get();
        let state = login_state;
        let message = login_message;
        let Some(host) = refresh_host.clone() else {
            state.try_set(LoginItemView::Unavailable);
            return;
        };
        message.try_set(String::new());
        spawn(async move {
            state.try_set(LoginItemView::from(host.login_item().await));
        });
    });

    let (refresh_button, _) = action_button_with(
        "刷新状态",
        move || {
            if busy.get_untracked() {
                return;
            }
            if let Some(value) = refresh.try_get() {
                refresh.try_set(value.wrapping_add(1));
            }
        },
        Some(Rc::new(move || !busy.get())),
    );
    let refresh_button = refresh_button
        .test_id("startup-login-refresh")
        .bg(CARD)
        .text_color(INK)
        .border_1()
        .border_color(BORDER);

    let toggle = toggle_switch(
        "startup-launch-at-login",
        "开机自启",
        move || login_state.get() == LoginItemView::Enabled,
        move || {
            if busy.try_get().unwrap_or(true) {
                return;
            }
            let Some(host) = desktop.clone() else {
                login_message.try_set("不可用：当前环境不支持开机自启。".into());
                return;
            };
            let Some(current) = login_state.try_get() else {
                return;
            };
            if current == LoginItemView::Unavailable {
                login_message.try_set(login_item_status(current).into());
                return;
            }
            let enabled = current != LoginItemView::Enabled;
            busy.try_set(true);
            login_message.try_set(
                if enabled {
                    "正在开启开机自启…"
                } else {
                    "正在关闭开机自启…"
                }
                .into(),
            );
            let state = login_state;
            let message = login_message;
            let busy = busy;
            spawn(async move {
                match host.set_login_item(enabled).await {
                    Ok(next) => {
                        state.try_set(LoginItemView::from(next));
                        message.try_set(String::new());
                    }
                    Err(error) => {
                        log::warn!("修改开机自启失败：{error}");
                        message.try_set(
                            "开机自启未修改：系统拒绝或暂时无法完成操作，请稍后重试。".into(),
                        );
                        state.try_set(LoginItemView::from(host.login_item().await));
                    }
                }
                busy.try_set(false);
            });
        },
    )
    .0;

    settings_card(
        "启动与窗口",
        "设置关闭主窗口后的去向与登录 Windows 后的启动行为。启动后仍显示首页，暂不提供直接启动游戏。",
        view()
            .w_full()
            .min_w(px(0.0))
            .gap_3()
            .child(detail_row("启动后行为", "startup-after-launch", || {
                "显示首页".to_owned()
            }))
            .child(
                muted_text("关闭窗口时"),
            )
            .child(segmented_control([
                segment_button(
                    "startup-close-quit",
                    "退出应用",
                    move || store.settings().startup.on_close == OnCloseBehavior::Quit,
                    move || {
                        store.update(|settings| {
                            settings.startup.on_close = OnCloseBehavior::Quit;
                        });
                    },
                ),
                segment_button(
                    "startup-close-tray",
                    "最小化到托盘",
                    move || store.settings().startup.on_close == OnCloseBehavior::Tray,
                    move || {
                        store.update(|settings| {
                            settings.startup.on_close = OnCloseBehavior::Tray;
                        });
                    },
                ),
            ]))
            .child(
                muted_text(move || match store.settings().startup.on_close {
                    OnCloseBehavior::Quit => "关闭主窗口即结束应用。".to_owned(),
                    OnCloseBehavior::Tray => {
                        "关闭主窗口会隐藏到托盘；托盘菜单的“显示主窗口”和“退出”可恢复或结束应用。"
                            .to_owned()
                    }
                }),
            )
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(body_text("开机自启").text_color(INK))
                    .child(toggle),
            )
            .child(dynamic(move || {
                let message = login_message.get();
                if message.is_empty() {
                    Some(
                        muted_text(login_item_status(login_state.get()).to_owned())
                            .test_id("startup-login-status")
                            .into_element(),
                    )
                } else {
                    Some(banner_for_text_with_id("startup-login-status", &message).into_element())
                }
            }))
            .child(refresh_button)
            .child(
                muted_text("开机自启直接读取系统登录项，不写入启动器设置文件；切换回本窗口或点击“刷新状态”时会重新读取。"),
            ),
    )
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "one shared desktop handle is cloned into each card's static action closures"
)]
fn general_settings(
    appearance: WorkbenchAppearance,
    store: SettingsStore,
    desktop: Option<Rc<dyn DesktopHost>>,
    encyclopedia_version: Option<String>,
    advanced: AdvancedSettingsUi,
) -> View {
    view()
        .test_id("settings-general")
        .gap_3()
        .child(dynamic(move || {
            store
                .notice()
                .map(|(tone, message)| {
                    alert_banner_with_id("settings-notice", tone, message)
                })
        }))
        .child(settings_card(
            "界面主题",
            "跟随系统时会随 Windows 外观切换；选择浅色或深色后固定使用该主题。顶栏按钮与此处反映同一主题状态。",
            view().flex_row().child(segmented_control([
                segment_button(
                    "theme-option-system",
                    "跟随系统",
                    move || appearance.theme_preference() == ThemePreference::System,
                    move || appearance.set_theme(ThemePreference::System),
                ),
                segment_button(
                    "theme-option-light",
                    "浅色",
                    move || appearance.theme_preference() == ThemePreference::Light,
                    move || appearance.set_theme(ThemePreference::Light),
                ),
                segment_button(
                    "theme-option-dark",
                    "深色",
                    move || appearance.theme_preference() == ThemePreference::Dark,
                    move || appearance.set_theme(ThemePreference::Dark),
                ),
            ])),
        ))
        .child(settings_card(
            "左侧导航",
            "收起后仅显示图标，悬停可查看模块名称。",
            view().flex_row().child(segmented_control([
                segment_button(
                    "sidebar-option-expanded",
                    "展开",
                    move || !appearance.is_collapsed(),
                    move || appearance.set_sidebar_collapsed(false),
                ),
                segment_button(
                    "sidebar-option-collapsed",
                    "仅图标",
                    move || appearance.is_collapsed(),
                    move || appearance.set_sidebar_collapsed(true),
                ),
            ])),
        ))
        .child(settings_card(
            "语言",
            "当前仅提供简体中文，暂不支持切换界面语言。",
            view()
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(
                    muted_text("界面语言")
                        .w(px(96.0))
                        .flex_shrink_0(),
                )
                .child(
                    view()
                        .test_id("settings-language")
                        .child(body_text("简体中文").text_color(INK)),
                ),
        ))
        .child(startup_settings_card(store, desktop.clone()))
        .child(data_cache_card(
            store,
            desktop.as_ref(),
            encyclopedia_version.as_deref(),
        ))
        .child(advanced_settings_card(store, desktop, advanced))
}

#[expect(
    clippy::too_many_lines,
    reason = "one card keeps the database, log directory, and diagnostics export together"
)]
fn data_cache_card(
    store: SettingsStore,
    desktop: Option<&Rc<dyn DesktopHost>>,
    encyclopedia_version: Option<&str>,
) -> View {
    let directory = store.data_dir();
    let size = directory.as_deref().map(database_bytes);
    let logs = directory.as_ref().map(|directory| directory.join("logs"));
    let message = signal(String::new());
    let export_busy = signal(false);
    let open_data = {
        let desktop = desktop.cloned();
        let directory = directory.clone();
        move || {
            let result = match (desktop.as_ref(), directory.as_ref()) {
                (Some(desktop), Some(directory)) => desktop.open_directory(directory),
                (None, _) => Err("当前环境不支持打开数据目录".into()),
                (_, None) => Err("无法确定本机数据目录".into()),
            };
            match result {
                Ok(()) => message.set("已在文件管理器中打开数据目录".into()),
                Err(error) => {
                    log::warn!("打开数据目录失败：{error}");
                    message.set("无法打开数据目录，请检查系统权限后重试。".into());
                }
            }
        }
    };
    let (open_button, _) = action_button_with("打开数据目录", open_data, None);
    let open_button = open_button
        .test_id("settings-open-data-directory")
        .bg(CARD)
        .text_color(INK)
        .border_1()
        .border_color(BORDER);

    let open_logs_button = log_directory_button(
        "settings-open-log-directory",
        desktop.cloned(),
        logs.clone(),
        message,
    );

    let export = {
        let directory = directory.clone();
        let encyclopedia_version = encyclopedia_version.map(str::to_owned);
        let busy = export_busy;
        move || {
            if busy.get_untracked() {
                return;
            }
            let Some(app_data) = directory.clone() else {
                message.set("无法确定本机数据目录".into());
                return;
            };
            busy.set(true);
            message.set("正在准备诊断包…".into());
            let request = DiagnosticsRequest {
                app_data,
                app_version: crate::app_version::version(),
                system: crate::native_environment::system_description(),
                encyclopedia_version: encyclopedia_version.clone(),
            };
            spawn(async move {
                let picked = pick_save_path(
                    SaveDialog::new()
                        .title("保存诊断包")
                        .file_name(diagnostics::suggested_archive_name())
                        .filter(FileFilter::new("ZIP 压缩包", ["zip"])),
                )
                .await;
                match picked {
                    Ok(Some(path)) => match diagnostics::export_async(request, path).await {
                        Ok(saved) => {
                            message.try_set(format!(
                                "诊断包已保存到 {}（仅保存在本机）",
                                saved.display()
                            ));
                        }
                        Err(error) => {
                            log::warn!("导出诊断包失败：{error}");
                            message.try_set("无法导出诊断包，请检查保存位置后重试。".into());
                        }
                    },
                    Ok(None) => {
                        message.try_set("已取消导出诊断包".into());
                    }
                    Err(error) => {
                        log::warn!("选择诊断包保存位置失败：{error}");
                        message.try_set("无法选择保存位置，请稍后重试。".into());
                    }
                }
                busy.try_set(false);
            });
        }
    };
    let (export_button, _) = action_button_with(
        "导出诊断包",
        export,
        Some(Rc::new(move || !export_busy.get())),
    );
    let export_button = export_button
        .test_id("settings-export-diagnostics")
        .bg(CARD)
        .text_color(INK)
        .border_1()
        .border_color(BORDER);

    settings_card(
        "数据与缓存",
        "数据目录包含数据库、缓存与日志，请勿删除正在使用的文件。日志与诊断包只保存在本机，不会上传。",
        view()
            .gap_2()
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(
                        muted_text("数据库体积")
                            .w(px(96.0))
                            .flex_shrink_0(),
                    )
                    .child(
                        view().test_id("settings-database-size").child(
                            body_text(size.map_or_else(|| "不可用".to_owned(), format_database_size)).tabular_nums()
                                .text_color(INK),
                        ),
                    ),
            )
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .items_baseline()
                    .gap_3()
                    .child(
                        muted_text("日志目录")
                            .w(px(96.0))
                            .flex_shrink_0(),
                    )
                    .child(
                        body_text(logs.as_deref().map_or_else(
                            || "不可用".to_owned(),
                            |path| path.display().to_string(),
                        ))
                        .test_id("settings-log-directory")
                        .flex_1()
                        .min_w(px(0.0))
                        .text_color(INK),
                    ),
            )
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .gap_3()
                    .child(open_button)
                    .child(open_logs_button)
                    .child(export_button),
            )
            .child(
                muted_text("诊断包包含最近日志与环境信息（版本、系统、数据目录体积、资料包版本、更新状态），保存位置由你选择。")
                    .test_id("settings-diagnostics-note"),
            )
            .child(
                status_banner_with_id("settings-data-message", message),
            ),
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "one card keeps the advanced toggle, log level, log folder, and reset dialog together"
)]
fn advanced_settings_card(
    store: SettingsStore,
    desktop: Option<Rc<dyn DesktopHost>>,
    ui: AdvancedSettingsUi,
) -> View {
    let AdvancedSettingsUi {
        expanded,
        message,
        confirming_reset,
        reset_handle,
    } = ui;
    let directory = store.data_dir();

    let toggle = {
        let frame = view()
            .test_id("settings-advanced-toggle")
            .px(px(16.0))
            .py(px(8.0))
            .rounded(px(6.0))
            .role(AccessibilityRole::Button)
            .bg(CARD)
            .text_color(INK)
            .border_1()
            .border_color(BORDER)
            .accessibility_state(move || AccessibilityState {
                expanded: Some(expanded.get()),
                ..Default::default()
            })
            .child(control_text(move || {
                if expanded.get() {
                    "收起高级选项".to_owned()
                } else {
                    "展开高级选项".to_owned()
                }
            }));
        genshin_go_ui::keyboard::register_button(
            frame,
            Rc::new(move || expanded.set(!expanded.get())),
            None,
        )
        .0
    };

    settings_card(
        "高级选项",
        "默认折叠，避免日常误操作。日志级别切换即时生效，无需重启。",
        view()
            .gap_2()
            .child(toggle)
            .child(dynamic(move || {
                if !expanded.get() {
                    return None;
                }
                let logs = directory
                    .as_ref()
                    .map(|directory| directory.join("logs"));
                Some(
                    view()
                        .w_full()
                        .min_w(px(0.0))
                        .gap_2()
                        .child(muted_text("日志级别"))
                        .child(segmented_control([
                            log_level_button(store, LogLevel::Error, "log-level-error", "错误"),
                            log_level_button(store, LogLevel::Warn, "log-level-warn", "警告"),
                            log_level_button(store, LogLevel::Info, "log-level-info", "信息"),
                            log_level_button(store, LogLevel::Debug, "log-level-debug", "调试"),
                        ]))
                        .child(
                            muted_text(move || {
                                format!(
                                    "当前：{}。开发调试时可用环境变量覆盖此设置。",
                                    log_level_label(store.settings().logging.level)
                                )
                            })
                            .test_id("settings-log-level-note"),
                        )
                        .child(
                            view()
                                .test_id("settings-advanced-message")
                                .child(muted_text(move || message.get())),
                        )
                        .child(
                            view()
                                .w_full()
                                .min_w(px(0.0))
                                .flex_row()
                                .flex_wrap()
                                .gap_3()
                                .child(log_directory_button(
                                    "settings-advanced-open-logs",
                                    desktop.clone(),
                                    logs,
                                    message,
                                ))
                                .child(reset_update_button(confirming_reset, reset_handle)),
                        )
                        .child(
                            muted_text("重置更新状态只清除更新状态文件；已下载的安装包、数据库、日志与游戏文件都不受影响。正在下载时请在下载结束后再重置。"),
                        )
                        .child(reset_update_dialog(
                            directory.clone(),
                            confirming_reset,
                            reset_handle,
                            message,
                        )),
                )
            })),
    )
}

fn log_directory_button(
    test_id: &'static str,
    desktop: Option<Rc<dyn DesktopHost>>,
    logs: Option<PathBuf>,
    message: Signal<String>,
) -> View {
    let open = move || {
        if let Some(logs) = logs.as_ref()
            && let Err(error) = fs::create_dir_all(logs)
        {
            log::warn!("创建日志目录失败：{error}");
            message.set("无法创建日志目录，请检查系统权限后重试。".into());
            return;
        }
        let result = match (desktop.as_ref(), logs.as_ref()) {
            (Some(desktop), Some(logs)) => desktop.open_directory(logs),
            (None, _) => Err("当前环境不支持打开日志文件夹".into()),
            (_, None) => Err("无法确定本机日志目录".into()),
        };
        match result {
            Ok(()) => message.set("已在文件管理器中打开日志文件夹".into()),
            Err(error) => {
                log::warn!("打开日志文件夹失败：{error}");
                message.set("无法打开日志文件夹，请检查系统权限后重试。".into());
            }
        }
    };
    let (button, _) = action_button_with("打开日志文件夹", open, None);
    button
        .test_id(test_id)
        .bg(CARD)
        .text_color(INK)
        .border_1()
        .border_color(BORDER)
}

fn reset_update_button(confirming: Signal<bool>, handle: Signal<Option<FocusHandle>>) -> View {
    let (button, button_handle) = focusable_button("重置更新状态", move |_| {
        if !confirming.get_untracked() {
            confirming.set(true);
        }
    });
    handle.set(button_handle);
    button
        .test_id("settings-reset-update-state")
        .bg(CARD)
        .text_color(INK)
        .border_1()
        .border_color(BORDER)
}

fn reset_update_dialog(
    directory: Option<PathBuf>,
    confirming: Signal<bool>,
    handle: Signal<Option<FocusHandle>>,
    message: Signal<String>,
) -> impl IntoElement {
    dynamic(move || {
        if !confirming.get() {
            return None;
        }
        let directory = directory.clone();
        Some(confirm_dialog(
            ConfirmDialogProps {
                dialog_test_id: "update-state-reset-dialog",
                card_test_id: "update-state-reset-card",
                body_test_id: "update-state-reset-body",
                cancel_test_id: "update-state-reset-cancel",
                accept_test_id: "update-state-reset-confirm",
                title: "确认重置更新状态？".into(),
                body: "会删除更新状态文件，让启动器在下次启动时重新检查更新；已下载的安装包会保留，不会删除数据库、日志或游戏文件。".into(),
                cancel_label: "取消".into(),
                accept_label: "确认重置".into(),
                destructive: false,
                restore_to: handle.get_untracked(),
            },
            move || confirming.set(false),
            move || {
                confirming.set(false);
                let Some(directory) = directory.as_ref() else {
                    message.set("无法确定本机数据目录".into());
                    return;
                };
                match diagnostics::reset_update_state(directory) {
                    Ok(outcome) => message.set(if outcome.removed {
                        format!(
                            "已重置更新状态，保留 {} 个已下载安装包；重启启动器后生效。",
                            outcome.archives
                        )
                    } else {
                        format!(
                            "没有可重置的更新状态，已保留 {} 个已下载安装包。",
                            outcome.archives
                        )
                    }),
                    Err(error) => message.set(error),
                }
            },
        ))
    })
}

fn log_level_button(
    store: SettingsStore,
    level: LogLevel,
    test_id: &'static str,
    label: &'static str,
) -> genshin_go_ui::components::SegmentButton {
    segment_button(
        test_id,
        label,
        move || store.settings().logging.level == level,
        move || {
            if store.update(|settings| settings.logging.level = level) {
                crate::logging::set_level(level);
            }
        },
    )
}

fn log_level_label(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Error => "错误",
        LogLevel::Warn => "警告",
        LogLevel::Info => "信息",
        LogLevel::Debug => "调试",
    }
}

/// Public release page offered when the app cannot install its own update.
#[cfg(target_os = "windows")]
const APP_RELEASE_URL: &str = "https://github.com/IannTao/genshin-go/releases";

#[cfg(target_os = "windows")]
fn update_status_text(state: &UpdateState) -> String {
    let version = state.version.clone().unwrap_or_default();
    match state.phase {
        UpdatePhase::Idle => state.last_check_at.map_or_else(
            || "尚未检查更新".to_owned(),
            |checked| format!("上次检查：{}", format_update_time(checked)),
        ),
        UpdatePhase::Checking => "正在检查更新…".to_owned(),
        UpdatePhase::UpToDate => {
            if state.skipped_version.is_some()
                && state.skipped_version.as_deref() == state.version.as_deref()
            {
                format!("已跳过版本 {version}")
            } else {
                "已是最新版本".to_owned()
            }
        }
        UpdatePhase::Available => state.total_bytes.map_or_else(
            || format!("发现新版本 {version}"),
            |size| format!("发现新版本 {version}（{}）", format_megabytes(size)),
        ),
        UpdatePhase::Downloading => format!("正在下载更新 {version}"),
        UpdatePhase::Ready => format!("版本 {version} 已下载，重启后更新"),
        UpdatePhase::Installing => "正在退出并安装更新…".to_owned(),
        UpdatePhase::Done => "更新已完成。".to_owned(),
        UpdatePhase::Failed => "更新未完成".to_owned(),
    }
}

#[cfg(target_os = "windows")]
fn update_failure_needs_release(message: &str) -> bool {
    message.contains("目录不可写") || message.contains("不支持应用内")
}

#[cfg(target_os = "windows")]
fn friendly_update_failure(message: &str) -> String {
    if message.contains("目录不可写") {
        "当前目录不可写，请从发布页手动下载新版本。".into()
    } else if update_failure_needs_release(message) {
        "当前安装方式不支持应用内更新，请从发布页手动下载新版本。".into()
    } else if message.contains("空间不足") || message.contains("磁盘空间") {
        "磁盘空间不足，请清理空间后重试。".into()
    } else if message.contains("窗口") || message.contains("占用") || message.contains("更新锁")
    {
        "另一个启动器窗口正在更新，请关闭其他窗口后重试。".into()
    } else if message.contains("下载更新超时") {
        "下载更新超时，请检查网络后重试；已下载的部分会保留。".into()
    } else if message.contains("超时") {
        "检查更新超时，请检查网络后重试。".into()
    } else if message.contains("读取更新清单") || message.contains("更新清单") {
        "更新信息读取失败，请检查网络后重试。".into()
    } else if message.contains("读取")
        || message.contains("读盘")
        || message.contains("写入更新包")
        || message.contains("保存更新包")
    {
        "读取或保存更新文件失败，请检查磁盘后重试。".into()
    } else if message.contains("下载更新失败") {
        "下载更新失败，请检查网络后重试。".into()
    } else if message.contains("取消")
        || message.contains("已不存在")
        || message.contains("重新检查")
    {
        message.to_owned()
    } else {
        "更新未完成，请检查网络后重试。".into()
    }
}

#[cfg(target_os = "windows")]
fn update_message_text(update: &UpdateRuntime) -> String {
    let transient = update.message.get();
    if !transient.is_empty() {
        return transient;
    }
    let state = update.state.get();
    if state.phase == UpdatePhase::Failed {
        return friendly_update_failure(state.message.as_deref().unwrap_or_default());
    }
    state.message.unwrap_or_default()
}

#[cfg(target_os = "windows")]
fn update_notes_toggle(update: &UpdateRuntime) -> View {
    let expanded = update.notes_expanded;
    let label = if expanded.get_untracked() {
        "收起更新说明"
    } else {
        "展开更新说明"
    };
    let (button, _) = action_button_with(
        label,
        move || {
            let _ = expanded.try_set(!expanded.get_untracked());
        },
        None,
    );
    button
        .test_id("update-notes-toggle")
        .bg(CARD)
        .text_color(INK)
        .border_1()
        .border_color(BORDER)
}

#[cfg(target_os = "windows")]
fn update_notes_view(notes: &str) -> View {
    let mut shown = notes.lines().take(6).collect::<Vec<_>>().join("\n");
    if notes.lines().count() > 6 {
        shown.push('…');
    }
    view()
        .test_id("update-notes")
        .w_full()
        .min_w(px(0.0))
        .child(muted_text(shown).tabular_nums())
        .child(meta_text("更新说明仅显示前 6 行。"))
}

#[cfg(target_os = "windows")]
fn update_action_button(
    test_id: &'static str,
    label: impl Into<String>,
    action: impl Fn() + 'static,
) -> View {
    let (button, _) = action_button_with(label, action, None);
    button
        .test_id(test_id)
        .bg(CARD)
        .text_color(INK)
        .border_1()
        .border_color(BORDER)
}

#[cfg(target_os = "windows")]
fn update_skip_button(update: &UpdateRuntime, state: &UpdateState) -> Option<View> {
    let version = state.version.clone()?;
    if state.skipped_version.as_deref() == Some(version.as_str()) {
        return None;
    }
    if !matches!(state.phase, UpdatePhase::Available | UpdatePhase::Ready) {
        return None;
    }
    let update = update.clone();
    Some(update_action_button(
        "update-skip",
        "忽略此版本",
        move || {
            update.skip(&version);
        },
    ))
}

#[cfg(target_os = "windows")]
fn update_actions(
    update: &UpdateRuntime,
    desktop: Option<Rc<dyn DesktopHost>>,
    state: &UpdateState,
) -> Option<View> {
    let mut row = view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3();
    let mut any = false;
    match state.phase {
        UpdatePhase::Downloading => {
            let update = update.clone();
            row = row.child(update_action_button(
                "update-cancel",
                "取消下载",
                move || {
                    update.cancel();
                },
            ));
            any = true;
        }
        UpdatePhase::Available => {
            if let Some(skip) = update_skip_button(update, state) {
                row = row.child(skip);
                any = true;
            }
        }
        UpdatePhase::Ready => {
            let immediate = update.clone();
            row = row.child(update_action_button(
                "update-install",
                "立即重启并更新",
                move || immediate.install(true),
            ));
            let later = update.clone();
            row = row.child(update_action_button(
                "update-install-on-quit",
                "退出后安装",
                move || later.install(false),
            ));
            if let Some(skip) = update_skip_button(update, state) {
                row = row.child(skip);
            }
            any = true;
        }
        UpdatePhase::Failed
            if state
                .message
                .as_deref()
                .is_some_and(update_failure_needs_release) =>
        {
            let update = update.clone();
            row = row.child(update_action_button(
                "update-open-release",
                "打开发布页",
                move || {
                    let result = match desktop.as_ref() {
                        Some(desktop) => desktop.open_url(APP_RELEASE_URL),
                        None => Err("当前环境不支持打开浏览器".into()),
                    };
                    if let Err(error) = result {
                        let _ = update.message.try_set(format!("无法打开发布页：{error}"));
                    }
                },
            ));
            any = true;
        }
        _ => {}
    }
    any.then_some(row)
}

#[cfg(target_os = "windows")]
fn update_progress(update: &UpdateRuntime) -> impl IntoElement {
    let state = update.state;
    dynamic(move || {
        let current = state.get();
        if current.phase != UpdatePhase::Downloading {
            return None;
        }
        let total = current.total_bytes.unwrap_or(0);
        Some(
            view()
                .test_id("update-progress")
                .w_full()
                .min_w(px(0.0))
                .gap_2()
                .child(
                    muted_text(format!(
                        "已下载 {} / {}",
                        format_megabytes(current.downloaded_bytes),
                        format_megabytes(total)
                    ))
                    .tabular_nums(),
                )
                .child(
                    progress()
                        .value(move || progress_percent(state.get().downloaded_bytes, total))
                        .track_style(|style| style.h(px(8.0)).w_full().rounded(px(2.0)).bg(CONTROL))
                        .indicator_style(|style| style.bg(ACCENT).rounded(px(2.0)))
                        .w_full(),
                ),
        )
    })
}

#[cfg(target_os = "windows")]
fn beta_channel_dialog(update: &UpdateRuntime, store: SettingsStore) -> impl IntoElement {
    let update = update.clone();
    dynamic(move || {
        if !update.confirming_beta.get() {
            return None;
        }
        let cancel = update.clone();
        let accept = update.clone();
        Some(confirm_dialog(
            ConfirmDialogProps {
                dialog_test_id: "update-beta-dialog",
                card_test_id: "update-beta-card",
                body_test_id: "update-beta-body",
                cancel_test_id: "update-beta-cancel",
                accept_test_id: "update-beta-accept",
                title: "切换到体验版通道？".into(),
                body: "体验版可能不稳定，遇到问题时可以回滚或切回稳定版；切回稳定版要等稳定版版本追上体验版。".into(),
                cancel_label: "取消".into(),
                accept_label: "切换到体验版".into(),
                destructive: false,
                restore_to: update.beta_handle.get(),
            },
            move || {
                let _ = cancel.confirming_beta.try_set(false);
            },
            move || {
                let _ = accept.confirming_beta.try_set(false);
                if store.update(|settings| {
                    settings.updates.app.channel = UpdateChannel::Beta;
                }) {
                    accept.switch_channel(UpdateChannel::Beta);
                }
            },
        ))
    })
}

#[cfg(target_os = "windows")]
fn rollback_dialog(update: &UpdateRuntime) -> impl IntoElement {
    let update = update.clone();
    dynamic(move || {
        if !update.confirming_rollback.get() {
            return None;
        }
        let previous = update
            .state
            .get_untracked()
            .previous_version
            .clone()
            .unwrap_or_default();
        let cancel = update.clone();
        let accept = update.clone();
        Some(confirm_dialog(
            ConfirmDialogProps {
                dialog_test_id: "update-rollback-dialog",
                card_test_id: "update-rollback-card",
                body_test_id: "update-rollback-body",
                cancel_test_id: "update-rollback-cancel",
                accept_test_id: "update-rollback-accept",
                title: format!("回滚到 {previous}？").into(),
                body: "回滚会用上一版本替换当前程序并重启，不会改动游戏记录、设置或数据库。".into(),
                cancel_label: "取消".into(),
                accept_label: "确认回滚".into(),
                destructive: false,
                restore_to: update.rollback_handle.get(),
            },
            move || {
                let _ = cancel.confirming_rollback.try_set(false);
            },
            move || {
                let _ = accept.confirming_rollback.try_set(false);
                accept.rollback();
            },
        ))
    })
}

#[cfg(target_os = "windows")]
fn rollback_card(update: &UpdateRuntime) -> impl IntoElement {
    let update = update.clone();
    dynamic(move || {
        let state = update.state.get();
        let previous = state.previous_version.clone()?;
        state.rollback_path.as_ref()?;
        let confirming = update.clone();
        Some(settings_card(
            "版本回滚",
            "安装新版本前会保留上一版本的安装包。仅在当前版本出现问题时使用。",
            view().w_full().min_w(px(0.0)).gap_2().child({
                let (rollback_button, rollback_handle) =
                    focusable_button(format!("回滚到 {previous}"), move |_| {
                        let _ = confirming.confirming_rollback.try_set(true);
                    });
                update.rollback_handle.set(rollback_handle);
                rollback_button
                    .test_id("update-rollback")
                    .bg(CARD)
                    .text_color(INK)
                    .border_1()
                    .border_color(BORDER)
            }),
        ))
    })
}

#[cfg(target_os = "windows")]
#[expect(
    clippy::too_many_lines,
    reason = "one card keeps version, channel, status, progress, notes, and update actions together"
)]
fn app_update_card(
    store: SettingsStore,
    update: &UpdateRuntime,
    desktop: Option<Rc<dyn DesktopHost>>,
) -> View {
    let state = update.state;
    let current_version = crate::app_version::version();
    let auto_check = toggle_switch(
        "update-auto-check",
        "应用自动检查",
        move || store.settings().updates.app.auto_check,
        move || {
            store.update(|settings| {
                settings.updates.app.auto_check = !settings.updates.app.auto_check;
            });
        },
    )
    .0;
    let switch_update = update.clone();
    let check = move || switch_update.check(store.settings().updates.app.channel);
    let check_enabled: Rc<dyn Fn() -> bool> = Rc::new(move || {
        !matches!(
            state.get().phase,
            UpdatePhase::Checking | UpdatePhase::Downloading | UpdatePhase::Installing
        )
    });
    let (check_button, _) = action_button_with("检查更新", check, Some(check_enabled));
    let check_button = check_button
        .test_id("update-check")
        .bg(CARD)
        .text_color(INK)
        .border_1()
        .border_color(BORDER);
    let stable = update.clone();
    let beta = update.clone();
    let notes = update.clone();
    let actions = update.clone();

    settings_card(
        "应用更新",
        "更新包从固定发布通道获取，下载完成后由你决定何时安装；更新前的版本会保留，可随时回滚。",
        view()
            .w_full()
            .min_w(px(0.0))
            .gap_3()
            .child(
                view().test_id("update-version").child(
                    body_text(format!("当前版本 {current_version}"))
                        .tabular_nums()
                        .text_color(INK),
                ),
            )
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .gap_2()
                    .child(muted_text("更新通道"))
                    .child(segmented_control([
                        segment_button(
                            "update-channel-stable",
                            "稳定版",
                            move || store.settings().updates.app.channel == UpdateChannel::Stable,
                            move || {
                                if store.settings().updates.app.channel != UpdateChannel::Stable
                                    && store.update(|settings| {
                                        settings.updates.app.channel = UpdateChannel::Stable;
                                    })
                                {
                                    stable.switch_channel(UpdateChannel::Stable);
                                }
                            },
                        ),
                        segment_button(
                            "update-channel-beta",
                            "体验版",
                            move || store.settings().updates.app.channel == UpdateChannel::Beta,
                            move || {
                                if store.settings().updates.app.channel != UpdateChannel::Beta {
                                    let _ = beta.confirming_beta.try_set(true);
                                }
                            },
                        )
                        .with_handle_cell(update.beta_handle.clone()),
                    ])),
            )
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(body_text("应用自动检查").text_color(INK))
                    .child(auto_check),
            )
            .child(
                body_text(move || update_status_text(&state.get()))
                    .tabular_nums()
                    .test_id("update-status")
                    .w_full()
                    .min_w(px(0.0))
                    .text_color(INK),
            )
            .child(update_progress(update))
            .child(dynamic(move || {
                let current = notes.state.get();
                let text = current.notes.as_deref()?.trim();
                if text.is_empty() {
                    return None;
                }
                let expanded = notes.notes_expanded.get();
                let toggle = update_notes_toggle(&notes);
                Some(
                    view()
                        .w_full()
                        .min_w(px(0.0))
                        .gap_2()
                        .child(toggle)
                        .child(if expanded {
                            update_notes_view(text)
                        } else {
                            view()
                        }),
                )
            }))
            .child(dynamic(move || {
                update_actions(&actions, desktop.clone(), &actions.state.get())
            }))
            .child(dynamic({
                let update = update.clone();
                move || {
                    let message = update_message_text(&update);
                    view()
                        .test_id("update-message")
                        .child((!message.trim().is_empty()).then(|| banner_for_text(&message)))
                }
            }))
            .child(check_button)
            .child(beta_channel_dialog(update, store)),
    )
}

#[cfg(target_os = "windows")]
fn updates_settings(
    store: SettingsStore,
    update: Option<&UpdateRuntime>,
    desktop: Option<Rc<dyn DesktopHost>>,
) -> View {
    let card = match update {
        Some(update) => app_update_card(store, update, desktop),
        None => settings_card(
            "应用更新",
            "当前环境无法读取应用更新状态。",
            view().child(
                body_text(format!("当前版本 {}", crate::app_version::version()))
                    .tabular_nums()
                    .test_id("update-version")
                    .text_color(INK),
            ),
        ),
    };
    let mut page = view().test_id("settings-updates").gap_3().child(card);
    if let Some(update) = update {
        page = page
            .child(rollback_card(update))
            .child(rollback_dialog(update));
    }
    page.child(settings_card(
        "游戏资料包",
        "资料包会自动检查更新；需要立即检查时，可在资料库手动检查。",
        view().w_full().min_w(px(0.0)).child(muted_text(
            "资料包自动检查开关位于「资料库」页，更新下载也只在资料库触发。",
        )),
    ))
}

#[cfg(not(target_os = "windows"))]
fn updates_settings_without_service(store: SettingsStore) -> View {
    view()
        .test_id("settings-updates")
        .gap_3()
        .child(settings_card(
            "应用更新",
            "应用更新由 Windows 桌面版提供。",
            view().child(
                body_text(format!("当前版本 {}", crate::app_version::version()))
                    .tabular_nums()
                    .test_id("update-version")
                    .text_color(INK),
            ),
        ))
        .child(settings_card(
            "游戏资料包",
            "资料包会自动检查更新；需要立即检查时，可在资料库手动检查。",
            view(),
        ))
        .child(muted_text(move || {
            if store.settings().updates.app.auto_check {
                "已开启应用自动检查。"
            } else {
                "已关闭应用自动检查。"
            }
            .to_owned()
        }))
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
        format_megabytes(bytes)
    } else if bytes >= KILOBYTE {
        format!("{} KB", bytes / KILOBYTE)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(target_os = "windows")]
fn library_settings(store: SettingsStore, library: &LibraryRuntime) -> View {
    view()
        .test_id("settings-library")
        .gap_3()
        .child(encyclopedia_card(store, library))
        .child(image_cache_card(library))
}

#[cfg(target_os = "windows")]
#[expect(
    clippy::too_many_lines,
    reason = "one card keeps the pack status, update controls and reset explanation together"
)]
fn encyclopedia_card(store: SettingsStore, library: &LibraryRuntime) -> View {
    let refresh = library.clone();
    let reset = library.clone();
    let refreshing = library.refreshing;
    let refresh_message = library.refresh_message;
    let status = library.status;
    let auto_check = toggle_switch(
        "encyclopedia-auto-check",
        "资料包自动检查",
        move || store.settings().updates.encyclopedia.auto_check,
        move || {
            store.update(|settings| {
                settings.updates.encyclopedia.auto_check =
                    !settings.updates.encyclopedia.auto_check;
            });
        },
    )
    .0;
    let refresh_button = view()
        .test_id("encyclopedia-refresh")
        .px(px(16.0))
        .py(px(8.0))
        .rounded(px(6.0))
        .role(AccessibilityRole::Button)
        .bg(move || {
            if refreshing.get() {
                CONTROL
            } else {
                PRIMARY_BG
            }
        })
        .text_color(move || {
            if refreshing.get() {
                MUTED_INK
            } else {
                PRIMARY_INK
            }
        })
        .child(control_text(move || {
            if refreshing.get() {
                "正在检查更新…".to_owned()
            } else {
                "检查更新".to_owned()
            }
        }));
    let refresh_button = genshin_go_ui::keyboard::register_button(
        refresh_button,
        Rc::new(move || refresh.refresh()),
        Some(Rc::new(move || !refreshing.get())),
    )
    .0;
    let (reset_button, reset_handle) = action_button_with(
        "重置资料包缓存",
        move || {
            if reset.confirming_reset.get_untracked() {
                return;
            }
            reset.confirm_reset_encyclopedia();
        },
        Some(Rc::new(move || {
            status
                .get()
                .is_some_and(|status| matches!(status.source, Source::Downloaded | Source::Cache))
        })),
    );
    library.reset_handle.set(reset_handle);
    let reset_button = reset_button
        .test_id("encyclopedia-reset")
        .bg(CARD)
        .text_color(INK)
        .border_1()
        .border_color(BORDER);
    let dialog_library = library.clone();
    let dialog_check = library.confirming_reset;

    settings_card(
        "游戏资料包",
        "离线优先的简体中文资料，联网时会在后台检查更新；更新失败仍继续使用已有资料。",
        view()
            .gap_2()
            .child(detail_row(
                "当前资料版本",
                "encyclopedia-version",
                move || {
                    status
                        .get()
                        .map_or_else(|| "不可用".to_owned(), |status| status.game_version)
                },
            ))
            .child(detail_row(
                "当前来源",
                "encyclopedia-source",
                move || {
                    status.get().map_or_else(
                        || "不可用".to_owned(),
                        |status| status.source.label().into(),
                    )
                },
            ))
            .child(detail_row(
                "上次检查",
                "encyclopedia-checked-at",
                move || {
                    status
                        .get()
                        .and_then(|status| status.checked_at)
                        .map_or_else(|| "尚未检查".to_owned(), format_time)
                },
            ))
            .child(dynamic(move || {
                status
                    .get()
                    .and_then(|status| status.warning)
                    .map(|warning| {
                        view()
                            .test_id("encyclopedia-warning")
                            .w_full()
                            .p_3()
                            .rounded(px(6.0))
                            .bg(CONTROL)
                            .child(body_text(warning).text_color(INK))
                    })
            }))
            .child(
                view()
                    .test_id("settings-encyclopedia-preferences")
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(body_text("资料包自动检查").text_color(INK))
                    .child(auto_check),
            )
            .child(muted_text(
                "关闭后启动时不再自动检查更新；手动检查仍可使用，已有缓存继续可用。",
            ))
            .child(refresh_button)
            .child(reset_button)
            .child(muted_text(
                "重置会删除已下载的资料包并回退到内置资料，不影响你的游戏记录与图片缓存。",
            ))
            .child(status_banner(refresh_message))
            .child(when(
                move || dialog_check.get(),
                move || reset_encyclopedia_dialog(&dialog_library),
            )),
    )
}

#[cfg(target_os = "windows")]
fn reset_encyclopedia_dialog(library: &LibraryRuntime) -> nsh_core::element::Dialog {
    let cancel = library.clone();
    let accept = library.clone();
    confirm_dialog(
        ConfirmDialogProps {
            dialog_test_id: "encyclopedia-reset-dialog",
            card_test_id: "encyclopedia-reset-card",
            body_test_id: "encyclopedia-reset-body",
            cancel_test_id: "encyclopedia-reset-cancel",
            accept_test_id: "encyclopedia-reset-confirm",
            title: "确认重置资料包缓存？".into(),
            body: "会删除已下载的资料包并回退到内置资料，不影响你的游戏记录与图片缓存。".into(),
            cancel_label: "取消".into(),
            accept_label: "确认重置".into(),
            destructive: true,
            restore_to: library.reset_handle.get_untracked(),
        },
        move || cancel.cancel_reset_encyclopedia(),
        move || accept.perform_reset_encyclopedia(),
    )
}

#[cfg(target_os = "windows")]
fn image_cache_card(library: &LibraryRuntime) -> View {
    let used_bytes = library.used_bytes;
    let limit = library.limit;
    let cache_message = library.cache_message;
    let set_limit = library.clone();
    let clear = library.clone();
    let active_limit = move || limit.get().megabytes().saturating_mul(megabyte());
    let (clear_button, _) = action_button_with(
        "清理图片缓存",
        move || clear.clear_cache(),
        Some(Rc::new(move || used_bytes.get() > 0)),
    );
    let clear_button = clear_button
        .test_id("image-cache-clear")
        .bg(CARD)
        .text_color(INK)
        .border_1()
        .border_color(BORDER);
    let limit_row = view()
        .flex_row()
        .child(segmented_control(CACHE_LIMIT_OPTIONS.map(
            |(target, test_id, label)| {
                let set_limit = set_limit.clone();
                segment_button(
                    test_id,
                    label,
                    move || limit.get() == target,
                    move || set_limit.set_limit(target),
                )
            },
        )));

    settings_card(
        "图片缓存",
        "头像与图标按需保存在本机，超过上限时会优先清理最久未使用的图片。",
        view()
            .gap_2()
            .child(
                control_text(move || {
                    format!(
                        "已用 {} / {}",
                        format_megabytes(used_bytes.get()),
                        format_megabytes(active_limit())
                    )
                })
                .tabular_nums(),
            )
            .child(
                view().test_id("image-cache-progress").w_full().child(
                    progress()
                        .value(move || progress_percent(used_bytes.get(), active_limit()))
                        .track_style(|style| style.h(px(8.0)).w_full().rounded(px(2.0)).bg(CONTROL))
                        .indicator_style(|style| style.bg(ACCENT).rounded(px(2.0)))
                        .w_full(),
                ),
            )
            .child(muted_text("缓存空间上限"))
            .child(limit_row)
            .child(clear_button)
            .child(status_banner(cache_message)),
    )
}

#[cfg(not(target_os = "windows"))]
fn library_settings() -> View {
    view().test_id("settings-library").child(settings_card(
        "游戏资料包",
        "游戏资料包与图片缓存由 Windows 桌面版提供。",
        view(),
    ))
}

fn detail_row(
    label: &'static str,
    test_id: &'static str,
    value: impl Fn() -> String + 'static,
) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .child(muted_text(label).w(px(96.0)))
        .child(
            view()
                .test_id(test_id)
                .child(control_text(value).tabular_nums()),
        )
}

fn about_settings() -> View {
    view()
        .test_id("settings-about")
        .gap_3()
        .child(settings_card(
            "Genshin-Go",
            "本地优先的原神记录与养成工作台：祈愿、成就、背包与养成数据保存在本机，无需登录即可使用。",
            view().child(
                view()
                    .test_id("about-version")
                    .child(
                        meta_text(format!("版本 {}", crate::app_version::version()))
                            .tabular_nums(),
                    ),
            ),
        ))
        .child(settings_card(
            "开源许可与数据致谢",
            "本应用的部分游戏资料与组件参考了以下社区项目，感谢原作者与贡献者；未标注许可的项目仅作数据来源致谢。",
            view()
                .gap_3()
                .children(ABOUT_LICENSES.iter().map(license_entry)),
        ))
}

struct AboutLicense {
    test_id: &'static str,
    badge_test_id: &'static str,
    name: &'static str,
    description: &'static str,
    badge: &'static str,
    licensed: bool,
}

const ABOUT_LICENSES: [AboutLicense; 5] = [
    AboutLicense {
        test_id: "about-license-genshin-db",
        badge_test_id: "about-license-genshin-db-badge",
        name: "theBowja/genshin-db",
        description: "游戏资料包的简体中文资料与成就版本数据。",
        badge: "MIT License",
        licensed: true,
    },
    AboutLicense {
        test_id: "about-license-snap-metadata",
        badge_test_id: "about-license-snap-metadata-badge",
        name: "SnapHutaoRemasteringProject/Snap.Metadata",
        description: "角色、武器与圣遗物属性数值的校对参考。",
        badge: "MIT License",
        licensed: true,
    },
    AboutLicense {
        test_id: "about-license-genshin-optimizer",
        badge_test_id: "about-license-genshin-optimizer-badge",
        name: "frzyc/genshin-optimizer",
        description: "角色配装与属性计算规则的参考。",
        badge: "MIT License",
        licensed: true,
    },
    AboutLicense {
        test_id: "about-license-anime-game-data",
        badge_test_id: "about-license-anime-game-data-badge",
        name: "DimbreathBot/AnimeGameData",
        description: "游戏内文本与资源整理的参考。",
        badge: "数据致谢",
        licensed: false,
    },
    AboutLicense {
        test_id: "about-license-auto-artifactarium",
        badge_test_id: "about-license-auto-artifactarium-badge",
        name: "auto-artifactarium",
        description: "内置抓包的协议定义与登录解密支持。",
        badge: "MIT License",
        licensed: true,
    },
];

fn license_entry(entry: &AboutLicense) -> View {
    let tone = if entry.licensed {
        BadgeTone::Positive
    } else {
        BadgeTone::Subtle
    };
    view()
        .test_id(entry.test_id)
        .w_full()
        .min_w(px(0.0))
        .gap_1()
        .p_3()
        .rounded(px(6.0))
        .bg(CONTROL)
        .border_1()
        .border_color(BORDER)
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    control_text(entry.name)
                        .flex_1()
                        .min_w(px(0.0))
                        .font_weight(FontWeight::BOLD),
                )
                .child(pill_badge_with_text_id(
                    entry.badge_test_id,
                    entry.badge,
                    tone,
                )),
        )
        .child(meta_text(entry.description))
}

pub(super) fn settings_page(
    appearance: WorkbenchAppearance,
    runtime: SettingsRuntime,
    desktop: Option<Rc<dyn DesktopHost>>,
) -> View {
    let tab = signal(SettingsTab::General);
    let tabs = view()
        .test_id("settings-tabs")
        .child(
            view()
                .role(AccessibilityRole::Tablist)
                .label("设置页签")
                .flex_row()
                .flex_wrap()
                .gap_4()
                .child(settings_tab(
                    "settings-tab-general",
                    "settings-tab-indicator-general",
                    "常规",
                    move || tab.get() == SettingsTab::General,
                    move || tab.set(SettingsTab::General),
                ))
                .child(settings_tab(
                    "settings-tab-update",
                    "settings-tab-indicator-update",
                    "更新",
                    move || tab.get() == SettingsTab::Updates,
                    move || tab.set(SettingsTab::Updates),
                ))
                .child(settings_tab(
                    "settings-tab-library",
                    "settings-tab-indicator-library",
                    "资料库",
                    move || tab.get() == SettingsTab::Library,
                    move || tab.set(SettingsTab::Library),
                ))
                .child(settings_tab(
                    "settings-tab-about",
                    "settings-tab-indicator-about",
                    "关于",
                    move || tab.get() == SettingsTab::About,
                    move || tab.set(SettingsTab::About),
                )),
        )
        .child(hairline());

    let panel = dynamic(move || match tab.get() {
        SettingsTab::General => general_settings(
            appearance,
            runtime.store(),
            desktop.clone(),
            runtime.encyclopedia_version(),
            runtime.advanced(),
        )
        .into_element(),
        SettingsTab::Updates => {
            #[cfg(target_os = "windows")]
            {
                updates_settings(runtime.store(), runtime.update().as_ref(), desktop.clone())
                    .into_element()
            }
            #[cfg(not(target_os = "windows"))]
            {
                updates_settings_without_service(runtime.store()).into_element()
            }
        }
        SettingsTab::Library => {
            #[cfg(target_os = "windows")]
            {
                match runtime.library.as_ref() {
                    Some(library) => library_settings(runtime.store(), library).into_element(),
                    None => view()
                        .test_id("settings-library")
                        .child(control_text("无法确定本机数据目录，游戏资料库不可用。"))
                        .into_element(),
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                library_settings().into_element()
            }
        }
        SettingsTab::About => about_settings().into_element(),
    });

    view().gap_4().child(tabs).child(panel)
}

#[cfg(target_os = "windows")]
fn format_time(seconds: u64) -> String {
    let Ok(seconds) = i64::try_from(seconds) else {
        return "未知时间".to_owned();
    };
    chrono::DateTime::from_timestamp(seconds, 0).map_or_else(
        || "未知时间".to_owned(),
        |time| {
            time.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        },
    )
}

#[cfg(target_os = "windows")]
fn format_update_time(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0).map_or_else(
        || "未知时间".to_owned(),
        |time| {
            time.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        },
    )
}

fn format_megabytes(bytes: u64) -> String {
    #[expect(
        clippy::cast_precision_loss,
        reason = "缓存用量仅用于展示一位小数的 MB 文本"
    )]
    let megabytes = bytes as f64 / megabyte() as f64;
    if megabytes < 10.0 {
        format!("{megabytes:.1} MB")
    } else {
        format!("{megabytes:.0} MB")
    }
}

#[cfg(target_os = "windows")]
fn progress_percent(used: u64, limit: u64) -> f32 {
    if limit == 0 {
        return 0.0;
    }
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "进度条只需要 0 到 100 的近似百分比"
    )]
    let percent = (used as f64 / limit as f64 * 100.0) as f32;
    percent.clamp(0.0, 100.0)
}

const fn megabyte() -> u64 {
    1024 * 1024
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "windows")]
    #[test]
    fn update_failure_copy_names_the_read_only_directory() {
        assert_eq!(
            friendly_update_failure("当前目录不可写，请从发布页手动下载新版本"),
            "当前目录不可写，请从发布页手动下载新版本。"
        );
        assert_eq!(
            friendly_update_failure("当前运行方式不支持应用内更新，请从发布页手动下载"),
            "当前安装方式不支持应用内更新，请从发布页手动下载新版本。"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn update_failure_copy_distinguishes_timeout_disk_and_other_windows() {
        assert_eq!(
            friendly_update_failure("下载更新超时"),
            "下载更新超时，请检查网络后重试；已下载的部分会保留。"
        );
        assert_eq!(
            friendly_update_failure("读取更新清单失败：connection reset"),
            "更新信息读取失败，请检查网络后重试。"
        );
        assert_eq!(
            friendly_update_failure("读取续传文件失败：磁盘 I/O 错误"),
            "读取或保存更新文件失败，请检查磁盘后重试。"
        );
        assert_eq!(
            friendly_update_failure("另一个 Genshin-Go 窗口正在安装更新，请关闭其他窗口后重试"),
            "另一个启动器窗口正在更新，请关闭其他窗口后重试。"
        );
        assert_eq!(
            friendly_update_failure("更新文件正被占用，请关闭其他 Genshin-Go 窗口后重试"),
            "另一个启动器窗口正在更新，请关闭其他窗口后重试。"
        );
        assert_eq!(
            friendly_update_failure("未知内部错误 status=500"),
            "更新未完成，请检查网络后重试。"
        );
    }

    #[test]
    fn saved_preference_decides_when_the_override_is_absent() {
        assert!(resolve_auto_refresh(true, None));
        assert!(!resolve_auto_refresh(false, None));
    }

    #[test]
    fn environment_override_beats_the_saved_preference() {
        for disabled in ["off", "none", "false", "0", " OFF "] {
            assert!(
                !resolve_auto_refresh(true, Some(disabled)),
                "{disabled:?} 应关闭自动检查"
            );
            assert!(
                !resolve_auto_refresh(false, Some(disabled)),
                "{disabled:?} 应关闭自动检查"
            );
        }
        for enabled in ["on", "true", "1", "yes"] {
            assert!(
                resolve_auto_refresh(false, Some(enabled)),
                "{enabled:?} 应覆盖已关闭的设置"
            );
        }
    }
}
