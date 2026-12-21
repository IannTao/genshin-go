mod app_update;
mod bridge;
mod library;
mod preferences;
mod startup;
#[cfg(test)]
mod tests;

pub use bridge::NativeSettings;
pub(super) use bridge::{SettingsBridge, mount_notifications};

use super::{DesktopHost, ElevationStatus, LibraryServices};
#[cfg(target_os = "windows")]
use crate::app_update::{AppUpdateService, UpdateFailureKind, UpdatePhase, UpdateState};
use crate::error_text::{
    Notice, danger, local_db, notice_banner, notice_banner_with_id, status_notice,
    status_notice_with_id,
};
#[cfg(target_os = "windows")]
use crate::image_cache::CacheLimit;
use crate::local_db::AppDataDir;
use crate::settings::Settings;
#[cfg(target_os = "windows")]
use genshin_go_core::settings::UpdateChannel;
use genshin_go_core::settings::{
    AppUpdateSettings, LauncherSettings, LogLevel, OnCloseBehavior, ThemePreference, WindowSettings,
};
use genshin_go_ui::components::{
    BadgeTone, ConfirmDialogProps, DisclosureProps, action_button_with, action_row,
    alert_banner_with_id, card_surface, compact_input, confirm_dialog, disclosure_section,
    focusable_button, hairline, pill_badge_with_text_id, reactive_action_button,
    reactive_primary_button_with, segment_button, segmented_control, toggle_switch,
};
use genshin_go_ui::keyboard::{FocusGroup, create_focus_group, register_button_in_group};
use genshin_go_ui::tokens::{ACCENT, BORDER, CONTROL, INK, MUTED_INK, Tone};
use genshin_go_ui::typography::{
    body_text, card_heading, control_text, item_title, meta_text, muted_text,
};
use nsh_base::progress;
use nsh_core::prelude::*;
use std::{path::PathBuf, rc::Rc};

#[cfg(target_os = "windows")]
use self::app_update::{AppUpdateController, update_skip_version};
#[cfg(target_os = "windows")]
use self::library::LibraryController;
pub(super) use self::preferences::PreferencesController;
use self::preferences::{log_level_label, parse_window_size_input};
use self::startup::LoginItemController;

const WINDOW_SIZE_PRESETS: [(&str, &str, u32, u32); 2] = [
    ("window-size-1280x720", "1280 × 720", 1280, 720),
    ("window-size-1920x1080", "1920 × 1080", 1920, 1080),
];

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

/// Copyable handle to the shared `settings.json` writer and the UI mirror of its snapshot.
#[derive(Clone, Copy)]
pub(super) struct SettingsStore {
    module: Stored<Settings>,
    settings: Signal<LauncherSettings>,
    data_dir: Signal<Option<PathBuf>>,
    load_notice: Signal<Option<Notice>>,
    save_error: Signal<Option<Notice>>,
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
    pub(super) fn app_update(self) -> AppUpdateSettings {
        self.settings.get_untracked().updates.app
    }

    /// Reads the administrator-launch preference without subscribing the caller
    /// to settings changes; startup wiring runs inside a spawned task.
    pub(super) fn launch_as_admin(self) -> bool {
        self.settings.get_untracked().startup.launch_as_admin
    }

    pub(super) fn sidebar_collapsed(self) -> bool {
        self.settings.get().appearance.sidebar_collapsed
    }

    pub(super) fn data_dir(self) -> Option<PathBuf> {
        self.data_dir.get_untracked()
    }

    pub(super) fn notice(self) -> Option<Notice> {
        self.save_error.get().or_else(|| self.load_notice.get())
    }

    /// Applies a change to the shared settings and persists it.
    ///
    /// The change is applied to the deep module's authoritative snapshot, so a
    /// copy this store read earlier can never overwrite a background write. The
    /// signal is only updated after a successful write, so a failed save leaves
    /// the UI showing the value that is actually on disk.
    pub(super) fn update(self, change: impl FnOnce(&mut LauncherSettings)) -> bool {
        let module = self.module.get();
        match module.update(change) {
            Ok(next) => {
                let stored = self.settings.try_set(next);
                self.save_error.try_set(None);
                stored
            }
            Err(error) => {
                let message = if module.is_read_only() {
                    error
                } else {
                    format!("设置未保存：{error}")
                };
                self.save_error.try_set(Some(danger(message)));
                false
            }
        }
    }
}

/// Owns the shared runtime services and controllers needed by the Settings page.
#[derive(Clone)]
pub(super) struct SettingsRuntime {
    store: SettingsStore,
    preferences: PreferencesController,
    #[cfg(target_os = "windows")]
    update: Option<AppUpdateController>,
    #[cfg(target_os = "windows")]
    library: Option<LibraryController>,
}

