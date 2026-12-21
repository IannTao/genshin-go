use super::launch::GameLauncher;
use super::{
    DesktopHost, DirectoryPurpose, InstallationState, Page, PreferencesController, SavedDirectory,
    find_installations, select,
};
#[cfg(target_os = "windows")]
use crate::presets::auto_wear::AutoWearSession;
use crate::settings::Settings;
use crate::{
    community_sign_in::CommunitySignIn,
    error_text::{danger, notice_banner},
    game_install::InstallSession,
    game_proxy::GameProxyAccess,
    game_sign_in::GameSignIn,
    profile::Profile,
};
use base64::{Engine, engine::general_purpose::STANDARD};
#[cfg(target_os = "windows")]
use genshin_go_ui::components::{ConfirmDialogProps, confirm_dialog};
use genshin_go_ui::components::{
    StyledTooltipProps, action_button, action_button_with, action_row, button, card_surface,
    form_stack, path_input, primary_button_with, reactive_primary_button_with, reactive_tone_badge,
    styled_tooltip, toggle_switch_with,
};
use genshin_go_ui::keyboard::with_scope;
use genshin_go_ui::spacing::{CONTENT_MAX_WIDTH, HERO_MAX_HEIGHT};
use genshin_go_ui::tokens::{
    BODY_INK, BORDER, CARD, DANGER_INK, INK, MUTED_INK, NAV_ACTIVE_BG, NAV_ACTIVE_INK, Tone,
};
use genshin_go_ui::typography::{body_text, card_heading, control_text, meta_text, muted_text};
use nsh_core::prelude::*;
use std::{path::Path, rc::Rc, sync::LazyLock};

#[cfg(test)]
mod tests;

static HOME_LANDSCAPE: LazyLock<String> = LazyLock::new(|| {
    format!(
        "data:image/jpeg;base64,{}",
        STANDARD.encode(include_bytes!("../../../../assets/home-landscape.jpg"))
    )
});

pub(super) fn game_management(
    directory: &DirectoryControls,
    install: &Rc<InstallSession>,
    playtime: Option<View>,
) -> View {
    view()
        .gap_4()
        .child(playtime)
        .child(install.task_card())
        .child(directory.management())
}

#[expect(
    clippy::too_many_arguments,
    reason = "the home page composes hero, sign-in, install, and preset sections from shared workbench services"
)]
pub(super) fn home(
    page: Signal<Page>,
    appearance: PreferencesController,
    directory: &DirectoryControls,
    install: &Rc<InstallSession>,
    profile: Signal<Profile>,
    community_sign_in: &CommunitySignIn,
    game_sign_in: &GameSignIn,
    playtime: Option<View>,
    open_install: impl Fn() + Copy + 'static,
    game_proxy: &GameProxyAccess,
    #[cfg(target_os = "windows")] auto_wear: &AutoWearSession,
) -> View {
    let state = directory.state;
    let hero = view()
        .test_id("launcher-home-hero")
        .w_full()
        .max_h(px(HERO_MAX_HEIGHT))
        .min_w(px(0.0))
        .flex_row()
        .rounded(px(6.0))
        .overflow_hidden()
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .child(
            view()
                .test_id("launcher-home-copy")
                .overflow_hidden()
                .w(move || {
                    px(
                        (appearance.effective_content_width(CONTENT_MAX_WIDTH) * 0.42)
                            .clamp(236.0, 360.0),
                    )
                })
                .max_w(relative(1.0))
                .min_w(px(0.0))
                .flex_shrink(0.0)
                .min_h(move || {
                    px(if appearance.narrow_content() {
                        220.0
                    } else {
                        280.0
                    })
                })
                .p(move || {
                    px(if appearance.tight_content() {
                        8.0
                    } else if appearance.narrow_content() {
                        16.0
                    } else {
                        32.0
                    })
                })
                .gap_3()
                .justify_center()
                .items_start()
                .child(muted_text("Windows · 国服官服"))
                .child(dynamic(move || {
                    state
                        .with(|state| state.message.clone())
                        .as_ref()
                        .map(notice_banner)
                }))
                .child(playtime)
                .child(directory.home_actions(install, open_install))
                .child(install.home_status()),
        )
        .child(
            image(HOME_LANDSCAPE.as_str())
                .test_id("launcher-home-landscape")
                .flex_1()
                .min_w(px(0.0))
                .object_fit(ResizeMode::Cover),
        );
    view()
        .test_id("launcher-home")
        .w_full()
        .min_w(px(0.0))
        .gap_3()
        .child(hero)
        .child(home_cards(page, profile, community_sign_in, game_sign_in))
        .child(home_boundary_row(page, directory))
        .child(preset_card(
            page,
            game_proxy,
            #[cfg(target_os = "windows")]
            auto_wear,
        ))
}

