//! Reusable workbench UI primitives and UX composite components.

use crate::keyboard::{
    FocusHandle, register_button, register_button_with_handle, register_input, restore_focus,
    with_modal_scope,
};
use crate::spacing::{MICRO, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_6};
use crate::tokens::{
    BORDER, CARD, CONTROL, DANGER_INK, DANGER_SOLID_BG, DANGER_SOLID_INK, DIALOG_BACKDROP, INK,
    MUTED_INK, NAV_ACTIVE_BG, NAV_ACTIVE_INK, PRIMARY_BG, PRIMARY_INK, SWITCH_OFF_THUMB,
    SWITCH_OFF_TRACK, SWITCH_ON_THUMB, SWITCH_ON_TRACK, TOOLTIP_BG, TOOLTIP_INK, Tone,
};
use crate::typography::{BODY, CARD_HEADING, CONTROL as CONTROL_TEXT, META};
use nsh_base::tooltip;
use nsh_core::element::{Dialog, ImageSrc, Input, IntoProp, KeyOptions, input, on_key_with, svg};
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use nsh_core::{AccessibilityState, Checked};
use std::rc::Rc;

/// Configuration for [`confirm_dialog`].
#[derive(Clone)]
pub struct ConfirmDialogProps {
    /// Test identifier attached to the dialog root.
    pub dialog_test_id: &'static str,
    /// Test identifier attached to the dialog card container.
    pub card_test_id: &'static str,
    /// Test identifier attached to the body description text.
    pub body_test_id: &'static str,
    /// Test identifier attached to the cancel button.
    pub cancel_test_id: &'static str,
    /// Test identifier attached to the confirm button.
    pub accept_test_id: &'static str,
    /// Short dialog heading ending with a question mark when confirming an action.
    pub title: SharedString,
    /// Player-facing explanation of scope and consequences.
    pub body: SharedString,
    /// Label for the safe default cancel button.
    pub cancel_label: SharedString,
    /// Label for the confirmation action button.
    pub accept_label: SharedString,
    /// Whether the confirmation performs an irreversible destructive change.
    pub destructive: bool,
    /// Optional focus handle restored when the dialog closes.
    pub restore_to: Option<FocusHandle>,
}

/// Renders an inline SVG icon sized to `size` points.
#[must_use]
pub fn icon_svg(markup: &'static str, size: f32) -> Svg {
    svg(ImageSrc::svg_markup(markup)).w(px(size)).h(px(size))
}

/// Builds a compact theme-aware tooltip element.
pub fn styled_tooltip<M>(
    placement: Placement,
    offset: f32,
    disabled: impl IntoProp<bool, M>,
    label: impl IntoReactive<SharedString>,
) -> nsh_base::TooltipElement {
    tooltip()
        .placement(placement)
        .offset(px(offset))
        .delay(150.0)
        .disabled(disabled)
        .px(px(SPACE_2))
        .py(px(SPACE_1))
        .rounded(px(RADIUS_CONTROL))
        .bg(TOOLTIP_BG)
        .text_color(TOOLTIP_INK)
        .child(text(label).text_size(px(META)))
}

fn button_frame(label: impl Into<String>) -> View {
    view()
        .px(px(SPACE_4))
        .py(px(SPACE_2))
        .rounded(px(RADIUS_CONTROL))
        .role(AccessibilityRole::Button)
        .child(
            text(label.into())
                .text_size(px(CONTROL_TEXT))
                .min_w(px(0.0)),
        )
}

/// Builds a neutral focus-registered action button without background chrome.
pub fn action_button(label: impl Into<String>, action: impl Fn() + 'static) -> View {
    action_button_with(label, action, None).0
}

/// Builds a reactive-label focus-registered action button without background chrome.
pub fn reactive_action_button(
    label: impl IntoReactive<SharedString>,
    action: impl Fn() + 'static,
) -> View {
    let base = view()
        .px(px(SPACE_4))
        .py(px(SPACE_2))
        .rounded(px(RADIUS_CONTROL))
        .role(AccessibilityRole::Button)
        .child(text(label).text_size(px(CONTROL_TEXT)).min_w(px(0.0)));
    register_button(base, Rc::new(action), None).0
}

