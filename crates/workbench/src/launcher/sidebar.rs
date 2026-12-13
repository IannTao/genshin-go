use super::{Page, WorkbenchAppearance};
use genshin_go_ui::components::{
    IconSize, StyledTooltipProps, TooltipOffset, hairline, icon_svg, styled_tooltip,
};
use genshin_go_ui::tokens::{
    ACCENT, INK, MUTED_INK, NAV_ACTIVE_BG, NAV_ACTIVE_INK, NAV_HOVER_BG, SURFACE,
};
use genshin_go_ui::typography::{control_text, muted_text, page_title};
use nsh_core::AccessibilityCurrent;
use nsh_core::prelude::*;
use std::rc::Rc;

pub(super) fn sidebar(
    page: Signal<Page>,
    appearance: WorkbenchAppearance,
    has_desktop: bool,
    download_status: Option<View>,
) -> View {
    let settings = view()
        .test_id("launcher-sidebar-bottom")
        .gap_2()
        .child(hairline())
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
            scroll().flex_1().min_h(px(0.0)).child(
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

fn page_button(page: Signal<Page>, target: Page, appearance: WorkbenchAppearance) -> View {
    let selected = move || page.get() == target;
    let meta = target.meta();
    let button = view()
        .test_id(meta.test_id)
        .h(px(40.0))
        .rounded(px(6.0))
        .flex_row()
        .items_center()
        .px(move || px(if appearance.is_collapsed() { 4.0 } else { 8.0 }))
        .gap(move || px(if appearance.is_collapsed() { 0.0 } else { 8.0 }))
        .role(AccessibilityRole::Button)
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
                .w(px(2.0))
                .h(px(20.0))
                .flex_shrink_0()
                .rounded(px(2.0))
                .bg(move || {
                    if selected() {
                        ACCENT
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                })
                .style_when(move || appearance.is_collapsed(), Styled::hidden),
        )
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
                        .style_when(selected, |style| style.font_weight(FontWeight::SEMIBOLD))
                        .style_when(move || appearance.is_collapsed(), Styled::hidden),
                ),
        );
    genshin_go_ui::keyboard::register_button(button, Rc::new(move || page.set(target)), None).0
}

pub(super) fn panel<E: IntoElement>(
    page: Signal<Page>,
    target: Page,
    appearance: WorkbenchAppearance,
    content: impl FnOnce() -> E,
) -> Scroll {
    panel_with_actions(page, target, appearance, || None, content)
}

/// 页面骨架：唯一页头（标题 + 13px 副标题 + 可选右侧操作区）与内容区。
pub(super) fn panel_with_actions<E: IntoElement>(
    page: Signal<Page>,
    target: Page,
    appearance: WorkbenchAppearance,
    actions: impl FnOnce() -> Option<View>,
    content: impl FnOnce() -> E,
) -> Scroll {
    let body = genshin_go_ui::keyboard::with_scope(move || page.get_untracked() == target, content);
    scroll()
        .flex_1()
        .style_when(move || page.get() != target, Styled::hidden)
        .child(
            view()
                .w_full()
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
                                .child(
                                    muted_text(target.subtitle())
                                        .tabular_nums()
                                        .w_full()
                                        .min_w(px(0.0)),
                                ),
                        )
                        .child(genshin_go_ui::keyboard::with_scope(
                            move || page.get_untracked() == target,
                            actions,
                        )),
                )
                .child(body.into_element()),
        )
}
