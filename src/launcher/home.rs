use super::launch::GameLauncher;
use super::{
    ACCENT, BORDER, CARD, CONTROL, DesktopHost, DirectoryPurpose, INK, InstallationState,
    MUTED_INK, Page, SavedDirectory, WorkbenchAppearance, action_button, action_button_with,
    button, find_installations, reactive_action_button, select, toggle_switch,
};
use crate::{
    community_sign_in::CommunitySignIn, game_install::InstallSession, game_proxy::GameProxyAccess,
    game_sign_in::GameSignIn, profile::Profile,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::element::input;
use nsh_core::prelude::*;
use std::{path::Path, rc::Rc, sync::LazyLock};

static HOME_LANDSCAPE: LazyLock<String> = LazyLock::new(|| {
    format!(
        "data:image/jpeg;base64,{}",
        STANDARD.encode(include_bytes!("../../assets/home-landscape.jpg"))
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
        .child(install.details())
        .child(directory.management())
        .child(install.setup())
}

#[expect(
    clippy::too_many_arguments,
    reason = "the home page composes hero, sign-in, install, and preset sections from shared workbench services"
)]
pub(super) fn home(
    page: Signal<Page>,
    appearance: WorkbenchAppearance,
    directory: &DirectoryControls,
    install: &Rc<InstallSession>,
    profile: Signal<Profile>,
    community_sign_in: &CommunitySignIn,
    game_sign_in: &GameSignIn,
    playtime: Option<View>,
    open_install: impl Fn() + Copy + 'static,
    game_proxy: &GameProxyAccess,
) -> View {
    let state = directory.state;
    let hero = view()
        .test_id("launcher-home-hero")
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .rounded(px(12.0))
        .overflow_hidden()
        .bg(AdaptiveColor::rgb(0x00e5_ecdb, 0x0025_3b32))
        .child(
            view()
                .test_id("launcher-home-copy")
                .w(move || px((appearance.content_width() * 0.42).clamp(236.0, 332.0)))
                .max_w(relative(1.0))
                .min_w(px(0.0))
                .flex_shrink(0.0)
                .min_h(move || {
                    px(if appearance.narrow_content() {
                        260.0
                    } else {
                        356.0
                    })
                })
                .p(move || {
                    px(if appearance.tight_content() {
                        10.0
                    } else if appearance.narrow_content() {
                        16.0
                    } else {
                        32.0
                    })
                })
                .gap_3()
                .justify_center()
                .items_start()
                .child(text("Windows · 国服官服").text_size(px(13.0)))
                .child(
                    text("原神启动器")
                        .text_size(move || {
                            px(if appearance.narrow_content() {
                                25.0
                            } else {
                                38.0
                            })
                        })
                        .font_weight(FontWeight::BOLD),
                )
                .child(
                    text(move || state.with(|state| state.message.clone()))
                        .w_full()
                        .min_w(px(0.0)),
                )
                .child(playtime)
                .child(directory.home_actions(install, open_install))
                .child(button("管理游戏", move || page.set(Page::Game)))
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
        .child(home_cards(
            page,
            profile,
            community_sign_in,
            game_sign_in,
            directory,
        ))
        .child(preset_card(page, game_proxy))
}

fn home_cards(
    page: Signal<Page>,
    profile: Signal<Profile>,
    community_sign_in: &CommunitySignIn,
    game_sign_in: &GameSignIn,
    directory: &DirectoryControls,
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
        .child(install_boundary_card(page, directory))
}

fn card(test_id: &'static str) -> View {
    view()
        .test_id(test_id)
        .flex_1()
        .min_w(px(220.0))
        .p(px(16.0))
        .rounded(px(11.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .gap_2()
}

fn card_header(
    title_id: &'static str,
    title: &'static str,
    badge_id: &'static str,
    badge: impl IntoReactive<SharedString>,
) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            text(title)
                .test_id(title_id)
                .text_size(px(16.0))
                .font_weight(FontWeight::BOLD),
        )
        .child(view().flex_1().min_w(px(0.0)))
        .child(
            view()
                .test_id(badge_id)
                .flex_shrink_0()
                .px(px(8.0))
                .py(px(2.0))
                .rounded_full()
                .bg(CONTROL)
                .child(
                    text(badge)
                        .test_id(&format!("{badge_id}-text"))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ACCENT),
                ),
        )
}

fn home_button(label: impl Into<String>, action: impl Fn() + 'static) -> View {
    action_button(label, action).bg(CONTROL).text_color(INK)
}

fn property_row(
    test_id: &'static str,
    label: &'static str,
    value_id: &'static str,
    value: impl IntoReactive<SharedString>,
) -> View {
    view()
        .test_id(test_id)
        .gap(px(2.0))
        .child(text(label).text_size(px(12.0)).text_color(MUTED_INK))
        .child(
            text(value)
                .test_id(value_id)
                .w_full()
                .min_w(px(0.0))
                .text_size(px(13.0))
                .text_color(INK),
        )
}

fn sign_in_card(
    page: Signal<Page>,
    profile: Signal<Profile>,
    community_sign_in: &CommunitySignIn,
    game_sign_in: &GameSignIn,
) -> View {
    let community = community_sign_in.clone();
    let game = game_sign_in.clone();
    let badge_community = community_sign_in.clone();
    let badge_game = game_sign_in.clone();
    let role = move || {
        profile.get().account.as_ref().map_or_else(
            || "未绑定米哈游账号".into(),
            |account| format!("UID {}（账号 {}）", account.uid, account.account_id),
        )
    };
    let badge = move || {
        if profile.get().account.is_none() {
            return "未绑定账号".to_owned();
        }
        match (badge_community.signed(), badge_game.signed()) {
            (true, true) => "双项已签到".to_owned(),
            (false, false) => "今日待签到".to_owned(),
            _ => "部分已签到".to_owned(),
        }
    };
    card("home-signin-card")
        .child(card_header(
            "home-signin-title",
            "米游社每日签到",
            "home-signin-badge",
            badge,
        ))
        .child(
            text("同时追踪社区签到（米游币）与原神游戏签到（游戏福利）。")
                .text_size(px(12.5))
                .text_color(MUTED_INK),
        )
        .child(property_row(
            "home-signin-role",
            "绑定角色",
            "home-signin-role-value",
            role,
        ))
        .child(property_row(
            "home-signin-community",
            "社区签到",
            "home-signin-community-value",
            move || community.card_value(),
        ))
        .child(property_row(
            "home-signin-game",
            "游戏签到",
            "home-signin-game-value",
            move || game.card_value(),
        ))
        .child(
            view().flex_row().flex_wrap().gap_2().child(
                home_button("进入米游社", move || page.set(Page::Community))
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
        ))
        .child(
            text("不同游戏 UID 的数据独立隔离，切换后立即刷新当前页签。")
                .text_size(px(12.5))
                .text_color(MUTED_INK),
        )
        .child(property_row(
            "home-current-uid",
            "当前 UID",
            "home-current-uid-value",
            uid,
        ))
        .child(property_row(
            "home-current-spaces",
            "本地数据空间",
            "home-current-spaces-value",
            move || format!("{} 个 UID 空间", profile.get().uids.len()),
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    home_button("打开角色资料", move || page.set(Page::Profile))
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

fn install_boundary_card(page: Signal<Page>, directory: &DirectoryControls) -> View {
    let state = directory.state;
    let saved = move || {
        state.with(|state| match &state.saved {
            Some(SavedDirectory::Valid(path)) => path.display().to_string(),
            Some(SavedDirectory::Invalid(path)) => {
                format!("已失效的默认目录：{}", path.display())
            }
            None => "尚未选择默认目录".into(),
        })
    };
    card("home-install-card")
        .child(card_header(
            "home-install-title",
            "安装与系统边界",
            "home-install-badge",
            "国服官服",
        ))
        .child(
            text("游戏目录、下载安装与插件注入统一在游戏管理和插件管理中维护。")
                .text_size(px(12.5))
                .text_color(MUTED_INK),
        )
        .child(property_row(
            "home-install-directory",
            "默认目录",
            "home-install-directory-value",
            saved,
        ))
        .child(property_row(
            "home-install-boundary",
            "系统边界",
            "home-install-boundary-value",
            "仅国服官服 · 不修改游戏文件",
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    home_button("打开游戏管理", move || page.set(Page::Game))
                        .test_id("home-install-game"),
                )
                .child(
                    home_button("打开插件管理", move || page.set(Page::Plugins))
                        .test_id("home-install-plugins"),
                ),
        )
}

#[expect(
    clippy::too_many_lines,
    reason = "one card keeps the proxy status, placeholder switch, risk note, and entry points together"
)]
fn preset_card(page: Signal<Page>, proxy: &GameProxyAccess) -> View {
    let auto_wear = signal(false);
    let badge_proxy = proxy.clone();
    let status_proxy = proxy.clone();
    let detail_proxy = proxy.clone();
    let readonly_proxy = proxy.clone();
    let auto_proxy = proxy.clone();
    let buttons_proxy = proxy.clone();
    let auto_checked = auto_wear;
    let auto_toggle = auto_wear;
    let auto_state = auto_wear;
    let (auto_switch, _) = toggle_switch(
        "home-preset-auto-wear",
        "全局自动换装（占位）",
        move || auto_checked.get(),
        move || auto_toggle.update(|enabled| *enabled = !*enabled),
    );
    view()
        .test_id("home-preset-card")
        .w_full()
        .min_w(px(0.0))
        .p(px(16.0))
        .rounded(px(12.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .gap_2()
        .child(card_header(
            "home-preset-title",
            "圣遗物预设与游戏内代理",
            "home-preset-badge",
            move || badge_proxy.status().label(),
        ))
        .child(
            text("逐件挑选圣遗物保存预设；代理在线时可一键穿戴，并按场景或队伍自动换装。")
                .w_full()
                .min_w(px(0.0))
                .text_size(px(12.5))
                .text_color(MUTED_INK),
        )
        .child(property_row(
            "home-preset-proxy",
            "代理状态",
            "home-preset-proxy-status",
            move || status_proxy.status().label(),
        ))
        .child(property_row(
            "home-preset-proxy-detail",
            "连接信息",
            "home-preset-proxy-detail-value",
            move || detail_proxy.status().detail(),
        ))
        .child(
            view()
                .test_id("home-preset-auto-wear-row")
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    text("全局自动换装（占位，默认关闭）")
                        .flex_1()
                        .min_w(px(160.0))
                        .text_size(px(13.0))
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
                    text(move || if auto_state.get() { "已开启" } else { "已关闭" })
                        .test_id("home-preset-auto-wear-state")
                        .text_size(px(12.0))
                        .text_color(MUTED_INK),
                ),
        )
        .child(
            text("自动换装会写入游戏内装备状态，并可能移动其他角色正在使用的圣遗物；首次开启需确认风险。")
                .test_id("home-preset-risk")
                .w_full()
                .min_w(px(0.0))
                .text_size(px(11.0))
                .text_color(MUTED_INK),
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
                .child(text(move || {
                    readonly_proxy
                        .status()
                        .read_only_hint()
                        .unwrap_or_default()
                        .to_owned()
                }))
                .text_size(px(11.5))
                .text_color(MUTED_INK),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    home_button("打开角色资料", move || page.set(Page::Profile))
                        .test_id("home-preset-open"),
                )
                .child(
                    home_button("打开插件管理", move || page.set(Page::Plugins))
                        .test_id("home-preset-open-plugins")
                        .style_when(
                            {
                                let proxy = buttons_proxy;
                                move || proxy.status().writable()
                            },
                            Styled::hidden,
                        ),
                ),
        )
}

#[derive(Clone)]
pub(super) struct DirectoryControls {
    desktop: Rc<dyn DesktopHost>,
    state: Signal<InstallationState>,
    picking: Signal<bool>,
    launcher: GameLauncher,
}

impl DirectoryControls {
    pub(super) fn new(
        desktop: Rc<dyn DesktopHost>,
        state: Signal<InstallationState>,
        launcher: GameLauncher,
    ) -> Self {
        Self {
            desktop,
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
        let launcher = self.launcher.clone();
        let launch_label = move || launcher.label();
        let picker = install.clone();
        let supports_install = self.desktop.installer().is_some();
        let empty_home =
            move || !ready_untracked() && state.with_untracked(|s| s.directories.is_empty());
        view()
            .w_full()
            .min_w(px(0.0))
            .items_start()
            .child(crate::keyboard::with_scope(ready_untracked, move || {
                reactive_action_button(launch_label, move || controls.launcher.request())
                    .test_id("launcher-ordinary-launch")
                    .max_w(relative(1.0))
                    .bg(ACCENT)
                    .text_color(white())
                    .px_4()
                    .py_3()
                    .style_when(move || !ready(), Styled::hidden)
            }))
            .child(self.launcher.status())
            .child(crate::keyboard::with_scope(
                move || !ready_untracked(),
                || {
                    self.candidates(Some("launcher-home-candidate-path"))
                        .style_when(ready, Styled::hidden)
                },
            ))
            .child(crate::keyboard::with_scope(empty_home, || {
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
                    let mut path = text(only.display().to_string()).w_full().min_w(px(0.0));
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
                        .bg(CONTROL)
                        .text_color(INK)
                        .selected(|style| style.bg(ACCENT).text_color(white()))
                        .into_element()
                    })
                    .collect::<Vec<_>>()
            }))
            .child(
                action_button_with(
                    "确认保存目录",
                    move || {
                        if let Some(path) =
                            state.with_untracked(|s| s.chosen_candidate().map(Path::to_path_buf))
                        {
                            select(desktop.as_ref(), state, &path);
                        }
                    },
                    Some(Rc::new(move || {
                        state.with_untracked(|s| s.chosen_candidate().is_some())
                    })),
                )
                .0
                .disabled(move || state.with(|s| s.chosen_candidate().is_none()))
                .bg(ACCENT)
                .text_color(white())
                .disabled_style(|style| style.bg(CONTROL).text_color(INK)),
            )
    }

    fn management(&self) -> View {
        let state = self.state;
        let manual = signal(String::new());
        let refresh_desktop = self.desktop.clone();
        let path_desktop = self.desktop.clone();
        view()
            .gap_2()
            .child(
                text("游戏目录")
                    .text_size(px(24.0))
                    .font_weight(FontWeight::BOLD),
            )
            .child(
                text(move || {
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
            .child(
                text(move || state.with(|s| s.message.clone()))
                    .w_full()
                    .min_w(px(0.0)),
            )
            .child(button("更换目录", move || {
                state.update(|s| s.editing = !s.editing);
            }))
            .child(crate::keyboard::with_scope(
                move || state.with_untracked(|s| s.editing),
                || {
                    view()
                        .gap_2()
                        .style_when(move || state.with(|s| !s.editing), Styled::hidden)
                        .child(button("重新查找", move || {
                            let mut refreshed = find_installations(refresh_desktop.as_ref());
                            refreshed.editing = true;
                            state.set(refreshed);
                        }))
                        .child(self.candidates(None))
                        .child(self.directory_picker("选择游戏目录"))
                        .child(crate::keyboard::register_input(
                            input()
                                .test_id("game-directory")
                                .label("游戏目录")
                                .h_10()
                                .px_3()
                                .bg(CONTROL)
                                .placeholder("游戏目录（含 YuanShen.exe）")
                                .value(move || manual.get())
                                .on_change(move |value: &str| manual.set(value.to_owned())),
                        ))
                        .child(button("使用此目录", move || {
                            select(
                                path_desktop.as_ref(),
                                state,
                                Path::new(manual.get().trim().trim_matches('"')),
                            );
                        }))
                },
            ))
    }

    fn directory_picker(&self, label: &'static str) -> impl IntoElement {
        let Self {
            desktop,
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
                spawn(async move {
                    match desktop
                        .pick_directory(DirectoryPurpose::GameInstallation)
                        .await
                    {
                        Ok(Some(path)) => select(desktop.as_ref(), state, &path),
                        Ok(None) => {}
                        Err(error) => state.update(|s| {
                            s.message =
                                format!("目录选择失败：{error}。可在游戏管理页手动输入路径。");
                        }),
                    }
                    picking.set(false);
                });
            },
            Some(Rc::new(move || !picking.get_untracked())),
        )
        .0
        .bg(CONTROL)
        .text_color(INK)
        .disabled(move || picking.get())
    }
}