/// Builds an action button with an optional `enabled` guard and returns its [`FocusHandle`].
pub fn action_button_with(
    label: impl Into<String>,
    action: impl Fn() + 'static,
    enabled: Option<Rc<dyn Fn() -> bool>>,
) -> (View, Option<FocusHandle>) {
    register_button(button_frame(label), Rc::new(action), enabled)
}

/// Builds a standard secondary button with a `CARD` surface and hairline border.
pub fn button(label: impl Into<String>, action: impl Fn() + 'static) -> impl IntoElement {
    secondary_button_style(action_button(label, action))
}

/// Applies secondary hairline button styling to `button`.
#[must_use]
pub fn secondary_button_style(button: View) -> View {
    button
        .bg(CARD)
        .text_color(INK)
        .border_1()
        .border_color(BORDER)
}

/// Builds the sole high-emphasis primary action button.
pub fn primary_button(label: impl Into<String>, action: impl Fn() + 'static) -> View {
    let button = primary_button_style(button_frame(label));
    register_button(button, Rc::new(action), None).0
}

/// Applies primary solid button styling to `button`.
#[must_use]
pub fn primary_button_style(button: View) -> View {
    button.bg(PRIMARY_BG).text_color(PRIMARY_INK)
}

/// Builds a solid destructive confirmation button.
pub fn danger_button(label: impl Into<String>, action: impl Fn() + 'static) -> View {
    let button = danger_button_style(button_frame(label));
    register_button(button, Rc::new(action), None).0
}

/// Applies solid destructive button styling to `button`.
#[must_use]
pub fn danger_button_style(button: View) -> View {
    button.bg(DANGER_SOLID_BG).text_color(DANGER_SOLID_INK)
}

/// Builds a focus-registered secondary button and returns its [`FocusHandle`].
pub fn focusable_button(
    label: impl Into<String>,
    action: impl Fn(Option<FocusHandle>) + 'static,
) -> (View, Option<FocusHandle>) {
    let base = secondary_button_style(button_frame(label));
    register_button_with_handle(base, action, None)
}

/// Builds a standard `CARD` surface container with hairline border and `16px` padding.
#[must_use]
pub fn card_surface() -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .p(px(SPACE_4))
        .rounded(px(RADIUS_CONTROL))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .gap(px(SPACE_2))
}

/// Builds a `16px` semibold card or section heading.
pub fn card_heading(label: impl Into<SharedString>) -> impl IntoElement {
    crate::typography::card_heading(label.into())
}

/// Builds a `label: value` property row with a fixed `96px` muted label column.
#[must_use]
pub fn property_line(label: &'static str, value: impl IntoReactive<SharedString>) -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_baseline()
        .gap(px(SPACE_2))
        .child(
            text(label)
                .w(px(96.0))
                .flex_shrink_0()
                .text_size(px(BODY))
                .text_color(MUTED_INK),
        )
        .child(
            text(value)
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(BODY))
                .text_color(INK),
        )
}

/// Builds the shared page metadata status strip with default test identifier `"page-status-strip"`.
pub fn status_strip(entries: impl IntoIterator<Item = (SharedString, SharedString)>) -> View {
    status_strip_with_id("page-status-strip", entries)
}

/// Builds the shared page metadata status strip with a page-specific test identifier.
pub fn status_strip_with_id(
    test_id: &'static str,
    entries: impl IntoIterator<Item = (SharedString, SharedString)>,
) -> View {
    view()
        .test_id(test_id)
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_3))
        .px(px(SPACE_3))
        .py(px(SPACE_2))
        .rounded(px(RADIUS_CONTROL))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .children(entries.into_iter().map(|(label, value)| {
            view()
                .flex_row()
                .items_center()
                .gap(px(SPACE_1))
                .child(text(label).text_size(px(META)).text_color(MUTED_INK))
                .child(
                    text(value)
                        .text_size(px(BODY))
                        .text_color(INK)
                        .tabular_nums(),
                )
                .into_element()
        }))
}

/// Builds a compact pill badge with explicit `bg` and `ink` colors.
#[must_use]
pub fn pill_badge(
    label: impl IntoReactive<SharedString>,
    bg: AdaptiveColor,
    ink: AdaptiveColor,
) -> View {
    build_pill_badge(None, label, bg, ink)
}