impl SettingsRuntime {
    pub(super) fn new(
        settings: &Settings,
        app_data: &Result<AppDataDir, String>,
        library: Option<LibraryServices>,
    ) -> Self {
        let (data_dir, notice) = match app_data {
            Ok(directory) => (
                Some(directory.root().to_path_buf()),
                settings
                    .notice_message()
                    .map(|notice| Notice::warning(local_db(&notice))),
            ),
            Err(error) => {
                log::warn!("启动器数据目录不可用：{error}");
                (
                    None,
                    Some(Notice::danger(
                        "无法访问启动器数据目录，设置将不会保存；请检查系统权限后重试。",
                    )),
                )
            }
        };
        let store = SettingsStore {
            module: stored(settings.clone()),
            settings: signal(settings.snapshot()),
            data_dir: signal(data_dir),
            load_notice: signal(notice),
            save_error: signal(None),
        };
        let preferences = PreferencesController::new(store);
        #[cfg(target_os = "windows")]
        {
            Self {
                store,
                preferences,
                update: None,
                library: library.map(|services| LibraryController::new(services, store)),
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = library;
            Self { store, preferences }
        }
    }

    /// Attaches the application-update session opened by the shell.
    #[cfg(target_os = "windows")]
    pub(super) fn set_app_update(&mut self, service: Option<AppUpdateService>) {
        self.update = service.map(|service| AppUpdateController::new(service, self.store));
    }

    #[cfg(target_os = "windows")]
    fn update(&self) -> Option<AppUpdateController> {
        self.update.clone()
    }

    pub(super) fn store(&self) -> SettingsStore {
        self.store
    }

    pub(super) fn preferences(&self) -> PreferencesController {
        self.preferences
    }

    /// Returns the loaded encyclopedia pack version for local diagnostics.
    pub(super) fn encyclopedia_version(&self) -> Option<String> {
        #[cfg(target_os = "windows")]
        {
            self.library
                .as_ref()
                .and_then(LibraryController::encyclopedia_version)
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }

    #[cfg(all(target_os = "windows", not(test)))]
    pub(super) fn auto_refresh_if_needed(&self) {
        if let Some(library) = &self.library {
            library.auto_refresh_if_needed();
        }
    }
}
fn settings_card(title: &'static str, description: Option<&'static str>, controls: View) -> View {
    card_surface()
        .gap_2()
        .child(card_heading(title))
        .child(description.map(muted_text))
        .child(controls)
}

/// Stacks settings rows into one card with hairline separators between rows.
fn settings_rows(rows: impl IntoIterator<Item = View>) -> View {
    let mut rows = rows.into_iter();
    let mut container = view().w_full().min_w(px(0.0)).gap_3();
    if let Some(first) = rows.next() {
        container = container.child(first);
        for row in rows {
            container = container.child(hairline()).child(row);
        }
    }
    container
}

/// Builds one labeled settings form row aligned to the shared property-line spine.
fn settings_row(label: &'static str, control: View) -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(muted_text(label).w(px(120.0)).flex_shrink_0())
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .flex_wrap()
                .items_center()
                .child(control),
        )
}

fn settings_tab(
    test_id: &'static str,
    indicator_id: &'static str,
    label: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    action: impl Fn() + 'static,
    group: Option<FocusGroup>,
) -> View {
    let button = view()
        .test_id(test_id)
        .pt_2()
        .gap_2()
        .role(AccessibilityRole::Tab)
        .label(label)
        .cursor_pointer()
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
    register_button_in_group(button, Rc::new(action), None, group).0
}

#[expect(
    clippy::too_many_lines,
    reason = "one settings group keeps presets, custom inputs, launch note, and saved message together"
)]
fn window_size_controls(preferences: PreferencesController) -> View {
    let width_draft = preferences.window_width_draft();
    let height_draft = preferences.window_height_draft();
    let message = preferences.window_size_message();

    let presets = WINDOW_SIZE_PRESETS.map(|(test_id, label, width, height)| {
        let selected = preferences;
        let action = preferences;
        segment_button(
            test_id,
            label,
            move || {
                let current = selected.window_size();
                current.width == width && current.height == height
            },
            move || {
                let next = WindowSettings { width, height }.clamped();
                if action.set_window_size(next) {
                    width_draft.set(next.width.to_string());
                    height_draft.set(next.height.to_string());
                    message.set(Some(Notice::success(format!(
                        "窗口大小已保存为 {} × {}，下次启动应用时生效。",
                        next.width, next.height
                    ))));
                }
            },
        )
    });

    let width_input = compact_input()
        .test_id("window-size-width-input")
        .w(px(112.0))
        .label("窗口宽度（像素）")
        .placeholder("宽")
        .value(move || width_draft.get())
        .on_change(move |value: &str| {
            width_draft.set(value.to_owned());
            message.set(None);
        });
    let height_input = compact_input()
        .test_id("window-size-height-input")
        .w(px(112.0))
        .label("窗口高度（像素）")
        .placeholder("高")
        .value(move || height_draft.get())
        .on_change(move |value: &str| {
            height_draft.set(value.to_owned());
            message.set(None);
        });

    let save_action = preferences;
    let (save_button, _) = action_button_with(
        "保存窗口大小",
        move || match parse_window_size_input(
            &width_draft.get_untracked(),
            &height_draft.get_untracked(),
        ) {
            Ok((next, clamped)) => {
                if save_action.set_window_size(next) {
                    width_draft.set(next.width.to_string());
                    height_draft.set(next.height.to_string());
                    let text = if clamped {
                        format!(
                            "窗口大小已按允许范围调整为 {} × {} 并保存，下次启动应用时生效。",
                            next.width, next.height
                        )
                    } else {
                        format!(
                            "窗口大小已保存为 {} × {}，下次启动应用时生效。",
                            next.width, next.height
                        )
                    };
                    message.set(Some(Notice::success(text)));
                }
            }
            Err(reason) => {
                message.set(Some(Notice::danger(format!(
                    "{reason}，请输入整数像素（例如 1920 × 1080）。"
                ))));
            }
        },
        None,
    );
    let save_button = save_button.test_id("window-size-save");

    view()
        .test_id("settings-window-size")
        .w_full()
        .min_w(px(0.0))
        .gap_2()
        .child(segmented_control(presets))
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(muted_text("自定义"))
                .child(muted_text("宽"))
                .child(width_input)
                .child(muted_text("高"))
                .child(height_input)
                .child(save_button),
        )
        .child(
            muted_text(
                "默认 1920 × 1080，最小 760 × 600；保存后下次启动应用时生效，屏幕工作区较小时窗口会自动适配。",
            )
            .test_id("window-size-note"),
        )
        .child(dynamic(move || {
            message
                .get()
                .as_ref()
                .map(|notice| notice_banner_with_id("window-size-message", notice))
        }))
}

