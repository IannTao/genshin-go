use super::{
    ACCENT, BORDER, CARD, CONTROL, INK, LibraryServices, MUTED_INK, PRIMARY_BG, PRIMARY_INK,
    WorkbenchAppearance, segment_button, segmented_control,
};
#[cfg(target_os = "windows")]
use crate::{
    encyclopedia::{Encyclopedia, RefreshOutcome, Status},
    image_cache::{CacheLimit, ImageCache},
};
use nsh_base::progress;
use nsh_core::prelude::*;
use std::rc::Rc;

#[cfg(target_os = "windows")]
const CACHE_LIMIT_OPTIONS: [(CacheLimit, &str, &str); 4] = [
    (CacheLimit::Mb128, "image-cache-limit-128", "128 MB"),
    (CacheLimit::Mb256, "image-cache-limit-256", "256 MB"),
    (CacheLimit::Mb512, "image-cache-limit-512", "512 MB"),
    (CacheLimit::Mb1024, "image-cache-limit-1024", "1 GB"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Appearance,
    Library,
    About,
}

/// Owns the shared runtime services needed by the Settings page.
#[derive(Clone)]
pub(super) struct SettingsRuntime {
    #[cfg(target_os = "windows")]
    library: Option<LibraryRuntime>,
}

impl SettingsRuntime {
    pub(super) fn new(library: Option<LibraryServices>) -> Self {
        #[cfg(target_os = "windows")]
        {
            Self {
                library: library.map(LibraryRuntime::open),
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = library;
            Self {}
        }
    }

    #[cfg(all(target_os = "windows", not(test)))]
    pub(super) fn auto_refresh_if_needed(&self) {
        if let Some(library) = &self.library {
            library.auto_refresh();
        }
    }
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
        }
    }

    #[cfg(not(test))]
    fn auto_refresh(&self) {
        let enabled = std::env::var("GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH").map_or(true, |value| {
            !matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "off" | "none" | "false" | "0"
            )
        });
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
}