/// Builds a compact pill badge whose inner label carries `text_test_id`.
#[must_use]
pub fn pill_badge_with_text_id(
    text_test_id: &str,
    label: impl IntoReactive<SharedString>,
    bg: AdaptiveColor,
    ink: AdaptiveColor,
) -> View {
    build_pill_badge(Some(text_test_id), label, bg, ink)
}

fn build_pill_badge(
    text_test_id: Option<&str>,
    label: impl IntoReactive<SharedString>,
    bg: AdaptiveColor,
    ink: AdaptiveColor,
) -> View {
    let mut text_node = text(label)
        .text_size(px(META))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink);
    if let Some(id) = text_test_id {
        text_node = text_node.test_id(id);
    }
    view()
        .flex_shrink_0()
        .px(px(SPACE_2))
        .py(px(MICRO))
        .rounded_full()
        .bg(bg)
        .child(text_node)
}

/// Builds a neutral lightweight pill badge that does not compete with primary buttons.
#[must_use]
pub fn quiet_badge(label: impl Into<SharedString>) -> View {
    tone_badge(label.into(), Tone::Neutral)
}

/// Builds a compact semantic pill badge styled from [`Tone`].
#[must_use]
pub fn tone_badge(label: impl IntoReactive<SharedString>, tone: Tone) -> View {
    let (bg, _, ink) = tone.colors();
    pill_badge(label, bg, ink)
}

/// Builds a pill badge whose semantic [`Tone`] updates reactively.
pub fn reactive_tone_badge(
    label: impl IntoReactive<SharedString>,
    text_test_id: Option<&str>,
    tone: impl Fn() -> Tone + Copy + 'static,
) -> View {
    let mut text_node = text(label)
        .text_size(px(META))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(move || tone().colors().2);
    if let Some(id) = text_test_id {
        text_node = text_node.test_id(id);
    }
    view()
        .flex_shrink_0()
        .px(px(SPACE_2))
        .py(px(MICRO))
        .rounded_full()
        .bg(move || tone().colors().0)
        .child(text_node)
}

/// Builds a circular semantic status indicator dot.
#[must_use]
pub fn status_dot(size: f32, color: AdaptiveColor) -> View {
    view()
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
        .rounded_full()
        .bg(color)
}

/// Builds a rounded linear progress bar clamped cleanly to `[0.0, 1.0]`.
pub fn progress_bar(
    height: f32,
    track: AdaptiveColor,
    fill: AdaptiveColor,
    fraction: impl Fn() -> f32 + 'static,
) -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .h(px(height))
        .rounded_full()
        .bg(track)
        .child(
            view()
                .h_full()
                .rounded_full()
                .bg(fill)
                .w(move || relative(fraction().clamp(0.0, 1.0))),
        )
}

/// Builds a `1px` full-width hairline horizontal divider.
#[must_use]
pub fn hairline() -> View {
    view().w_full().h(px(1.0)).bg(BORDER)
}

/// Builds an accessible `44×24` toggle switch registered in keyboard navigation.
pub fn toggle_switch(
    test_id: &str,
    accessibility_label: impl Into<String>,
    checked: impl Fn() -> bool + 'static,
    on_toggle: impl Fn() + 'static,
) -> (View, Option<FocusHandle>) {
    toggle_switch_sized(
        test_id,
        accessibility_label,
        checked,
        on_toggle,
        (44.0, 24.0, 3.0, 18.0),
    )
}

/// Builds an accessible toggle switch with custom dimensions `(width, height, padding, thumb)`.
pub fn toggle_switch_sized(
    test_id: &str,
    accessibility_label: impl Into<String>,
    checked: impl Fn() -> bool + 'static,
    on_toggle: impl Fn() + 'static,
    (width, height, padding, thumb): (f32, f32, f32, f32),
) -> (View, Option<FocusHandle>) {
    let checked: Rc<dyn Fn() -> bool> = Rc::new(checked);
    let checked_state = checked.clone();
    let checked_bg = checked.clone();
    let checked_end = checked.clone();
    let checked_start = checked.clone();
    let checked_thumb = checked;
    let track = view()
        .test_id(test_id)
        .w(px(width))
        .h(px(height))
        .p(px(padding))
        .rounded_full()
        .flex_row()
        .items_center()
        .role(AccessibilityRole::Switch)
        .label(accessibility_label.into())
        .accessibility_state(move || AccessibilityState {
            checked: Some(if checked_state() {
                Checked::True
            } else {
                Checked::False
            }),
            ..Default::default()
        })
        .bg(move || {
            if checked_bg() {
                SWITCH_ON_TRACK
            } else {
                SWITCH_OFF_TRACK
            }
        })
        .style_when(move || checked_end(), Styled::justify_end)
        .style_when(move || !checked_start(), Styled::justify_start)
        .child(view().w(px(thumb)).h(px(thumb)).rounded_full().bg(move || {
            if checked_thumb() {
                SWITCH_ON_THUMB
            } else {
                SWITCH_OFF_THUMB
            }
        }));
    register_button_with_handle(track, move |_| on_toggle(), None)
}