#[expect(
    clippy::too_many_lines,
    reason = "one startup and permissions card keeps login item, window size, and administrator controls together"
)]
fn startup_settings_card(
    preferences: PreferencesController,
    desktop: Option<Rc<dyn DesktopHost>>,
) -> View {
    let login = LoginItemController::new(desktop.clone());
    login.mount();

    let refresh_action = login.clone();
    let refresh_enabled = login.clone();
    let (refresh_button, _) = action_button_with(
        "刷新状态",
        move || refresh_action.request_refresh(),
        Some(Rc::new(move || !refresh_enabled.is_busy())),
    );
    let refresh_button = refresh_button.test_id("startup-login-refresh");

    let toggle_state = login.clone();
    let toggle_action = login.clone();
    let login_toggle = toggle_switch(
        "startup-launch-at-login",
        "开机自启",
        move || toggle_state.enabled(),
        move || toggle_action.toggle(),
    )
    .0;
    let login_status = login.clone();

    let toggle_desktop = desktop.clone();
    let admin_toggle = toggle_switch(
        "startup-launch-as-admin",
        "以管理员身份启动",
        move || preferences.launch_as_admin_enabled(),
        move || {
            let enabled = !preferences.launch_as_admin_enabled();
            preferences.set_launch_as_admin(enabled, toggle_desktop.as_deref());
        },
    )
    .0;
    let status_desktop = desktop.clone();
    let restart_desktop = desktop;
    let restart_enabled = preferences;
    let restart_status = restart_desktop.clone();
    let (restart_button, _) = action_button_with(
        "以管理员身份重启",
        move || preferences.retry_launch_as_admin(restart_desktop.as_deref()),
        Some(Rc::new(move || {
            // Read every input before combining: the preference and the request
            // phase are separate signals, so short-circuiting while disabled
            // would skip the phase subscription and leave the button stale
            // after a declined request.
            let enabled = restart_enabled.launch_as_admin_enabled();
            let busy = restart_enabled.launch_as_admin_busy();
            let standard = restart_status
                .as_deref()
                .is_some_and(|host| host.elevation_status() == ElevationStatus::Standard);
            enabled && !busy && standard
        })),
    );
    let restart_button = restart_button.test_id("startup-admin-restart");

    let startup_rows = settings_rows([
        settings_row(
            "启动后行为",
            view()
                .test_id("startup-after-launch")
                .child(body_text("显示首页").text_color(INK)),
        ),
        view()
            .w_full()
            .min_w(px(0.0))
            .gap_2()
            .child(settings_row(
                "关闭窗口时",
                segmented_control([
                    segment_button(
                        "startup-close-quit",
                        "退出应用",
                        move || preferences.close_behavior() == OnCloseBehavior::Quit,
                        move || {
                            preferences.set_close_behavior(OnCloseBehavior::Quit);
                        },
                    ),
                    segment_button(
                        "startup-close-tray",
                        "最小化到托盘",
                        move || preferences.close_behavior() == OnCloseBehavior::Tray,
                        move || {
                            preferences.set_close_behavior(OnCloseBehavior::Tray);
                        },
                    ),
                ]),
            ))
            .child(muted_text(move || match preferences.close_behavior() {
                OnCloseBehavior::Quit => "关闭主窗口即结束应用。".to_owned(),
                OnCloseBehavior::Tray => {
                    "关闭主窗口会隐藏到托盘，可在托盘菜单恢复或退出。".to_owned()
                }
            })),
        settings_row("窗口大小", window_size_controls(preferences)),
        view()
            .w_full()
            .min_w(px(0.0))
            .gap_2()
            .child(settings_row("开机自启", login_toggle))
            .child(dynamic(move || match login_status.message() {
                Some(notice) => {
                    Some(notice_banner_with_id("startup-login-status", &notice).into_element())
                }
                None => Some(
                    muted_text(login_status.status_text().to_owned())
                        .test_id("startup-login-status")
                        .into_element(),
                ),
            }))
            .child(action_row().child(refresh_button))
            .child(meta_text(
                "切换回窗口或点击“刷新状态”时会重新读取系统登录项。",
            )),
    ]);

    let admin_section = view()
        .w_full()
        .min_w(px(0.0))
        .gap_3()
        .child(item_title("管理员权限"))
        .child(muted_text(
            "手动启动时若当前不是管理员，会通过 Windows UAC 提权重启；适合写入 Program Files 下的游戏目录。",
        ))
        .child(settings_row("以管理员身份启动", admin_toggle))
        .child(dynamic(move || match preferences.launch_as_admin_notice() {
            Some(notice) => Some(
                notice_banner_with_id("startup-admin-status", &notice).into_element(),
            ),
            None => Some(
                muted_text(preferences.launch_as_admin_status_text(status_desktop.as_deref()))
                    .test_id("startup-admin-status")
                    .into_element(),
            ),
        }))
        .child(action_row().child(restart_button));

    let learn_more = disclosure_section(
        DisclosureProps {
            toggle_test_id: "settings-startup-learn-more-toggle",
            content_test_id: "settings-startup-learn-more",
            title: "了解更多".into(),
            summary: None,
            default_open: false,
        },
        || {
            view()
                .w_full()
                .min_w(px(0.0))
                .gap_2()
                .child(item_title("开机自启"))
                .child(muted_text(
                    "隔离数据目录或开发宿主下不会注册系统登录项，需在真实数据目录的打包独立应用中使用。",
                ))
                .child(item_title("管理员权限"))
                .child(muted_text(
                    "手动启动会保留原命令行参数与工作目录；已是管理员时不会重复提示，UAC 被拒绝或失败时保留当前普通权限实例且不会自动反复弹窗。",
                ))
                .child(muted_text(
                    "开机自启登录项本身不提权：登录启动时保持普通权限，不会在登录时弹出 UAC；手动启动或点击“以管理员身份重启”才会请求管理员权限。游戏修复失败时的“以管理员身份重启启动器”提示与此开关共用同一套提权逻辑。",
                ))
        },
    );

    settings_card(
        "启动与窗口",
        None,
        view()
            .w_full()
            .min_w(px(0.0))
            .gap_3()
            .child(startup_rows)
            .child(hairline())
            .child(admin_section)
            .child(learn_more),
    )
    .test_id("settings-card-startup")
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "one shared desktop handle is cloned into each card's static action closures"
)]
fn general_settings(
    preferences: PreferencesController,
    desktop: Option<Rc<dyn DesktopHost>>,
    encyclopedia_version: Option<String>,
) -> View {
    view()
        .test_id("settings-general")
        .gap_3()
        .child(dynamic(move || {
            preferences
                .notice()
                .as_ref()
                .map(|notice| notice_banner_with_id("settings-notice", notice))
        }))
        .child(
            settings_card(
                "外观与界面",
                None,
                settings_rows([
                    settings_row(
                        "界面主题",
                        segmented_control([
                            segment_button(
                                "theme-option-system",
                                "跟随系统",
                                move || preferences.theme_preference() == ThemePreference::System,
                                move || preferences.set_theme(ThemePreference::System),
                            ),
                            segment_button(
                                "theme-option-light",
                                "浅色",
                                move || preferences.theme_preference() == ThemePreference::Light,
                                move || preferences.set_theme(ThemePreference::Light),
                            ),
                            segment_button(
                                "theme-option-dark",
                                "深色",
                                move || preferences.theme_preference() == ThemePreference::Dark,
                                move || preferences.set_theme(ThemePreference::Dark),
                            ),
                        ]),
                    ),
                    settings_row(
                        "左侧导航",
                        segmented_control([
                            segment_button(
                                "sidebar-option-expanded",
                                "展开",
                                move || !preferences.is_collapsed(),
                                move || preferences.set_sidebar_collapsed(false),
                            ),
                            segment_button(
                                "sidebar-option-collapsed",
                                "仅图标",
                                move || preferences.is_collapsed(),
                                move || preferences.set_sidebar_collapsed(true),
                            ),
                        ]),
                    ),
                    settings_row(
                        "语言",
                        view()
                            .test_id("settings-language")
                            .child(body_text("简体中文").text_color(INK)),
                    ),
                ]),
            )
            .test_id("settings-card-appearance"),
        )
        .child(startup_settings_card(preferences, desktop.clone()))
        .child(data_cache_card(
            preferences,
            desktop.as_ref(),
            encyclopedia_version.as_deref(),
        ))
        .child(advanced_settings_card(preferences, desktop))
}

