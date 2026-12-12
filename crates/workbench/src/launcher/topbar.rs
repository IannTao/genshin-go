use super::{WorkbenchAppearance, icons};
use genshin_go_ui::components::{IconSize, icon_button, icon_svg};
use genshin_go_ui::tokens::{INK, SURFACE};
use nsh_core::Checked;
use nsh_core::prelude::*;

pub(super) fn topbar(appearance: WorkbenchAppearance) -> View {
    let sidebar_toggle = icon_button(
        "launcher-sidebar-toggle",
        move || {
            if appearance.is_collapsed() {
                "展开侧栏"
            } else {
                "收起侧栏"
            }
        },
        move || AccessibilityState {
            expanded: Some(!appearance.is_collapsed()),
            ..Default::default()
        },
        move || {
            if appearance.is_collapsed() {
                icons::PANEL_LEFT_OPEN
            } else {
                icons::PANEL_LEFT_CLOSE
            }
        },
        move || appearance.toggle_sidebar(),
    );
    let theme_toggle = icon_button(
        "launcher-theme-toggle",
        move || {
            if WorkbenchAppearance::is_dark() {
                "切换浅色模式"
            } else {
                "切换深色模式"
            }
        },
        move || AccessibilityState {
            pressed: Some(if WorkbenchAppearance::is_dark() {
                Checked::True
            } else {
                Checked::False
            }),
            ..Default::default()
        },
        move || {
            if WorkbenchAppearance::is_dark() {
                icons::SUN
            } else {
                icons::MOON
            }
        },
        move || appearance.toggle_dark(),
    );
    view()
        .test_id("launcher-topbar")
        .window_drag(cfg!(target_os = "windows"))
        .h(px(46.0))
        .flex_shrink(0.0)
        .flex_row()
        .items_center()
        .px_3()
        .gap_3()
        .bg(SURFACE)
        .text_color(INK)
        .child(sidebar_toggle)
        .child(
            view()
                .test_id("launcher-brand")
                .flex_row()
                .items_center()
                .gap_2()
                .child(icon_svg(icons::COMPASS, IconSize::Medium).text_color(INK))
                .child(
                    text("Genshin Go")
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD),
                ),
        )
        .child(view().flex_1())
        .child(theme_toggle)
}