/// Builds a selectable chip or filter button reflecting `selected`.
pub fn selectable_button(
    test_id: &'static str,
    label: impl Into<String>,
    selected: impl Fn() -> bool + Copy + 'static,
    action: impl Fn() + 'static,
) -> View {
    action_button(label, action)
        .test_id(test_id)
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            ..Default::default()
        })
        .border_1()
        .border_color(BORDER)
        .bg(move || if selected() { NAV_ACTIVE_BG } else { CARD })
        .text_color(move || {
            if selected() {
                NAV_ACTIVE_INK
            } else {
                MUTED_INK
            }
        })
        .style_when(selected, |style| style.font_weight(FontWeight::SEMIBOLD))
}

/// Builds a segmented control track containing mutually exclusive [`segment_button`] options.
pub fn segmented_control(segments: impl IntoIterator<Item = View>) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .p(px(MICRO))
        .gap(px(MICRO))
        .rounded(px(RADIUS_CONTROL))
        .bg(CONTROL)
        .border_1()
        .border_color(BORDER)
        .children(segments)
}

/// Builds a single option button inside a [`segmented_control`].
pub fn segment_button(
    test_id: &'static str,
    label: impl Into<String>,
    selected: impl Fn() -> bool + Copy + 'static,
    action: impl Fn() + 'static,
) -> View {
    let base = view()
        .test_id(test_id)
        .px(px(SPACE_3))
        .py(px(SPACE_1))
        .rounded(px(RADIUS_CONTROL))
        .role(AccessibilityRole::Button)
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            ..Default::default()
        })
        .bg(move || {
            if selected() {
                CARD
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .border_1()
        .border_color(BORDER)
        .text_color(move || if selected() { INK } else { MUTED_INK })
        .style_when(selected, |style| style.font_weight(FontWeight::SEMIBOLD))
        .child(text(label.into()).text_size(px(BODY)).min_w(px(0.0)));
    register_button(base, Rc::new(action), None).0
}

/// Builds a non-blocking status, warning, or error banner styled from [`Tone`].
#[must_use]
pub fn alert_banner(tone: Tone, message: impl IntoReactive<SharedString>) -> View {
    let (bg, border, ink) = tone.colors();
    view()
        .w_full()
        .min_w(px(0.0))
        .p(px(SPACE_3))
        .rounded(px(RADIUS_CONTROL))
        .bg(bg)
        .border_1()
        .border_color(border)
        .child(
            text(message)
                .w_full()
                .min_w(px(0.0))
                .text_size(px(BODY))
                .text_color(ink),
        )
}

/// Builds a standard empty-state card with explanation and an optional single call-to-action.
#[must_use]
pub fn empty_state(
    title: impl IntoReactive<SharedString>,
    description: impl IntoReactive<SharedString>,
    action: Option<View>,
) -> View {
    card_surface()
        .gap(px(SPACE_3))
        .child(
            text(title)
                .w_full()
                .min_w(px(0.0))
                .text_size(px(CARD_HEADING))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(INK),
        )
        .child(
            text(description)
                .w_full()
                .min_w(px(0.0))
                .text_size(px(BODY))
                .text_color(MUTED_INK),
        )
        .child(action.map(|cta| view().flex_row().flex_wrap().child(cta)))
}

/// Builds a labeled form row with an inline validation or error line below the control.
#[must_use]
pub fn field_row(
    label: impl IntoReactive<SharedString>,
    control: impl IntoElement,
    error: Option<SharedString>,
) -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .gap(px(SPACE_2))
        .child(
            text(label)
                .w_full()
                .min_w(px(0.0))
                .text_size(px(BODY))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(INK),
        )
        .child(control.into_element())
        .child(error.map(|message| {
            text(message)
                .w_full()
                .min_w(px(0.0))
                .text_size(px(META))
                .text_color(DANGER_INK)
        }))
}

/// Builds a standard text input registered with keyboard focus and `DESIGN.md` surface tokens.
#[must_use]
pub fn styled_input() -> Input {
    register_input(
        input()
            .h(px(36.0))
            .min_w(px(0.0))
            .px(px(SPACE_3))
            .rounded(px(RADIUS_CONTROL))
            .bg(CARD)
            .border_1()
            .border_color(BORDER)
            .text_size(px(CONTROL_TEXT))
            .text_color(INK),
    )
}

fn dialog_button(
    test_id: &'static str,
    label: SharedString,
    primary: bool,
    destructive: bool,
    action: Rc<dyn Fn()>,
) -> (View, Option<FocusHandle>) {
    let mut frame = view()
        .test_id(test_id)
        .px(px(SPACE_4))
        .py(px(SPACE_2))
        .rounded(px(RADIUS_CONTROL))
        .role(AccessibilityRole::Button)
        .label(label.clone())
        .child(
            text(label)
                .min_w(px(0.0))
                .text_size(px(CONTROL_TEXT))
                .font_weight(if primary {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                }),
        );
    frame = if primary && destructive {
        danger_button_style(frame)
    } else if primary {
        primary_button_style(frame)
    } else {
        secondary_button_style(frame)
    };
    register_button_with_handle(frame, move |_| action(), None)
}

/// Builds a modal confirmation dialog with focus trap, safe cancel default on `Enter`/`Escape`, and focus restoration.
pub fn confirm_dialog(
    props: ConfirmDialogProps,
    on_cancel: impl Fn() + 'static,
    on_confirm: impl Fn() + 'static,
) -> Dialog {
    let cancel: Rc<dyn Fn()> = Rc::new(on_cancel);
    let confirm: Rc<dyn Fn()> = Rc::new(on_confirm);
    let ConfirmDialogProps {
        dialog_test_id,
        card_test_id,
        body_test_id,
        cancel_test_id,
        accept_test_id,
        title,
        body,
        cancel_label,
        accept_label,
        destructive,
        restore_to,
    } = props;

    with_modal_scope(restore_to, move || {
        let escape_cancel = cancel.clone();
        on_key_with(
            "escape",
            KeyOptions {
                when: When::Always,
                ..KeyOptions::default()
            },
            move |_| escape_cancel(),
        );

        let (cancel_btn, cancel_handle) =
            dialog_button(cancel_test_id, cancel_label, false, false, cancel.clone());
        restore_focus(cancel_handle);

        let (accept_btn, _) =
            dialog_button(accept_test_id, accept_label, true, destructive, confirm);

        let backdrop_color = DIALOG_BACKDROP.opacity(0.45);
        let modal_cancel = cancel;
        nsh_base::dialog()
            .test_id(dialog_test_id)
            .role(AccessibilityRole::AlertDialog)
            .label(title.clone())
            .close_on_escape(true)
            .close_on_backdrop_press(false)
            .on_cancel(move || modal_cancel())
            .flex_1()
            .w_full()
            .h_full()
            .bg(backdrop_color)
            .items_center()
            .justify_center()
            .p(px(SPACE_4))
            .child(
                view()
                    .test_id(card_test_id)
                    .w_full()
                    .max_w(px(460.0))
                    .p(px(SPACE_6))
                    .gap(px(SPACE_4))
                    .rounded(px(RADIUS_CONTROL))
                    .bg(CARD)
                    .border_1()
                    .border_color(BORDER)
                    .child(
                        text(title)
                            .w_full()
                            .min_w(px(0.0))
                            .text_size(px(CARD_HEADING))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(INK),
                    )
                    .child(
                        text(body)
                            .test_id(body_test_id)
                            .w_full()
                            .min_w(px(0.0))
                            .text_size(px(BODY))
                            .text_color(MUTED_INK),
                    )
                    .child(
                        view()
                            .w_full()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_end()
                            .gap(px(SPACE_2))
                            .child(cancel_btn)
                            .child(accept_btn),
                    ),
            )
    })
}