fn data_cache_card(
    preferences: PreferencesController,
    desktop: Option<&Rc<dyn DesktopHost>>,
    encyclopedia_version: Option<&str>,
) -> View {
    let logs = preferences.logs_dir();
    let open_data_desktop = desktop.cloned();
    let (open_button, _) = action_button_with(
        "打开数据目录",
        move || preferences.open_data_directory(open_data_desktop.as_deref()),
        None,
    );
    let open_button = open_button.test_id("settings-open-data-directory");

    let open_logs_desktop = desktop.cloned();
    let open_logs_button = log_directory_button("settings-open-log-directory", move || {
        preferences.open_log_directory_in_data(open_logs_desktop.as_deref());
    });

    let encyclopedia_version = encyclopedia_version.map(str::to_owned);
    let export_busy = preferences;
    let (export_button, _) = action_button_with(
        "导出诊断包",
        move || preferences.export_diagnostics(encyclopedia_version.clone()),
        Some(Rc::new(move || !export_busy.is_export_busy())),
    );
    let export_button = export_button.test_id("settings-export-diagnostics");

    settings_card(
        "数据与缓存",
        Some("数据目录包含数据库、缓存与日志，仅保存在本机。"),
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
                            body_text(preferences.database_size_text()).tabular_nums()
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
            .child(status_notice_with_id(
                "settings-data-message",
                preferences.data_message_signal(),
            )),
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "one card keeps the advanced toggle, log level, log folder, and reset dialog together"
)]
fn advanced_settings_card(
    preferences: PreferencesController,
    desktop: Option<Rc<dyn DesktopHost>>,
) -> View {
    let toggle = reactive_action_button(
        move || {
            if preferences.advanced_expanded() {
                "收起高级选项"
            } else {
                "展开高级选项"
            }
        },
        move || preferences.toggle_advanced(),
    )
    .test_id("settings-advanced-toggle")
    .accessibility_state(move || AccessibilityState {
        expanded: Some(preferences.advanced_expanded()),
        ..Default::default()
    });

    settings_card(
        "高级选项",
        None,
        view()
            .gap_2()
            .child(toggle)
            .child(dynamic(move || {
                if !preferences.advanced_expanded() {
                    return None;
                }
                let logs_desktop = desktop.clone();
                Some(
                    view()
                        .w_full()
                        .min_w(px(0.0))
                        .gap_2()
                        .child(muted_text("日志级别"))
                        .child(segmented_control([
                            log_level_button(
                                preferences,
                                LogLevel::Error,
                                "log-level-error",
                                "错误",
                            ),
                            log_level_button(
                                preferences,
                                LogLevel::Warn,
                                "log-level-warn",
                                "警告",
                            ),
                            log_level_button(
                                preferences,
                                LogLevel::Info,
                                "log-level-info",
                                "信息",
                            ),
                            log_level_button(
                                preferences,
                                LogLevel::Debug,
                                "log-level-debug",
                                "调试",
                            ),
                        ]))
                        .child(
                            muted_text(move || {
                                format!(
                                    "当前：{}。开发调试时可用环境变量覆盖此设置。",
                                    log_level_label(preferences.log_level())
                                )
                            })
                            .test_id("settings-log-level-note"),
                        )
                        .child(
                            view()
                                .test_id("settings-advanced-message")
                                .w_full()
                                .min_w(px(0.0))
                                .style_when(
                                    move || preferences.advanced_message().is_empty(),
                                    Styled::hidden,
                                )
                                .child(muted_text(move || preferences.advanced_message())),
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
                                    move || {
                                        preferences.open_log_directory_in_advanced(
                                            logs_desktop.as_deref(),
                                        );
                                    },
                                ))
                                .child(reset_update_button(preferences)),
                        )
                        .child(
                            muted_text("重置更新状态只清除更新状态文件；已下载的安装包、数据库、日志与游戏文件都不受影响。正在下载时请在下载结束后再重置。"),
                        )
                        .child(reset_update_dialog(preferences)),
                )
            })),
    )
}