fn home_cards(
    page: Signal<Page>,
    profile: Signal<Profile>,
    community_sign_in: &CommunitySignIn,
    game_sign_in: &GameSignIn,
) -> View {
    view()
        .test_id("launcher-home-cards")
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .gap_3()
        .child(sign_in_card(page, profile, community_sign_in, game_sign_in))
        .child(current_space_card(page, profile))
}

/// A single unframed key-value row keeps the default directory reachable without
/// repeating the static install/system boundary as another dashboard card.
fn home_boundary_row(page: Signal<Page>, directory: &DirectoryControls) -> View {
    let state = directory.state;
    let saved = move || {
        state.with(|state| match &state.saved {
            Some(SavedDirectory::Valid(path)) => format!("默认目录：{}", path.display()),
            Some(SavedDirectory::Invalid(path)) => {
                format!("已失效的默认目录：{}", path.display())
            }
            None => "尚未选择默认目录".into(),
        })
    };
    view()
        .test_id("home-install-row")
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            meta_text(saved)
                .tabular_nums()
                .test_id("home-install-directory-value")
                .flex_1()
                .min_w(px(160.0)),
        )
        .child(
            home_button("打开游戏管理", move || page.set(Page::Game)).test_id("home-install-game"),
        )
        .child(
            home_button("打开插件管理", move || page.set(Page::Plugins))
                .test_id("home-install-plugins"),
        )
}

fn card(test_id: &'static str) -> View {
    card_surface().test_id(test_id).flex_1().min_w(px(220.0))
}

fn card_header(
    title_id: &'static str,
    title: &'static str,
    badge_id: &'static str,
    badge: impl IntoReactive<SharedString>,
    tone: impl Fn() -> Tone + Copy + 'static,
    badge_text_id: Option<&'static str>,
) -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(card_heading(title).test_id(title_id))
        .child(view().flex_1().min_w(px(0.0)))
        .child(reactive_tone_badge(badge, badge_text_id, tone).test_id(badge_id))
}

fn home_button(label: impl Into<String>, action: impl Fn() + 'static) -> View {
    action_button(label, action)
}

fn property_row(
    test_id: &'static str,
    label: &'static str,
    value_id: &'static str,
    value: impl IntoReactive<SharedString>,
) -> View {
    property_row_with_color(test_id, label, value_id, value, || BODY_INK)
}

