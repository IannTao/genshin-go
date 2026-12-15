use super::PreferencesController;
use genshin_go_ui::components::{IconSize, icon_button, icon_svg};
use genshin_go_ui::icons;
use genshin_go_ui::tokens::{INK, SURFACE};
use genshin_go_ui::typography::control_text;
use nsh_core::Checked;
use nsh_core::element::desktop::title_bar;
use nsh_core::prelude::*;

/// The launcher's title bar: the app draws it because the window hides the
/// system's (`nsh.json` `"window".titleBar`, `apps/desktop/src/main.rs`).
///
/// `title_bar()` reports the platform's window controls in points: Windows'
/// caption buttons take the right edge, macOS's traffic lights the left. The
/// row's padding comes from those widths plus the design's `12px` edge
/// spacing, so no control is drawn under them and the same space is the drag
/// region. The whole row drags the window and a double click maximizes it, as
/// the system's title bar does; the buttons inside still take their presses.
pub(super) fn topbar(appearance: PreferencesController) -> View {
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
            if PreferencesController::is_dark() {
                "切换浅色模式"
            } else {
                "切换深色模式"
            }
        },
        move || AccessibilityState {
            pressed: Some(if PreferencesController::is_dark() {
                Checked::True
            } else {
                Checked::False
            }),
            ..Default::default()
        },
        move || {
            if PreferencesController::is_dark() {
                icons::SUN
            } else {
                icons::MOON
            }
        },
        move || appearance.toggle_dark(),
    );
    view()
        .test_id("launcher-topbar")
        .h(px(48.0))
        .flex_shrink(0.0)
        .flex_row()
        .items_center()
        .window_drag(true)
        .pl(move || title_bar().left + px(12.0))
        .pr(move || title_bar().right + px(12.0))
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
                .child(control_text("Genshin-Go").font_weight(FontWeight::SEMIBOLD)),
        )
        .child(view().flex_1())
        .child(theme_toggle)
}