fn log_directory_button(test_id: &'static str, open: impl Fn() + 'static) -> View {
    let (button, _) = action_button_with("打开日志文件夹", open, None);
    button.test_id(test_id)
}

fn reset_update_button(preferences: PreferencesController) -> View {
    let (button, button_handle) = focusable_button("重置更新状态", move |_| {
        preferences.request_reset_update();
    });
    preferences.set_advanced_reset_handle(button_handle);
    button.test_id("settings-reset-update-state")
}

fn reset_update_dialog(preferences: PreferencesController) -> impl IntoElement {
    dynamic(move || {
        if !preferences.confirming_reset_update() {
            return None;
        }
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
                accept_label: "重置更新状态".into(),
                destructive: false,
                restore_to: preferences.advanced_reset_restore_target(),
            },
            move || preferences.cancel_reset_update(),
            move || preferences.confirm_reset_update(),
        ))
    })
}

fn log_level_button(
    preferences: PreferencesController,
    level: LogLevel,
    test_id: &'static str,
    label: &'static str,
) -> genshin_go_ui::components::SegmentButton {
    segment_button(
        test_id,
        label,
        move || preferences.log_level() == level,
        move || {
            preferences.set_log_level(level);
        },
    )
}

#[cfg(target_os = "windows")]
fn update_notes_toggle(update: &AppUpdateController) -> View {
    let label = if update.notes_expanded() {
        "收起更新说明"
    } else {
        "展开更新说明"
    };
    let controller = update.clone();
    let (button, _) = action_button_with(label, move || controller.toggle_notes(), None);
    button.test_id("update-notes-toggle")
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
    button.test_id(test_id)
}