fn property_row_with_color(
    test_id: &'static str,
    label: &'static str,
    value_id: &'static str,
    value: impl IntoReactive<SharedString>,
    color: impl Fn() -> AdaptiveColor + 'static,
) -> View {
    view()
        .test_id(test_id)
        .w_full()
        .min_w(px(0.0))
        .gap(px(4.0))
        .child(meta_text(label))
        .child(
            body_text(value)
                .tabular_nums()
                .test_id(value_id)
                .w_full()
                .min_w(px(0.0))
                .text_color(color),
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SignInOutcome {
    Signed,
    Pending,
    Failed,
}

impl SignInOutcome {
    pub(super) fn from_flags(signed: bool, failed: bool) -> Self {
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
pub(super) fn sign_in_badge(
    account_bound: bool,
    community: SignInOutcome,
    game: SignInOutcome,
) -> (&'static str, Tone) {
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

fn sign_in_details(
    profile: Signal<Profile>,
    community_sign_in: &CommunitySignIn,
    game_sign_in: &GameSignIn,
) -> View {
    let community = community_sign_in.clone();
    let game = game_sign_in.clone();
    let failed_community = community_sign_in.clone();
    let failed_game = game_sign_in.clone();
    let account_id = move || {
        profile
            .get()
            .account
            .as_ref()
            .map_or_default(|account| account.account_id.clone())
    };
    let role = move || {
        profile
            .get()
            .account
            .as_ref()
            .map_or_else(String::new, |account| format!("UID {}", account.uid))
    };
    let community_failed = move || failed_community.failed();
    let game_failed = move || failed_game.failed();
    view()
        .test_id("home-signin-bound-details")
        .w_full()
        .min_w(px(0.0))
        .gap_2()
        .style_when(move || profile.get().account.is_none(), Styled::hidden)
        .child(property_row(
            "home-signin-account",
            "米哈游账号",
            "home-signin-account-value",
            account_id,
        ))
        .child(property_row(
            "home-signin-role",
            "游戏角色",
            "home-signin-role-value",
            role,
        ))
        .child(property_row_with_color(
            "home-signin-community",
            "社区签到",
            "home-signin-community-value",
            move || community.card_value(),
            move || {
                if community_failed() {
                    DANGER_INK
                } else {
                    BODY_INK
                }
            },
        ))
        .child(property_row_with_color(
            "home-signin-game",
            "游戏签到",
            "home-signin-game-value",
            move || game.card_value(),
            move || {
                if game_failed() { DANGER_INK } else { BODY_INK }
            },
        ))
}

fn sign_in_card(
    page: Signal<Page>,
    profile: Signal<Profile>,
    community_sign_in: &CommunitySignIn,
    game_sign_in: &GameSignIn,
) -> View {
    let badge_community = community_sign_in.clone();
    let badge_game = game_sign_in.clone();
    let tone_community = community_sign_in.clone();
    let tone_game = game_sign_in.clone();
    let badge = move || {
        let community =
            SignInOutcome::from_flags(badge_community.signed(), badge_community.failed());
        let game = SignInOutcome::from_flags(badge_game.signed(), badge_game.failed());
        sign_in_badge(profile.get().account.is_some(), community, game).0
    };
    let tone = computed(move || {
        let community = SignInOutcome::from_flags(tone_community.signed(), tone_community.failed());
        let game = SignInOutcome::from_flags(tone_game.signed(), tone_game.failed());
        sign_in_badge(profile.get().account.is_some(), community, game).1
    });
    card("home-signin-card")
        .child(card_header(
            "home-signin-title",
            "每日签到",
            "home-signin-badge",
            badge,
            move || tone.get(),
            Some("home-signin-badge-text"),
        ))
        .child(sign_in_details(profile, community_sign_in, game_sign_in))
        .child(when(
            move || profile.get().account.is_none(),
            || {
                muted_text("绑定米哈游账号后可查看社区签到与游戏签到状态。")
                    .test_id("home-signin-unbound-hint")
                    .w_full()
                    .min_w(px(0.0))
            },
        ))
        .child(
            view().flex_row().flex_wrap().gap_2().child(
                home_button("前往账号管理", move || page.set(Page::Account))
                    .test_id("home-signin-open"),
            ),
        )
}

fn current_space_card(page: Signal<Page>, profile: Signal<Profile>) -> View {
    let spaces = move || format!("{} 个本地空间", profile.get().uids.len());
    let uid = move || {
        profile
            .get()
            .active_uid
            .map_or_else(|| "尚未选择游戏 UID".into(), |uid| format!("UID {uid}"))
    };
    card("home-current-space-card")
        .child(card_header(
            "home-current-space-title",
            "当前数据空间",
            "home-current-space-badge",
            spaces,
            || Tone::Neutral,
            Some("home-current-space-badge-text"),
        ))
        .child(property_row(
            "home-current-uid",
            "当前游戏 UID",
            "home-current-uid-value",
            uid,
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    home_button("管理游戏 UID", move || page.set(Page::Account))
                        .test_id("home-current-profile"),
                )
                .child(
                    home_button("打开游戏资料库", move || {
                        page.set(Page::Encyclopedia);
                    })
                    .test_id("home-current-library"),
                ),
        )
}

fn preset_header(proxy: &GameProxyAccess) -> View {
    let badge_proxy = proxy.clone();
    let detail_proxy = proxy.clone();
    let tone_proxy = proxy.clone();
    let tone = computed(move || {
        if tone_proxy.status().writable() {
            Tone::Accent
        } else {
            Tone::Neutral
        }
    });
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(card_heading("圣遗物预设与游戏内代理").test_id("home-preset-title"))
        .child(view().flex_1().min_w(px(0.0)))
        .child(
            reactive_tone_badge(
                move || badge_proxy.status().label(),
                Some("home-preset-badge-text"),
                move || tone.get(),
            )
            .test_id("home-preset-badge")
            .tooltip(styled_tooltip(
                StyledTooltipProps::new(Placement::Top),
                move || SharedString::from(detail_proxy.status().detail()),
            )),
        )
}

#[cfg(target_os = "windows")]
#[expect(
    clippy::too_many_lines,
    reason = "one card keeps the proxy status, global auto-wear switch, risk confirmation, latest result, and entry points together"
)]
fn preset_card(page: Signal<Page>, proxy: &GameProxyAccess, auto_wear: &AutoWearSession) -> View {
    let readonly_proxy = proxy.clone();
    let auto_proxy = proxy.clone();
    let state_proxy = proxy.clone();
    let buttons_proxy = proxy.clone();
    let auto_checked = auto_wear.clone();
    let auto_toggle = auto_wear.clone();
    let auto_gate = auto_wear.clone();
    let auto_state = auto_wear.clone();
    let result_visibility = auto_wear.clone();
    let result_session = auto_wear.clone();
    let error_session = auto_wear.clone();
    let error_visibility = auto_wear.clone();
    let confirm_session = auto_wear.clone();
    let confirm_dialog_session = auto_wear.clone();
    let (auto_switch, switch_handle) = toggle_switch_with(
        "home-preset-auto-wear",
        "全局自动穿戴",
        move || auto_checked.is_enabled(),
        move || auto_toggle.toggle_global(),
        move || auto_gate.is_enabled() || auto_gate.is_available(),
    );
    auto_wear.set_switch_handle(switch_handle);
    card_surface()
        .test_id("home-preset-card")
        .gap_2()
        .child(preset_header(proxy))
        .child(
            view()
                .test_id("home-preset-auto-wear-row")
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    body_text("全局自动穿戴（默认关闭）")
                        .flex_1()
                        .min_w(px(160.0))
                        .text_color(move || {
                            if auto_proxy.status().writable() {
                                INK
                            } else {
                                MUTED_INK
                            }
                        }),
                )
                .child(auto_switch)
                .child(
                    meta_text(move || {
                        let enabled = auto_state.is_enabled();
                        let writable = state_proxy.status().writable();
                        match (enabled, writable) {
                            (true, true) => "已开启",
                            (true, false) => "已开启（等待代理连接，可关闭）",
                            (false, true) => "已关闭",
                            (false, false) => "已关闭（代理离线不可开启）",
                        }
                    })
                    .test_id("home-preset-auto-wear-state"),
                ),
        )
        .child(when(
            move || result_visibility.last_summary().is_some(),
            move || {
                let result_session = result_session.clone();
                property_row(
                    "home-preset-auto-result",
                    "最近自动穿戴",
                    "home-preset-auto-result-value",
                    move || {
                        result_session
                            .last_summary()
                            .map_or_else(String::new, |summary| summary.display_text())
                    },
                )
            },
        ))
        .child(
            view()
                .test_id("home-preset-auto-error")
                .w_full()
                .min_w(px(0.0))
                .style_when(move || error_visibility.error().is_none(), Styled::hidden)
                .child(
                    meta_text(move || error_session.error().unwrap_or_default())
                        .w_full()
                        .min_w(px(0.0)),
                ),
        )
        .child(
            view()
                .test_id("home-preset-readonly")
                .style_when(
                    {
                        let proxy = readonly_proxy.clone();
                        move || proxy.status().writable()
                    },
                    Styled::hidden,
                )
                .child(meta_text(move || {
                    readonly_proxy
                        .status()
                        .read_only_hint()
                        .unwrap_or_default()
                        .to_owned()
                })),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    home_button("打开已拥有角色", move || page.set(Page::Profile))
                        .test_id("home-preset-open"),
                )
                .child({
                    let scope_proxy = buttons_proxy.clone();
                    let hidden_proxy = buttons_proxy;
                    with_scope(
                        move || !scope_proxy.status().writable(),
                        move || {
                            home_button("打开插件管理", move || page.set(Page::Plugins))
                                .test_id("home-preset-open-plugins")
                                .style_when(
                                    move || hidden_proxy.status().writable(),
                                    Styled::hidden,
                                )
                        },
                    )
                }),
        )
        .child(when(
            move || confirm_session.is_confirming(),
            move || auto_wear_confirm_dialog(&confirm_dialog_session),
        ))
}

#[cfg(target_os = "windows")]
fn auto_wear_confirm_dialog(session: &AutoWearSession) -> nsh_core::element::Dialog {
    let cancel_session = session.clone();
    let accept_session = session.clone();
    confirm_dialog(
        ConfirmDialogProps {
            dialog_test_id: "home-auto-wear-confirm-dialog",
            card_test_id: "home-auto-wear-confirm-card",
            body_test_id: "home-auto-wear-confirm-body",
            cancel_test_id: "home-auto-wear-confirm-cancel",
            accept_test_id: "home-auto-wear-confirm-accept",
            title: "开启全局自动穿戴？".into(),
            body: "开启全局自动穿戴后，启动器会在实际登录 UID 可读以及场景或队伍变化时自动写入游戏内装备状态。该操作可能移动其他角色正在使用的圣遗物，也可能因实例缺失或指纹不符仅部分成功；并且仅在启动器与游戏同时运行且游戏内代理可用时生效。此确认独立于插件注入，确认后将按本机数据目录保存。".into(),
            cancel_label: "取消".into(),
            accept_label: "开启".into(),
            destructive: false,
            restore_to: session.switch_handle(),
        },
        move || cancel_session.cancel_risk(),
        move || accept_session.confirm_risk(),
    )
}

#[cfg(not(target_os = "windows"))]
fn preset_card(page: Signal<Page>, proxy: &GameProxyAccess) -> View {
    card_surface()
        .test_id("home-preset-card")
        .gap_2()
        .child(preset_header(proxy))
        .child(
            view().flex_row().flex_wrap().gap_2().child(
                home_button("打开已拥有角色", move || page.set(Page::Profile))
                    .test_id("home-preset-open"),
            ),
        )
}

#[derive(Clone)]
pub(super) struct DirectoryControls {
    pub(super) desktop: Rc<dyn DesktopHost>,
    pub(super) settings: Settings,
    pub(super) state: Signal<InstallationState>,
    pub(super) picking: Signal<bool>,
    pub(super) launcher: GameLauncher,
}

impl DirectoryControls {
    pub(super) fn new(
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

    fn home_actions(
        &self,
        install: &Rc<InstallSession>,
        open_install: impl Fn() + Copy + 'static,
    ) -> View {
        let state = self.state;
        let controls = self.clone();
        let ready = move || state.with(|s| s.launch_directory().is_some());
        let ready_untracked = move || state.with_untracked(|s| s.launch_directory().is_some());
        let label_launcher = self.launcher.clone();
        let launching = self.launcher.launching();
        let picker = install.clone();
        let supports_install = self.desktop.installer().is_some();
        let empty_home =
            move || !ready_untracked() && state.with_untracked(|s| s.directories.is_empty());
        view()
            .w_full()
            .min_w(px(0.0))
            .items_start()
            .child(with_scope(ready_untracked, move || {
                reactive_primary_button_with(
                    move || label_launcher.label(),
                    move || controls.launcher.request(),
                    Some(Rc::new(move || !launching.get())),
                )
                .0
                .test_id("launcher-ordinary-launch")
                .max_w(relative(1.0))
                .px(px(20.0))
                .style_when(move || !ready(), Styled::hidden)
            }))
            .child(self.launcher.status())
            .child(with_scope(
                move || !ready_untracked(),
                || {
                    self.candidates(Some("launcher-home-candidate-path"))
                        .style_when(ready, Styled::hidden)
                },
            ))
            .child(with_scope(empty_home, || {
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .style_when(
                        move || ready() || state.with(|s| !s.directories.is_empty()),
                        Styled::hidden,
                    )
                    .child(self.directory_picker("选择已有游戏"))
                    .child(supports_install.then(|| {
                        button("下载安装", move || {
                            open_install();
                            if picker.can_offer_install() {
                                picker.pick();
                            }
                        })
                    }))
            }))
    }

    fn candidates(&self, path_test_id: Option<&'static str>) -> View {
        let state = self.state;
        let desktop = self.desktop.clone();
        let settings = self.settings.clone();
        view()
            .w_full()
            .min_w(px(0.0))
            .gap_2()
            .items_start()
            .style_when(
                move || state.with(|s| s.directories.is_empty()),
                Styled::hidden,
            )
            .child(dynamic(move || {
                let directories = state.with(|s| s.directories.clone());
                if let [only] = directories.as_slice() {
                    let mut path = control_text(only.display().to_string())
                        .w_full()
                        .min_w(px(0.0));
                    if let Some(id) = path_test_id {
                        path = path.test_id(id);
                    }
                    return vec![path.into_element()];
                }
                directories
                    .into_iter()
                    .map(|path| {
                        let selected_path = path.clone();
                        action_button(format!("选择：{}", path.display()), move || {
                            state.update(|s| s.candidate = Some(path.clone()));
                        })
                        .w_full()
                        .min_w(px(0.0))
                        .accessibility_state(move || AccessibilityState {
                            selected: state.with(|s| s.candidate.as_ref() == Some(&selected_path)),
                            ..Default::default()
                        })
                        .bg(CARD)
                        .border_1()
                        .border_color(BORDER)
                        .text_color(MUTED_INK)
                        .selected(|style| {
                            style
                                .bg(NAV_ACTIVE_BG)
                                .text_color(NAV_ACTIVE_INK)
                                .border_color(NAV_ACTIVE_BG)
                        })
                        .into_element()
                    })
                    .collect::<Vec<_>>()
            }))
            .child(
                action_row().child(
                    primary_button_with(
                        "确认保存目录",
                        move || {
                            if let Some(path) = state
                                .with_untracked(|s| s.chosen_candidate().map(Path::to_path_buf))
                            {
                                select(desktop.as_ref(), &settings, state, &path);
                            }
                        },
                        Some(Rc::new(move || {
                            state.with_untracked(|s| s.chosen_candidate().is_some())
                        })),
                    )
                    .0
                    .disabled(move || state.with(|s| s.chosen_candidate().is_none())),
                ),
            )
    }

    fn management(&self) -> View {
        let state = self.state;
        let manual = signal(String::new());
        let refresh_desktop = self.desktop.clone();
        let refresh_settings = self.settings.clone();
        let path_desktop = self.desktop.clone();
        let path_settings = self.settings.clone();
        card_surface()
            .test_id("game-directory-card")
            .gap_2()
            .child(card_heading("游戏目录"))
            .child(
                control_text(move || {
                    state.with(|s| match &s.saved {
                        Some(SavedDirectory::Valid(path)) => {
                            format!("默认目录：{}", path.display())
                        }
                        Some(SavedDirectory::Invalid(path)) => {
                            format!("已失效的默认目录：{}", path.display())
                        }
                        None => "尚未选择默认目录".into(),
                    })
                })
                .w_full()
                .min_w(px(0.0)),
            )
            .child(dynamic(move || {
                state
                    .with(|s| s.message.clone())
                    .as_ref()
                    .map(notice_banner)
            }))
            .child(action_row().child(button("更换目录", move || {
                state.update(|s| s.editing = !s.editing);
            })))
            .child(with_scope(
                move || state.with_untracked(|s| s.editing),
                || {
                    form_stack()
                        .style_when(move || state.with(|s| !s.editing), Styled::hidden)
                        .child(action_row().child(button("重新查找", move || {
                            let mut refreshed =
                                find_installations(refresh_desktop.as_ref(), &refresh_settings);
                            refreshed.editing = true;
                            state.set(refreshed);
                        })))
                        .child(self.candidates(None))
                        .child(action_row().child(self.directory_picker("选择游戏目录")))
                        .child(
                            path_input()
                                .test_id("game-directory")
                                .label("游戏目录")
                                .placeholder("游戏目录（含 YuanShen.exe）")
                                .value(move || manual.get())
                                .on_change(move |value: &str| manual.set(value.to_owned())),
                        )
                        .child(action_row().child(button("使用此目录", move || {
                            select(
                                path_desktop.as_ref(),
                                &path_settings,
                                state,
                                Path::new(manual.get().trim().trim_matches('"')),
                            );
                        })))
                },
            ))
    }

    fn directory_picker(&self, label: &'static str) -> impl IntoElement {
        let Self {
            desktop,
            settings,
            state,
            picking,
            ..
        } = self.clone();
        action_button_with(
            label,
            move || {
                if picking.get_untracked() {
                    return;
                }
                picking.set(true);
                let desktop = desktop.clone();
                let settings = settings.clone();
                spawn(async move {
                    match desktop
                        .pick_directory(DirectoryPurpose::GameInstallation)
                        .await
                    {
                        Ok(Some(path)) => select(desktop.as_ref(), &settings, state, &path),
                        Ok(None) => {}
                        Err(error) => {
                            log::warn!("选择游戏目录失败：{error}");
                            state.update(|s| {
                                s.message =
                                    Some(danger("目录选择失败。可在游戏管理页手动输入路径。"));
                            });
                        }
                    }
                    picking.set(false);
                });
            },
            Some(Rc::new(move || !picking.get_untracked())),
        )
        .0
        .disabled(move || picking.get())
    }
}
