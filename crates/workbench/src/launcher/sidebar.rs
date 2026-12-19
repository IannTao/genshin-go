use super::{Page, PreferencesController};
use genshin_go_ui::components::{
    DotSize, IconSize, StatusTone, StyledTooltipProps, TooltipOffset, circular_avatar, hairline,
    icon_svg, reactive_status_dot, styled_tooltip,
};
use genshin_go_ui::icons::CHEVRON_RIGHT;
use genshin_go_ui::tokens::{
    BORDER, BUTTON_PRESS_BG, CARD, INK, MUTED_INK, NAV_ACTIVE_BG, NAV_ACTIVE_INK, NAV_HOVER_BG,
    SURFACE,
};
use genshin_go_ui::typography::{control_text, meta_text, muted_text, page_title};
use nsh_core::AccessibilityCurrent;
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;
use std::rc::Rc;

/// Reactive summary state displayed on the sidebar 「账号管理」 card.
#[derive(Clone)]
pub(crate) struct AccountSidebarState {
    pub(crate) title: Rc<dyn Fn() -> String>,
    pub(crate) subtitle: Rc<dyn Fn() -> String>,
    /// Full text shown by the account card tooltip (the complete UID when one exists).
    pub(crate) subtitle_tooltip: Rc<dyn Fn() -> String>,
    pub(crate) avatar: Rc<dyn Fn() -> Option<ImageSrc>>,
    pub(crate) status_tone: Rc<dyn Fn() -> StatusTone>,
    pub(crate) status_title: Rc<dyn Fn() -> String>,
    pub(crate) status_subtitle: Rc<dyn Fn() -> String>,
}

impl AccountSidebarState {
    /// Returns a placeholder unauthorized sidebar summary for single-page shell tests.
    #[cfg(test)]
    pub(crate) fn unauthenticated() -> Self {
        Self {
            title: Rc::new(|| "未登录账号".into()),
            subtitle: Rc::new(|| "点击添加账号".into()),
            subtitle_tooltip: Rc::new(|| "点击添加账号".into()),
            avatar: Rc::new(|| None),
            status_tone: Rc::new(|| StatusTone::Neutral),
            status_title: Rc::new(|| "未授权".into()),
            status_subtitle: Rc::new(|| "扫码开启自动签到".into()),
        }
    }
}

pub(in crate::launcher) fn sidebar(
    page: Signal<Page>,
    appearance: PreferencesController,
    has_desktop: bool,
    download_status: Option<View>,
    account_state: &AccountSidebarState,
) -> View {
    let settings = view()
        .test_id("launcher-sidebar-bottom")
        .gap_2()
        .child(hairline())
        .child(account_card(page, appearance, account_state))
        .child(page_button(page, Page::Settings, appearance));
    view()
        .test_id("launcher-sidebar")
        .w(move || px(appearance.sidebar_width()))
        .flex_shrink(0.0)
        .p(px(8.0))
        .gap_1()
        .bg(SURFACE)
        .text_color(INK)
        .role(AccessibilityRole::Navigation)
        .label("主导航")
        .child(
            scroll()
                .test_id("launcher-sidebar-nav")
                .flex_1()
                .min_h(px(0.0))
                .child(
                    view().gap_1().children(
                        Page::MAIN
                            .iter()
                            .copied()
                            .filter(|&target| has_desktop || !target.requires_desktop())
                            .map(|target| page_button(page, target, appearance).into_element()),
                    ),
                ),
        )
        .child(download_status.map(|status| status.hover(|style| style.bg(NAV_HOVER_BG))))
        .child(settings)
}

fn page_button(page: Signal<Page>, target: Page, appearance: PreferencesController) -> View {
    let selected = move || page.get() == target;
    let meta = target.meta();
    let button = view()
        .test_id(meta.test_id)
        .h(px(40.0))
        .rounded(px(6.0))
        .flex_row()
        .items_center()
        .px(move || px(if appearance.is_collapsed() { 4.0 } else { 12.0 }))
        .role(AccessibilityRole::Link)
        .label(meta.label)
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            current: selected().then_some(AccessibilityCurrent::Page),
            ..Default::default()
        })
        .bg(SURFACE)
        .hover(|style| style.bg(NAV_HOVER_BG))
        .selected(|style| style.bg(NAV_ACTIVE_BG))
        .tooltip(styled_tooltip(
            StyledTooltipProps::new(Placement::Right)
                .offset(TooltipOffset::Loose)
                .disabled(move || !appearance.is_collapsed()),
            meta.label,
        ))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap_3()
                .style_when(move || appearance.is_collapsed(), Styled::justify_center)
                .child(icon_svg(meta.icon, IconSize::Medium).text_color(move || {
                    if selected() {
                        NAV_ACTIVE_INK
                    } else {
                        MUTED_INK
                    }
                }))
                .child(
                    control_text(meta.label)
                        .text_color(move || if selected() { NAV_ACTIVE_INK } else { INK })
                        .style_when(selected, |style| style.font_weight(FontWeight::BOLD))
                        .style_when(move || appearance.is_collapsed(), Styled::hidden),
                ),
        );
    genshin_go_ui::keyboard::register_button(button, Rc::new(move || page.set(target)), None).0
}