#[cfg(target_os = "windows")]
fn update_skip_button(update: &AppUpdateController, state: &UpdateState) -> Option<View> {
    let version = update_skip_version(state)?;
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
    update: &AppUpdateController,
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
                .failure
                .is_some_and(UpdateFailureKind::requires_release) =>
        {
            let update = update.clone();
            row = row.child(update_action_button(
                "update-open-release",
                "打开发布页",
                move || {
                    update.open_release(desktop.as_deref());
                },
            ));
            any = true;
        }
        _ => {}
    }
    any.then_some(row)
}

#[cfg(target_os = "windows")]
fn update_progress(update: &AppUpdateController) -> impl IntoElement {
    let update = update.clone();
    dynamic(move || {
        let current = update.state();
        if current.phase != UpdatePhase::Downloading {
            return None;
        }
        let total = current.total_bytes.unwrap_or(0);
        let progress_update = update.clone();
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
                        .value(move || {
                            progress_percent(progress_update.state().downloaded_bytes, total)
                        })
                        .track_style(|style| style.h(px(8.0)).w_full().rounded(px(2.0)).bg(CONTROL))
                        .indicator_style(|style| style.bg(ACCENT).rounded(px(2.0)))
                        .w_full(),
                ),
        )
    })
}

#[cfg(target_os = "windows")]
fn beta_channel_dialog(update: &AppUpdateController) -> impl IntoElement {
    let update = update.clone();
    dynamic(move || {
        if !update.confirming_beta() {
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
                restore_to: update.beta_restore_target(),
            },
            move || cancel.cancel_beta_switch(),
            move || accept.confirm_beta_switch(),
        ))
    })
}

#[cfg(target_os = "windows")]
fn rollback_dialog(update: &AppUpdateController) -> impl IntoElement {
    let update = update.clone();
    dynamic(move || {
        if !update.confirming_rollback() {
            return None;
        }
        let previous = update.state().previous_version.clone().unwrap_or_default();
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
                accept_label: "回滚".into(),
                destructive: false,
                restore_to: update.rollback_restore_target(),
            },
            move || cancel.cancel_rollback(),
            move || accept.confirm_rollback(),
        ))
    })
}

#[cfg(target_os = "windows")]
fn rollback_card(update: &AppUpdateController) -> impl IntoElement {
    let update = update.clone();
    dynamic(move || {
        let previous = update.rollback_version()?;
        let confirming = update.clone();
        Some(settings_card(
            "版本回滚",
            None,
            view().w_full().min_w(px(0.0)).gap_2().child({
                let (rollback_button, rollback_handle) =
                    focusable_button(format!("回滚到 {previous}"), move |_| {
                        confirming.request_rollback();
                    });
                update.set_rollback_handle(rollback_handle);
                action_row().child(rollback_button.test_id("update-rollback"))
            }),
        ))
    })
}

#[cfg(target_os = "windows")]
#[expect(
    clippy::too_many_lines,
    reason = "one card keeps version, channel, status, progress, notes, and update actions together"
)]
fn app_update_card(update: &AppUpdateController, desktop: Option<Rc<dyn DesktopHost>>) -> View {
    let current_version = crate::app_version::version();
    let auto_state = update.clone();
    let auto_action = update.clone();
    let auto_check = toggle_switch(
        "update-auto-check",
        "应用自动检查",
        move || auto_state.auto_check(),
        move || auto_action.toggle_auto_check(),
    )
    .0;
    let switch_update = update.clone();
    let check_enabled = update.clone();
    let check_enabled: Rc<dyn Fn() -> bool> = Rc::new(move || check_enabled.check_enabled());
    let (check_button, _) = action_button_with(
        "检查更新",
        move || switch_update.check(),
        Some(check_enabled),
    );
    let check_button = check_button.test_id("update-check");
    let stable_state = update.clone();
    let stable_action = update.clone();
    let beta_state = update.clone();
    let beta_action = update.clone();
    let notes = update.clone();
    let actions = update.clone();
    let status_update = update.clone();
    let message_update = update.clone();

    settings_card(
        "应用更新",
        None,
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
                            move || stable_state.channel() == UpdateChannel::Stable,
                            move || stable_action.request_channel(UpdateChannel::Stable),
                        ),
                        segment_button(
                            "update-channel-beta",
                            "体验版",
                            move || beta_state.channel() == UpdateChannel::Beta,
                            move || beta_action.request_channel(UpdateChannel::Beta),
                        )
                        .with_handle_cell(update.beta_handle()),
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
                body_text(move || status_update.status_text())
                    .tabular_nums()
                    .test_id("update-status")
                    .w_full()
                    .min_w(px(0.0))
                    .text_color(INK),
            )
            .child(update_progress(update))
            .child(dynamic(move || {
                let current = notes.state();
                let text = current.notes.as_deref()?.trim();
                if text.is_empty() {
                    return None;
                }
                let expanded = notes.notes_expanded();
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
                update_actions(&actions, desktop.clone(), &actions.state())
            }))
            .child(dynamic(move || {
                let message = message_update.message();
                view()
                    .test_id("update-message")
                    .child(message.as_ref().map(notice_banner))
            }))
            .child(action_row().child(check_button))
            .child(beta_channel_dialog(update)),
    )
}