fn settings_card(title: &'static str, description: &'static str, controls: View) -> View {
    view()
        .p_4()
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .gap_2()
        .child(
            text(title)
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(INK),
        )
        .child(text(description).text_size(px(13.0)).text_color(MUTED_INK))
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
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            ..Default::default()
        })
        .hover(|style| style.bg(CONTROL))
        .child(
            text(label)
                .px_3()
                .text_size(px(14.0))
                .text_color(move || if selected() { INK } else { MUTED_INK })
                .style_when(selected, |style| style.font_weight(FontWeight::SEMIBOLD)),
        )
        .child(
            view()
                .test_id(indicator_id)
                .h(px(3.0))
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

fn appearance_settings(appearance: WorkbenchAppearance) -> View {
    view()
        .test_id("settings-appearance")
        .gap_3()
        .child(settings_card(
            "界面主题",
            "选择浅色或深色。顶栏与此处反映同一主题状态。",
            view().flex_row().child(segmented_control([
                segment_button(
                    "theme-option-light",
                    "浅色",
                    move || !WorkbenchAppearance::is_dark(),
                    move || WorkbenchAppearance::set_dark(false),
                ),
                segment_button(
                    "theme-option-dark",
                    "深色",
                    WorkbenchAppearance::is_dark,
                    move || WorkbenchAppearance::set_dark(true),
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
}

#[cfg(target_os = "windows")]
fn library_settings(library: &LibraryRuntime) -> View {
    view()
        .test_id("settings-library")
        .gap_3()
        .child(encyclopedia_card(library))
        .child(image_cache_card(library))
}

#[cfg(target_os = "windows")]
fn encyclopedia_card(library: &LibraryRuntime) -> View {
    let refresh = library.clone();
    let refreshing = library.refreshing;
    let refresh_message = library.refresh_message;
    let status = library.status;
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
        .child(
            text(move || {
                if refreshing.get() {
                    "正在检查更新…".to_owned()
                } else {
                    "检查更新".to_owned()
                }
            })
            .text_size(px(14.0)),
        );
    let refresh_button = genshin_go_ui::keyboard::register_button(
        refresh_button,
        Rc::new(move || refresh.refresh()),
        Some(Rc::new(move || !refreshing.get())),
    )
    .0;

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
                            .child(text(warning).text_size(px(13.0)).text_color(INK))
                    })
            }))
            .child(refresh_button)
            .child(
                text(move || refresh_message.get())
                    .text_size(px(13.0))
                    .text_color(MUTED_INK),
            ),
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
    let (clear_button, _) =
        super::action_button_with("清理图片缓存", move || clear.clear_cache(), None);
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
            .child(text(move || {
                format!(
                    "已用 {} / {}",
                    format_megabytes(used_bytes.get()),
                    format_megabytes(active_limit())
                )
            }))
            .child(
                view().test_id("image-cache-progress").w_full().child(
                    progress()
                        .value(move || progress_percent(used_bytes.get(), active_limit()))
                        .track_style(|style| style.h(px(8.0)).w_full().rounded(px(4.0)).bg(CONTROL))
                        .indicator_style(|style| style.bg(ACCENT).rounded(px(4.0)))
                        .w_full(),
                ),
            )
            .child(
                text("缓存空间上限")
                    .text_size(px(13.0))
                    .text_color(MUTED_INK),
            )
            .child(limit_row)
            .child(clear_button)
            .child(
                text(move || cache_message.get())
                    .text_size(px(13.0))
                    .text_color(MUTED_INK),
            ),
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
        .child(
            text(label)
                .text_size(px(13.0))
                .text_color(MUTED_INK)
                .w(px(96.0)),
        )
        .child(view().test_id(test_id).child(text(value)))
}

fn about_settings() -> View {
    view()
        .test_id("settings-about")
        .gap_3()
        .child(settings_card(
            "Genshin Go",
            "本地优先的原神记录与养成工作台：祈愿、成就、背包与养成数据保存在本机，无需登录即可使用。",
            view().child(
                view()
                    .test_id("about-version")
                    .child(text(format!("版本 {}", env!("CARGO_PKG_VERSION"))))
                    .text_size(px(13.0))
                    .text_color(MUTED_INK),
            ),
        ))
        .child(settings_card(
            "开源许可与数据致谢",
            "游戏资料与协议定义来自以下 MIT 许可项目，感谢原作者与贡献者。",
            view()
                .gap_3()
                .child(license_entry(
                    "theBowja/genshin-db",
                    "游戏资料包的简体中文资料与成就版本数据。",
                ))
                .child(license_entry(
                    "auto-artifactarium",
                    "内置抓包的协议定义与登录解密支持。",
                )),
        ))
}

fn license_entry(name: &'static str, description: &'static str) -> View {
    view()
        .gap_1()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(text(name).font_weight(FontWeight::BOLD))
                .child(
                    text("MIT License")
                        .text_size(px(12.0))
                        .text_color(MUTED_INK),
                ),
        )
        .child(text(description).text_size(px(13.0)).text_color(MUTED_INK))
}

pub(super) fn settings_page(appearance: WorkbenchAppearance, runtime: SettingsRuntime) -> View {
    let tab = signal(SettingsTab::Appearance);
    let tabs = view()
        .test_id("settings-tabs")
        .child(
            view()
                .role(AccessibilityRole::Tablist)
                .flex_row()
                .flex_wrap()
                .gap_4()
                .child(settings_tab(
                    "settings-tab-appearance",
                    "settings-tab-indicator-appearance",
                    "外观",
                    move || tab.get() == SettingsTab::Appearance,
                    move || tab.set(SettingsTab::Appearance),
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
        .child(view().h(px(1.0)).w_full().bg(BORDER));

    let panel = dynamic(move || match tab.get() {
        SettingsTab::Appearance => appearance_settings(appearance).into_element(),
        SettingsTab::Library => {
            #[cfg(target_os = "windows")]
            {
                let library = runtime.library.clone();
                match library {
                    Some(library) => library_settings(&library).into_element(),
                    None => view()
                        .test_id("settings-library")
                        .child(text("无法确定本机数据目录，游戏资料库不可用。"))
                        .into_element(),
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = &runtime;
                library_settings().into_element()
            }
        }
        SettingsTab::About => about_settings().into_element(),
    });

    view().gap_4().child(tabs).child(panel)
}

#[cfg(target_os = "windows")]
fn format_time(seconds: u64) -> String {
    let seconds = i64::try_from(seconds).unwrap_or(i64::MAX);
    chrono::DateTime::from_timestamp(seconds, 0).map_or_else(
        || seconds.to_string(),
        |time| time.format("%Y-%m-%d %H:%M UTC").to_string(),
    )
}

#[cfg(target_os = "windows")]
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

#[cfg(target_os = "windows")]
const fn megabyte() -> u64 {
    1024 * 1024
}