fn account_card(
    page: Signal<Page>,
    appearance: PreferencesController,
    account: &AccountSidebarState,
) -> View {
    let selected = move || page.get() == Page::Account;
    let avatar_collapsed = Rc::clone(&account.avatar);
    let tooltip = Rc::clone(&account.subtitle_tooltip);
    let expanded_content = account_card_expanded(appearance, selected, account);

    let collapsed_content = view()
        .w_full()
        .items_center()
        .justify_center()
        .style_when(move || !appearance.is_collapsed(), Styled::hidden)
        .child(circular_avatar(
            32.0,
            move || avatar_collapsed(),
            "账号头像",
        ));

    let card = view()
        .test_id("nav-account")
        .w_full()
        .min_w(px(0.0))
        .rounded(px(6.0))
        .p_2()
        .border_1()
        .border_color(BORDER)
        .bg(CARD)
        .hover(|style| style.bg(NAV_HOVER_BG))
        .active(|style| style.bg(BUTTON_PRESS_BG))
        .selected(|style| style.bg(NAV_ACTIVE_BG))
        .style_when(
            move || appearance.is_collapsed(),
            |style| {
                style
                    .h(px(40.0))
                    .p_1()
                    .items_center()
                    .justify_center()
                    .border_color(SURFACE)
                    .bg(SURFACE)
            },
        )
        .role(AccessibilityRole::Link)
        .label("账号管理")
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            current: selected().then_some(AccessibilityCurrent::Page),
            ..Default::default()
        })
        .tooltip(styled_tooltip(
            StyledTooltipProps::new(Placement::Right).offset(TooltipOffset::Loose),
            move || SharedString::from((tooltip)()),
        ))
        .child(expanded_content)
        .child(collapsed_content);

    genshin_go_ui::keyboard::register_button(card, Rc::new(move || page.set(Page::Account)), None).0
}

fn account_card_expanded(
    appearance: PreferencesController,
    selected: impl Fn() -> bool + Copy + 'static,
    account: &AccountSidebarState,
) -> View {
    let title = Rc::clone(&account.title);
    let subtitle = Rc::clone(&account.subtitle);
    let avatar_expanded = Rc::clone(&account.avatar);
    let status_tone = Rc::clone(&account.status_tone);
    let status_title = Rc::clone(&account.status_title);
    let status_subtitle = Rc::clone(&account.status_subtitle);

    view()
        .w_full()
        .min_w(px(0.0))
        .gap_2()
        .style_when(move || appearance.is_collapsed(), Styled::hidden)
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap_2()
                .child(circular_avatar(32.0, move || avatar_expanded(), "账号头像"))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            control_text(move || SharedString::from(title()))
                                .font_weight(FontWeight::SEMIBOLD)
                                .style_when(selected, |style| style.font_weight(FontWeight::BOLD))
                                .text_color(move || if selected() { NAV_ACTIVE_INK } else { INK }),
                        )
                        .child(
                            meta_text(move || SharedString::from(subtitle()))
                                .tabular_nums()
                                .text_color(move || {
                                    if selected() {
                                        NAV_ACTIVE_INK
                                    } else {
                                        MUTED_INK
                                    }
                                }),
                        ),
                )
                .child(
                    icon_svg(CHEVRON_RIGHT, IconSize::Small).text_color(move || {
                        if selected() {
                            NAV_ACTIVE_INK
                        } else {
                            MUTED_INK
                        }
                    }),
                ),
        )
        .child(hairline())
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .gap_1()
                .child(
                    view()
                        .w_full()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(reactive_status_dot(DotSize::Small, move || status_tone()))
                        .child(
                            control_text(move || SharedString::from(status_title()))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || if selected() { NAV_ACTIVE_INK } else { INK }),
                        ),
                )
                .child(
                    meta_text(move || SharedString::from(status_subtitle())).text_color(
                        move || {
                            if selected() {
                                NAV_ACTIVE_INK
                            } else {
                                MUTED_INK
                            }
                        },
                    ),
                ),
        )
}

pub(super) fn panel<E: IntoElement>(
    page: Signal<Page>,
    target: Page,
    appearance: PreferencesController,
    content: impl FnOnce() -> E,
) -> Scroll {
    panel_with_actions(page, target, appearance, || None, content)
}

/// 页面骨架：居中限宽容器、唯一页头与内容区，滚动条始终留在视口右侧边缘。
pub(super) fn panel_with_actions<E: IntoElement>(
    page: Signal<Page>,
    target: Page,
    appearance: PreferencesController,
    actions: impl FnOnce() -> Option<View>,
    content: impl FnOnce() -> E,
) -> Scroll {
    let body = genshin_go_ui::keyboard::with_scope(move || page.get_untracked() == target, content);
    scroll()
        .flex_1()
        .style_when(move || page.get() != target, Styled::hidden)
        .child(
            view().w_full().min_w(px(0.0)).items_center().child(
                view()
                    .test_id("launcher-page-shell")
                    .w_full()
                    .max_w(px(target.max_width()))
                    .min_w(px(0.0))
                    .p(move || {
                        px(if appearance.narrow_content() {
                            12.0
                        } else {
                            28.0
                        })
                    })
                    .gap_3()
                    .child(
                        view()
                            .test_id("launcher-page-title")
                            .w_full()
                            .flex_row()
                            .flex_wrap()
                            .items_start()
                            .gap_3()
                            .child(
                                view()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .gap_1()
                                    .child(page_title(target.label()).tabular_nums())
                                    .child(target.subtitle().map(|subtitle| {
                                        muted_text(subtitle).tabular_nums().w_full().min_w(px(0.0))
                                    })),
                            )
                            .child(genshin_go_ui::keyboard::with_scope(
                                move || page.get_untracked() == target,
                                actions,
                            )),
                    )
                    .child(body.into_element()),
            ),
        )
}