#[cfg(target_os = "windows")]
fn updates_settings(
    update: Option<&AppUpdateController>,
    desktop: Option<Rc<dyn DesktopHost>>,
) -> View {
    let card = match update {
        Some(update) => app_update_card(update, desktop),
        None => settings_card(
            "应用更新",
            Some("当前环境无法读取应用更新状态。"),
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
        Some("资料包会自动检查更新；需要立即检查时，可在资料库手动检查。"),
        view().w_full().min_w(px(0.0)).child(muted_text(
            "资料包自动检查开关位于「资料库」页，更新下载也只在资料库触发。",
        )),
    ))
}

#[cfg(not(target_os = "windows"))]
fn updates_settings_without_service(preferences: PreferencesController) -> View {
    view()
        .test_id("settings-updates")
        .gap_3()
        .child(settings_card(
            "应用更新",
            Some("应用更新由 Windows 桌面版提供。"),
            view().child(
                body_text(format!("当前版本 {}", crate::app_version::version()))
                    .tabular_nums()
                    .test_id("update-version")
                    .text_color(INK),
            ),
        ))
        .child(settings_card(
            "游戏资料包",
            Some("资料包会自动检查更新；需要立即检查时，可在资料库手动检查。"),
            view(),
        ))
        .child(muted_text(move || {
            if preferences.app_auto_check() {
                "已开启应用自动检查。"
            } else {
                "已关闭应用自动检查。"
            }
            .to_owned()
        }))
}

#[cfg(target_os = "windows")]
fn library_settings(library: &LibraryController) -> View {
    view()
        .test_id("settings-library")
        .gap_3()
        .child(encyclopedia_card(library))
        .child(image_cache_card(library))
}

#[cfg(target_os = "windows")]
#[expect(
    clippy::too_many_lines,
    reason = "one card keeps the pack status, update controls and reset explanation together"
)]
fn encyclopedia_card(library: &LibraryController) -> View {
    let auto_state = library.clone();
    let auto_action = library.clone();
    let auto_check = toggle_switch(
        "encyclopedia-auto-check",
        "资料包自动检查",
        move || auto_state.encyclopedia_auto_check(),
        move || auto_action.toggle_encyclopedia_auto_check(),
    )
    .0;
    let refresh_label = library.clone();
    let refresh_action = library.clone();
    let refresh_enabled = library.clone();
    let refresh_button = reactive_primary_button_with(
        move || {
            if refresh_label.refreshing() {
                "正在检查更新…".to_owned()
            } else {
                "检查更新".to_owned()
            }
        },
        move || refresh_action.refresh(),
        Some(Rc::new(move || !refresh_enabled.refreshing())),
    )
    .0
    .test_id("encyclopedia-refresh");
    let reset_action = library.clone();
    let reset_enabled = library.clone();
    let (reset_button, reset_handle) = action_button_with(
        "重置资料包缓存",
        move || reset_action.confirm_reset_encyclopedia(),
        Some(Rc::new(move || reset_enabled.reset_enabled())),
    );
    library.set_reset_handle(reset_handle);
    let reset_button = reset_button.test_id("encyclopedia-reset");
    let version_state = library.clone();
    let source_state = library.clone();
    let checked_state = library.clone();
    let warning_state = library.clone();

    settings_card(
        "游戏资料包",
        None,
        view()
            .w_full()
            .min_w(px(0.0))
            .gap_2()
            .child(detail_row(
                "当前资料版本",
                "encyclopedia-version",
                move || {
                    version_state
                        .status()
                        .map_or_else(|| "不可用".to_owned(), |status| status.game_version)
                },
            ))
            .child(detail_row(
                "当前来源",
                "encyclopedia-source",
                move || {
                    source_state.status().map_or_else(
                        || "不可用".to_owned(),
                        |status| status.source.label().into(),
                    )
                },
            ))
            .child(detail_row(
                "上次检查",
                "encyclopedia-checked-at",
                move || {
                    checked_state
                        .status()
                        .and_then(|status| status.checked_at)
                        .map_or_else(|| "尚未检查".to_owned(), format_time)
                },
            ))
            .child(dynamic(move || {
                warning_state
                    .status()
                    .and_then(|status| status.warning)
                    .map(|warning| {
                        alert_banner_with_id("encyclopedia-warning", Tone::Warning, warning)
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
            .child(action_row().child(refresh_button).child(reset_button))
            .child(muted_text(
                "重置会删除已下载的资料包并回退到内置资料，不影响你的游戏记录与图片缓存。",
            ))
            .child(status_notice(library.refresh_message_signal()))
            .child(when(
                {
                    let dialog_check = library.clone();
                    move || dialog_check.confirming_reset()
                },
                {
                    let dialog_library = library.clone();
                    move || reset_encyclopedia_dialog(&dialog_library)
                },
            )),
    )
}

#[cfg(target_os = "windows")]
fn reset_encyclopedia_dialog(library: &LibraryController) -> nsh_core::element::Dialog {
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
            accept_label: "重置资料包缓存".into(),
            destructive: true,
            restore_to: library.reset_restore_target(),
        },
        move || cancel.cancel_reset_encyclopedia(),
        move || accept.perform_reset_encyclopedia(),
    )
}

#[cfg(target_os = "windows")]
fn image_cache_card(library: &LibraryController) -> View {
    let clear_action = library.clone();
    let clear_enabled = library.clone();
    let (clear_button, _) = action_button_with(
        "清理图片缓存",
        move || clear_action.clear_cache(),
        Some(Rc::new(move || clear_enabled.used_bytes() > 0)),
    );
    let clear_button = clear_button.test_id("image-cache-clear");
    let limit_row = view()
        .flex_row()
        .child(segmented_control(CACHE_LIMIT_OPTIONS.map(
            |(target, test_id, label)| {
                let limit_state = library.clone();
                let set_limit = library.clone();
                segment_button(
                    test_id,
                    label,
                    move || limit_state.limit() == target,
                    move || set_limit.set_limit(target),
                )
            },
        )));
    let used_text = library.clone();
    let limit_text = library.clone();
    let used_progress = library.clone();
    let limit_progress = library.clone();

    settings_card(
        "图片缓存",
        None,
        view()
            .w_full()
            .min_w(px(0.0))
            .gap_2()
            .child(
                control_text(move || {
                    let used = used_text.used_bytes();
                    let limit = limit_text.limit().megabytes().saturating_mul(megabyte());
                    format!(
                        "已用 {} / {}",
                        format_megabytes(used),
                        format_megabytes(limit)
                    )
                })
                .tabular_nums(),
            )
            .child(
                view().test_id("image-cache-progress").w_full().child(
                    progress()
                        .value(move || {
                            let limit = limit_progress
                                .limit()
                                .megabytes()
                                .saturating_mul(megabyte());
                            progress_percent(used_progress.used_bytes(), limit)
                        })
                        .track_style(|style| style.h(px(8.0)).w_full().rounded(px(2.0)).bg(CONTROL))
                        .indicator_style(|style| style.bg(ACCENT).rounded(px(2.0)))
                        .w_full(),
                ),
            )
            .child(muted_text("缓存空间上限"))
            .child(limit_row)
            .child(action_row().child(clear_button))
            .child(status_notice(library.cache_message_signal())),
    )
}

#[cfg(not(target_os = "windows"))]
fn library_settings() -> View {
    view().test_id("settings-library").child(settings_card(
        "游戏资料包",
        Some("游戏资料包与图片缓存由 Windows 桌面版提供。"),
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
            Some("本地优先的原神记录与养成工作台：祈愿、成就、背包与养成数据保存在本机，无需登录即可使用。"),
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
            Some("本应用的部分游戏资料与组件参考了以下社区项目，感谢原作者与贡献者；未标注许可的项目仅作数据来源致谢。"),
            view()
                .w_full()
                .min_w(px(0.0))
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
                .child(item_title(entry.name).flex_1().min_w(px(0.0)))
                .child(pill_badge_with_text_id(
                    entry.badge_test_id,
                    entry.badge,
                    tone,
                )),
        )
        .child(meta_text(entry.description))
}

pub(super) fn settings_page(
    preferences: PreferencesController,
    runtime: SettingsRuntime,
    desktop: Option<Rc<dyn DesktopHost>>,
) -> View {
    let tab = signal(SettingsTab::General);
    let tab_group = create_focus_group();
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
                    tab_group,
                ))
                .child(settings_tab(
                    "settings-tab-update",
                    "settings-tab-indicator-update",
                    "更新",
                    move || tab.get() == SettingsTab::Updates,
                    move || tab.set(SettingsTab::Updates),
                    tab_group,
                ))
                .child(settings_tab(
                    "settings-tab-library",
                    "settings-tab-indicator-library",
                    "资料库",
                    move || tab.get() == SettingsTab::Library,
                    move || tab.set(SettingsTab::Library),
                    tab_group,
                ))
                .child(settings_tab(
                    "settings-tab-about",
                    "settings-tab-indicator-about",
                    "关于",
                    move || tab.get() == SettingsTab::About,
                    move || tab.set(SettingsTab::About),
                    tab_group,
                )),
        )
        .child(hairline());

    let panel = dynamic(move || match tab.get() {
        SettingsTab::General => {
            general_settings(preferences, desktop.clone(), runtime.encyclopedia_version())
                .into_element()
        }
        SettingsTab::Updates => {
            #[cfg(target_os = "windows")]
            {
                updates_settings(runtime.update().as_ref(), desktop.clone()).into_element()
            }
            #[cfg(not(target_os = "windows"))]
            {
                updates_settings_without_service(preferences).into_element()
            }
        }
        SettingsTab::Library => {
            #[cfg(target_os = "windows")]
            {
                match runtime.library.as_ref() {
                    Some(library) => library_settings(library).into_element(),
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
