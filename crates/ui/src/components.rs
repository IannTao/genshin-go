//! Reusable workbench UI primitives and UX composite components.

use crate::icons::{
    ALERT_CIRCLE, ALERT_TRIANGLE, CHECK_CIRCLE, CHEVRON_DOWN, CHEVRON_RIGHT, CHEVRON_UP, INFO, USER,
};
use crate::keyboard::{
    FocusGroup, FocusHandle, create_focus_group, register_button, register_button_in_group,
    register_button_with_handle, register_input, restore_focus, with_modal_scope,
};
use crate::motion;
use crate::spacing::{
    MICRO, RADIUS_CONTROL, RADIUS_INNER, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_6,
};
use crate::tokens::{
    BORDER, BUTTON_HOVER_BG, BUTTON_PRESS_BG, CARD, CARD_HOVER_BG, CONTROL, CONTROL_HOVER_BG,
    DANGER_HOVER_BG, DANGER_INK, DANGER_PRESS_BG, DANGER_SOLID_BG, DANGER_SOLID_INK,
    DIALOG_BACKDROP, DIALOG_SURFACE, DISABLED_INK, HIGHLIGHT_BADGE_BG, HIGHLIGHT_BADGE_INK,
    INFO_BADGE_BG, INFO_BADGE_INK, INK, MUTED_INK, NAV_ACTIVE_BG, NAV_ACTIVE_INK, NAV_HOVER_BG,
    NEGATIVE_BADGE_BG, NEGATIVE_BADGE_INK, POSITIVE_BADGE_BG, POSITIVE_BADGE_INK, PRIMARY_BG,
    PRIMARY_HOVER_BG, PRIMARY_INK, PRIMARY_PRESS_BG, PROGRESS_TRACK, RARITY_FIVE_BG,
    RARITY_FIVE_INK, RARITY_FOUR_BG, RARITY_FOUR_INK, RARITY_OTHER_BG, RARITY_OTHER_INK,
    SUBTLE_BADGE_BG, SURFACE, SWITCH_OFF_THUMB, SWITCH_OFF_TRACK, SWITCH_ON_THUMB, SWITCH_ON_TRACK,
    TOOLTIP_BG, TOOLTIP_INK, Tone, WARNING_BADGE_BG, WARNING_BADGE_INK,
};
use crate::typography::{
    BODY, CARD_HEADING, CONTROL as CONTROL_TEXT, META, control_text, detail_title, meta_text,
    muted_text,
};
use nsh_base::{collapsible, tooltip};
use nsh_core::element::{Dialog, ImageSrc, Input, image, input, svg};
use nsh_core::prelude::*;
use nsh_core::{AccessibilityState, AccessibilityValue, Checked};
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

/// Semantic surface for a pill badge or status chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeTone {
    /// Neutral control surface for low-emphasis metadata.
    Neutral,
    /// Quiet metadata surface that does not compete with actions.
    Subtle,
    /// Terminal green confirmation or active surface.
    Accent,
    /// Warning surface for risk or degraded content.
    Warning,
    /// Danger surface for failures and destructive scope.
    Danger,
    /// Positive status surface for completed or healthy states.
    Positive,
    /// Negative status surface for failed or unhealthy states.
    Negative,
    /// Informational highlight surface.
    Info,
    /// Warm highlight surface for notable but non-dangerous content.
    Highlight,
    /// Five-star rarity surface.
    RarityFive,
    /// Four-star rarity surface.
    RarityFour,
    /// Low-tier rarity surface.
    RarityOther,
}

impl BadgeTone {
    /// Returns `(background, foreground)` colors for this semantic badge tone.
    #[must_use]
    pub const fn colors(self) -> (AdaptiveColor, AdaptiveColor) {
        match self {
            Self::Neutral => (CONTROL, MUTED_INK),
            Self::Subtle => (SUBTLE_BADGE_BG, MUTED_INK),
            Self::Accent => (NAV_ACTIVE_BG, NAV_ACTIVE_INK),
            Self::Warning => (WARNING_BADGE_BG, WARNING_BADGE_INK),
            Self::Danger | Self::Negative => (NEGATIVE_BADGE_BG, NEGATIVE_BADGE_INK),
            Self::Positive => (POSITIVE_BADGE_BG, POSITIVE_BADGE_INK),
            Self::Info => (INFO_BADGE_BG, INFO_BADGE_INK),
            Self::Highlight => (HIGHLIGHT_BADGE_BG, HIGHLIGHT_BADGE_INK),
            Self::RarityFive => (RARITY_FIVE_BG, RARITY_FIVE_INK),
            Self::RarityFour => (RARITY_FOUR_BG, RARITY_FOUR_INK),
            Self::RarityOther => (RARITY_OTHER_BG, RARITY_OTHER_INK),
        }
    }
}

/// Semantic fill for an inline status dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusTone {
    /// Terminal green, ready or active.
    Accent,
    /// Warning, degraded or pending attention.
    Warning,
    /// Failure or destructive state.
    Danger,
    /// Neutral or unknown state.
    Neutral,
    /// Healthy or completed state.
    Positive,
    /// Unhealthy or failed state.
    Negative,
}

impl StatusTone {
    const fn color(self) -> AdaptiveColor {
        match self {
            Self::Accent => crate::tokens::ACCENT,
            Self::Warning => WARNING_BADGE_INK,
            Self::Danger => DANGER_INK,
            Self::Neutral => MUTED_INK,
            Self::Positive => POSITIVE_BADGE_INK,
            Self::Negative => NEGATIVE_BADGE_INK,
        }
    }
}

/// Size tier for an inline status dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DotSize {
    /// Compact `6px` dot for dense table rows.
    Small,
    /// Standard `8px` dot for cards and status strips.
    Medium,
    /// Large `12px` dot for prominent headers.
    Large,
}

impl DotSize {
    const fn points(self) -> f32 {
        match self {
            Self::Small => 6.0,
            Self::Medium => 8.0,
            Self::Large => 12.0,
        }
    }
}

/// Semantic fill for a linear progress bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressTone {
    /// Terminal green progress.
    Accent,
    /// Warning progress.
    Warning,
    /// Danger or failure progress.
    Danger,
    /// Neutral or indeterminate progress.
    Neutral,
}

impl ProgressTone {
    const fn color(self) -> AdaptiveColor {
        match self {
            Self::Accent => crate::tokens::ACCENT,
            Self::Warning => WARNING_BADGE_INK,
            Self::Danger => DANGER_INK,
            Self::Neutral => MUTED_INK,
        }
    }
}

/// Height tier for a linear progress bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressSize {
    /// `4px` slim bar inside dense rows.
    Thin,
    /// Standard `8px` bar.
    Regular,
}

impl ProgressSize {
    const fn points(self) -> f32 {
        match self {
            Self::Thin => 4.0,
            Self::Regular => 8.0,
        }
    }
}

/// Dimension tier for a [`toggle_switch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchSize {
    /// Standard `48 × 24` switch on a `4px` inset grid.
    Regular,
    /// Compact `36 × 20` switch for dense settings rows.
    Compact,
}

impl SwitchSize {
    const fn dimensions(self) -> (f32, f32, f32, f32) {
        match self {
            Self::Regular => (48.0, 24.0, 4.0, 16.0),
            Self::Compact => (36.0, 20.0, 2.0, 16.0),
        }
    }
}

/// Size tier for an inline SVG icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconSize {
    /// `16px` inline icon.
    Small,
    /// Standard `20px` toolbar and navigation icon.
    Medium,
    /// `24px` prominent icon.
    Large,
}

impl IconSize {
    const fn points(self) -> f32 {
        match self {
            Self::Small => 16.0,
            Self::Medium => 20.0,
            Self::Large => 24.0,
        }
    }
}

/// Gap tier between a trigger and its tooltip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TooltipOffset {
    /// `4px` gap for dense toolbars.
    Tight,
    /// Standard `6px` gap.
    Standard,
    /// `8px` gap for icon-only controls.
    Loose,
}

impl TooltipOffset {
    const fn points(self) -> f32 {
        match self {
            Self::Tight => 4.0,
            Self::Standard => 6.0,
            Self::Loose => 8.0,
        }
    }
}

/// Options for [`styled_tooltip`].
#[derive(Clone)]
pub struct StyledTooltipProps {
    /// Side of the trigger the tooltip opens on.
    pub placement: Placement,
    /// Gap tier between the trigger and the tooltip.
    pub offset: TooltipOffset,
    /// Whether the tooltip is suppressed; `None` always shows it.
    pub disabled: Option<Rc<dyn Fn() -> bool>>,
}

impl StyledTooltipProps {
    /// Creates tooltip options for `placement` with a standard gap.
    #[must_use]
    pub fn new(placement: Placement) -> Self {
        Self {
            placement,
            offset: TooltipOffset::Standard,
            disabled: None,
        }
    }

    /// Sets the gap tier.
    #[must_use]
    pub fn offset(mut self, offset: TooltipOffset) -> Self {
        self.offset = offset;
        self
    }

    /// Suppresses the tooltip while `disabled` returns true.
    #[must_use]
    pub fn disabled(mut self, disabled: impl Fn() -> bool + 'static) -> Self {
        self.disabled = Some(Rc::new(disabled));
        self
    }
}

/// Maximum width preset for a text input so fields never stretch across maximized windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputWidth {
    /// `120px` for short numeric values (levels, refinements, talent tiers).
    Compact,
    /// `220px` for 9-10 digit UIDs.
    Uid,
    /// `320px` for inline search and filter boxes.
    Search,
    /// `360px` standard single-line text field.
    #[default]
    Standard,
    /// `520px` for file/folder paths and URLs.
    Path,
    /// Unbounded width inside constrained containers such as modal dialogs.
    Full,
}

impl InputWidth {
    const fn max_points(self) -> Option<f32> {
        match self {
            Self::Compact => Some(120.0),
            Self::Uid => Some(220.0),
            Self::Search => Some(320.0),
            Self::Standard => Some(360.0),
            Self::Path => Some(520.0),
            Self::Full => None,
        }
    }
}

/// Options for [`styled_input_with`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StyledInputProps {
    /// The field's contents were rejected and the field shows an error.
    pub invalid: bool,
    /// No edits are accepted.
    pub disabled: bool,
    /// Maximum width preset applied to the input.
    pub width: InputWidth,
}

/// Size tier for a [`styled_input_sized_with`] field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputSize {
    /// Standard `36px` field used by page-level forms.
    #[default]
    Regular,
    /// Compact `26px` field used inside dense settings groups.
    Compact,
}

impl InputSize {
    const fn metrics(self) -> (f32, f32) {
        match self {
            Self::Regular => (36.0, SPACE_3),
            Self::Compact => (26.0, SPACE_2),
        }
    }

    const fn surface(self) -> (AdaptiveColor, AdaptiveColor) {
        match self {
            Self::Regular => (CARD, BORDER),
            Self::Compact => (
                crate::tokens::SUBTLE_CELL_BG,
                crate::tokens::SUBTLE_CELL_BORDER,
            ),
        }
    }
}

/// Renders an inline SVG icon sized by an [`IconSize`] tier.
#[must_use]
pub fn icon_svg(markup: &'static str, size: IconSize) -> Svg {
    let size = size.points();
    svg(ImageSrc::svg_markup(markup)).w(px(size)).h(px(size))
}

/// Builds a compact theme-aware tooltip element.
pub fn styled_tooltip(
    props: StyledTooltipProps,
    label: impl IntoReactive<SharedString>,
) -> nsh_base::TooltipElement {
    let StyledTooltipProps {
        placement,
        offset,
        disabled,
    } = props;
    let tooltip_element = tooltip()
        .placement(placement)
        .offset(px(offset.points()))
        .delay(if motion::reduced() {
            0.0
        } else {
            motion::TOOLTIP_FIRST_DELAY_MS
        })
        .px(px(SPACE_2))
        .py(px(SPACE_1))
        .rounded(px(RADIUS_CONTROL))
        .bg(TOOLTIP_BG)
        .text_color(TOOLTIP_INK)
        .child(text(label).text_size(px(META)));
    match disabled {
        Some(disabled) => tooltip_element.disabled(move || disabled()),
        None => tooltip_element.disabled(false),
    }
}

fn button_frame(label: impl Into<String>) -> View {
    button_frame_reactive(label.into())
}

fn button_frame_reactive(label: impl IntoReactive<SharedString>) -> View {
    view()
        .px(px(SPACE_4))
        .py(px(SPACE_2))
        .rounded(px(RADIUS_CONTROL))
        .role(AccessibilityRole::Button)
        .cursor_pointer()
        .child(text(label).text_size(px(CONTROL_TEXT)).min_w(px(0.0)))
}

#[derive(Clone, Copy)]
enum ButtonKind {
    Secondary,
    Primary,
    Danger,
}

fn button_surface(button: View, kind: ButtonKind) -> View {
    let (background, hover, pressed, ink) = match kind {
        ButtonKind::Secondary => (CARD, BUTTON_HOVER_BG, BUTTON_PRESS_BG, INK),
        ButtonKind::Primary => (PRIMARY_BG, PRIMARY_HOVER_BG, PRIMARY_PRESS_BG, PRIMARY_INK),
        ButtonKind::Danger => (
            DANGER_SOLID_BG,
            DANGER_HOVER_BG,
            DANGER_PRESS_BG,
            DANGER_SOLID_INK,
        ),
    };
    let scale = motion::press_scale();
    button
        .bg(background)
        .text_color(ink)
        .transition()
        .duration(motion::duration(motion::PRESS_MS))
        .ease_out()
        .hover(move |style| style.bg(hover).duration(motion::duration(motion::MICRO_MS)))
        .active(move |style| {
            style
                .bg(pressed)
                .scale(scale)
                .duration(motion::duration(motion::PRESS_MS))
        })
        .disabled_style(|style| style.opacity(0.5))
}

/// Builds a neutral focus-registered secondary button.
pub fn action_button(label: impl Into<String>, action: impl Fn() + 'static) -> View {
    action_button_with(label, action, None).0
}

/// Builds a reactive-label focus-registered secondary button.
pub fn reactive_action_button(
    label: impl IntoReactive<SharedString>,
    action: impl Fn() + 'static,
) -> View {
    register_button(
        secondary_button_style(button_frame_reactive(label)),
        Rc::new(action),
        None,
    )
    .0
}

/// Builds an action button with an optional `enabled` guard and returns its [`FocusHandle`].
pub fn action_button_with(
    label: impl Into<String>,
    action: impl Fn() + 'static,
    enabled: Option<Rc<dyn Fn() -> bool>>,
) -> (View, Option<FocusHandle>) {
    register_button(
        secondary_button_style(button_frame(label)),
        Rc::new(action),
        enabled,
    )
}

/// Builds a standard secondary button with a `CARD` surface and hairline border.
pub fn button(label: impl Into<String>, action: impl Fn() + 'static) -> View {
    action_button(label, action)
}

/// Applies secondary hairline button styling to `button`.
#[must_use]
pub fn secondary_button_style(button: View) -> View {
    button_surface(
        button.border_1().border_color(BORDER),
        ButtonKind::Secondary,
    )
}

/// Builds the sole high-emphasis primary action button.
pub fn primary_button(label: impl Into<String>, action: impl Fn() + 'static) -> View {
    primary_button_with(label, action, None).0
}

/// Builds a primary solid button with an optional `enabled` guard and returns its [`FocusHandle`].
pub fn primary_button_with(
    label: impl Into<String>,
    action: impl Fn() + 'static,
    enabled: Option<Rc<dyn Fn() -> bool>>,
) -> (View, Option<FocusHandle>) {
    let button = primary_button_style(button_frame(label));
    register_button(button, Rc::new(action), enabled)
}

/// Builds a reactive-label primary solid button with an optional `enabled` guard and returns its [`FocusHandle`].
pub fn reactive_primary_button_with(
    label: impl IntoReactive<SharedString>,
    action: impl Fn() + 'static,
    enabled: Option<Rc<dyn Fn() -> bool>>,
) -> (View, Option<FocusHandle>) {
    let button = primary_button_style(button_frame_reactive(label));
    register_button(button, Rc::new(action), enabled)
}

/// Builds a focus-registered primary solid button and returns its [`FocusHandle`].
pub fn primary_focusable_button(
    label: impl Into<String>,
    action: impl Fn(Option<FocusHandle>) + 'static,
) -> (View, Option<FocusHandle>) {
    let base = primary_button_style(button_frame(label));
    register_button_with_handle(base, action, None)
}

/// Applies primary solid button styling to `button`.
#[must_use]
pub fn primary_button_style(button: View) -> View {
    button_surface(button, ButtonKind::Primary)
}

/// Builds a solid destructive confirmation button.
pub fn danger_button(label: impl Into<String>, action: impl Fn() + 'static) -> View {
    danger_button_with(label, action, None).0
}

/// Builds a solid destructive button with an optional `enabled` guard and returns its [`FocusHandle`].
pub fn danger_button_with(
    label: impl Into<String>,
    action: impl Fn() + 'static,
    enabled: Option<Rc<dyn Fn() -> bool>>,
) -> (View, Option<FocusHandle>) {
    let button = danger_button_style(button_frame(label));
    register_button(button, Rc::new(action), enabled)
}

/// Applies solid destructive button styling to `button`.
#[must_use]
pub fn danger_button_style(button: View) -> View {
    button_surface(button, ButtonKind::Danger)
}

/// Builds a focus-registered secondary button and returns its [`FocusHandle`].
pub fn focusable_button(
    label: impl Into<String>,
    action: impl Fn(Option<FocusHandle>) + 'static,
) -> (View, Option<FocusHandle>) {
    let base = secondary_button_style(button_frame(label));
    register_button_with_handle(base, action, None)
}

/// Builds a square icon-only button with a label, state, icon, and tooltip.
pub fn icon_button(
    test_id: &'static str,
    label: impl Fn() -> &'static str + Copy + 'static,
    state: impl Fn() -> AccessibilityState + 'static,
    icon: impl Fn() -> &'static str + 'static,
    action: impl Fn() + 'static,
) -> View {
    let scale = motion::icon_press_scale();
    register_button(
        view()
            .test_id(test_id)
            .w(px(36.0))
            .h(px(36.0))
            .rounded(px(RADIUS_CONTROL))
            .flex_shrink(0.0)
            .items_center()
            .justify_center()
            .cursor_pointer()
            .role(AccessibilityRole::Button)
            .label(label)
            .accessibility_state(state)
            .transition()
            .duration(motion::duration(motion::MICRO_MS))
            .hover(|style| style.bg(NAV_HOVER_BG))
            .active(move |style| {
                style
                    .bg(BUTTON_PRESS_BG)
                    .scale(scale)
                    .duration(motion::duration(motion::PRESS_MS))
            })
            .tooltip(styled_tooltip(
                StyledTooltipProps::new(Placement::Bottom),
                label,
            ))
            .child(
                svg(move || ImageSrc::svg_markup(icon()))
                    .w(px(IconSize::Medium.points()))
                    .h(px(IconSize::Medium.points())),
            ),
        Rc::new(action),
        None,
    )
    .0
}

/// Builds a standard `CARD` surface container with hairline border and `16px` padding.
///
/// Uses `.items_start()` so standalone buttons and segmented controls keep intrinsic
/// width rather than stretching across the card; full-width blocks set `.w_full()`.
#[must_use]
pub fn card_surface() -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .items_start()
        .p(px(SPACE_4))
        .rounded(px(RADIUS_CONTROL))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .gap(px(SPACE_2))
}

/// Builds a wrapping horizontal toolbar/action row whose buttons align vertically without stretching.
#[must_use]
pub fn action_row() -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_2))
}

/// Builds a vertical form/control stack that aligns intrinsic controls cleanly to the start edge.
#[must_use]
pub fn form_stack() -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .items_start()
        .gap(px(SPACE_2))
}

/// Builds a clickable card surface with shared hover and pressed feedback.
pub fn card_button(action: impl Fn() + 'static) -> View {
    let scale = motion::press_scale();
    let card = card_surface()
        .cursor_pointer()
        .role(AccessibilityRole::Button)
        .transition()
        .duration(motion::duration(motion::PRESS_MS))
        .ease_out()
        .hover(|style| style.bg(CARD_HOVER_BG))
        .active(move |style| {
            style
                .bg(BUTTON_PRESS_BG)
                .scale(scale)
                .duration(motion::duration(motion::PRESS_MS))
        });
    register_button(card, Rc::new(action), None).0
}

/// Builds a `16px` semibold card or section heading.
pub fn card_heading(label: impl Into<SharedString>) -> impl IntoElement {
    crate::typography::card_heading(label.into())
}

/// Builds a `label: value` property row with a fixed `96px` muted label column.
#[must_use]
pub fn property_line(label: &'static str, value: impl IntoReactive<SharedString>) -> View {
    property_line_inner(label, value, false)
}

/// Builds a tabular-numeral `label: value` property row for UIDs, counts, and versions.
#[must_use]
pub fn property_line_tabular(label: &'static str, value: impl IntoReactive<SharedString>) -> View {
    property_line_inner(label, value, true)
}

fn property_line_inner(
    label: &'static str,
    value: impl IntoReactive<SharedString>,
    tabular: bool,
) -> View {
    let mut value = text(value)
        .flex_1()
        .min_w(px(0.0))
        .text_size(px(BODY))
        .text_color(INK);
    if tabular {
        value = value.tabular_nums();
    }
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
        .child(value)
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

/// Builds a compact pill badge from a semantic [`BadgeTone`].
#[must_use]
pub fn pill_badge(label: impl IntoReactive<SharedString>, tone: BadgeTone) -> View {
    build_pill_badge(None, label, tone)
}

/// Builds a compact pill badge whose inner label carries `text_test_id`.
#[must_use]
pub fn pill_badge_with_text_id(
    text_test_id: &str,
    label: impl IntoReactive<SharedString>,
    tone: BadgeTone,
) -> View {
    build_pill_badge(Some(text_test_id), label, tone)
}

fn build_pill_badge(
    text_test_id: Option<&str>,
    label: impl IntoReactive<SharedString>,
    tone: BadgeTone,
) -> View {
    let (background, ink) = tone.colors();
    let mut text_node = text(label)
        .text_size(px(META))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink)
        .tabular_nums();
    if let Some(id) = text_test_id {
        text_node = text_node.test_id(id);
    }
    view()
        .flex_shrink(0.0)
        .px(px(SPACE_2))
        .py(px(MICRO))
        .rounded_full()
        .bg(background)
        .child(text_node)
}

/// Builds a neutral lightweight pill badge that does not compete with primary buttons.
#[must_use]
pub fn quiet_badge(label: impl Into<SharedString>) -> View {
    pill_badge(label.into(), BadgeTone::Neutral)
}

/// Builds a compact semantic pill badge styled from [`Tone`].
#[must_use]
pub fn tone_badge(label: impl IntoReactive<SharedString>, tone: Tone) -> View {
    pill_badge(label, badge_tone(tone))
}

const fn badge_tone(tone: Tone) -> BadgeTone {
    match tone {
        Tone::Neutral => BadgeTone::Neutral,
        Tone::Accent => BadgeTone::Accent,
        Tone::Warning => BadgeTone::Warning,
        Tone::Danger => BadgeTone::Danger,
    }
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
        .text_color(move || tone().colors().2)
        .tabular_nums();
    if let Some(id) = text_test_id {
        text_node = text_node.test_id(id);
    }
    view()
        .flex_shrink(0.0)
        .px(px(SPACE_2))
        .py(px(MICRO))
        .rounded_full()
        .bg(move || tone().colors().0)
        .child(text_node)
}

/// Builds a circular semantic status indicator dot.
#[must_use]
pub fn status_dot(size: DotSize, tone: StatusTone) -> View {
    let size = size.points();
    view()
        .w(px(size))
        .h(px(size))
        .flex_shrink(0.0)
        .rounded_full()
        .bg(tone.color())
}

/// Builds a reactive circular semantic status indicator dot.
#[must_use]
pub fn reactive_status_dot(size: DotSize, tone: impl Fn() -> StatusTone + 'static) -> View {
    let size = size.points();
    view()
        .w(px(size))
        .h(px(size))
        .flex_shrink(0.0)
        .rounded_full()
        .bg(move || tone().color())
}

/// Builds a circular avatar container showing `src` when present or a neutral user icon.
#[must_use]
pub fn circular_avatar(
    size: f32,
    src: impl Fn() -> Option<ImageSrc> + 'static,
    fallback_label: &str,
) -> View {
    let icon_size = if size >= 48.0 {
        IconSize::Large
    } else {
        IconSize::Small
    };
    view()
        .w(px(size))
        .h(px(size))
        .flex_shrink(0.0)
        .rounded_full()
        .overflow_hidden()
        .bg(SURFACE)
        .border_1()
        .border_color(BORDER)
        .items_center()
        .justify_center()
        .label(fallback_label.to_owned())
        .child(dynamic(move || match src() {
            Some(image_src) => image(image_src)
                .w_full()
                .h_full()
                .object_fit(ResizeMode::Cover)
                .rounded_full()
                .into_element(),
            None => icon_svg(USER, icon_size)
                .text_color(MUTED_INK)
                .into_element(),
        }))
}

/// Builds a compact two-column stat row with an icon, muted label, and right-aligned value.
#[must_use]
pub fn profile_stat_row(
    icon: &'static str,
    label: &'static str,
    value: impl Fn() -> String + 'static,
    value_test_id: &'static str,
) -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .py_1()
        .child(
            view()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap_2()
                .child(icon_svg(icon, IconSize::Small).text_color(MUTED_INK))
                .child(muted_text(label)),
        )
        .child(
            control_text(move || SharedString::from(value()))
                .tabular_nums()
                .text_color(INK)
                .test_id(value_test_id),
        )
}

/// Selects the semantic ink color for a metric snapshot delta label.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MetricDeltaTone {
    /// Positive delta relative to the previous snapshot.
    Positive,
    /// Negative delta relative to the previous snapshot.
    Negative,
    /// Neutral baseline, zero delta, or missing comparison.
    #[default]
    Neutral,
}

impl MetricDeltaTone {
    const fn color(self) -> AdaptiveColor {
        match self {
            Self::Positive => POSITIVE_BADGE_INK,
            Self::Negative => DANGER_INK,
            Self::Neutral => MUTED_INK,
        }
    }
}

fn metric_card_surface(
    title: &'static str,
    value: impl Fn() -> String + 'static,
    value_test_id: &'static str,
    delta: impl Fn() -> (String, MetricDeltaTone) + 'static,
    delta_test_id: &'static str,
    interactive: bool,
) -> View {
    let delta = Rc::new(delta);
    let delta_for_label = Rc::clone(&delta);
    let delta_for_color = delta;

    let mut header = view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .child(meta_text(title));
    if interactive {
        header = header.child(icon_svg(CHEVRON_RIGHT, IconSize::Small).text_color(MUTED_INK));
    }

    card_surface()
        .flex_1()
        .min_w(px(152.0))
        .p_3()
        .gap_1()
        .child(header)
        .child(
            detail_title(move || SharedString::from(value()))
                .tabular_nums()
                .text_color(INK)
                .test_id(value_test_id),
        )
        .child(
            meta_text(move || SharedString::from(delta_for_label().0))
                .tabular_nums()
                .text_color(move || delta_for_color().1.color())
                .test_id(delta_test_id),
        )
}

/// Builds a non-interactive overview metric card.
#[must_use]
pub fn metric_card(
    title: &'static str,
    value: impl Fn() -> String + 'static,
    value_test_id: &'static str,
    delta: impl Fn() -> (String, MetricDeltaTone) + 'static,
    delta_test_id: &'static str,
    card_test_id: &'static str,
) -> View {
    metric_card_surface(title, value, value_test_id, delta, delta_test_id, false)
        .test_id(card_test_id)
}

/// Builds an interactive overview metric card that navigates or triggers `action`.
#[must_use]
pub fn metric_card_button(
    title: &'static str,
    value: impl Fn() -> String + 'static,
    value_test_id: &'static str,
    delta: impl Fn() -> (String, MetricDeltaTone) + 'static,
    delta_test_id: &'static str,
    card_test_id: &'static str,
    action: impl Fn() + 'static,
) -> View {
    let scale = motion::press_scale();
    let card = metric_card_surface(title, value, value_test_id, delta, delta_test_id, true)
        .cursor_pointer()
        .role(AccessibilityRole::Button)
        .label(title.to_owned())
        .test_id(card_test_id)
        .transition()
        .duration(motion::duration(motion::PRESS_MS))
        .ease_out()
        .hover(|style| style.bg(CARD_HOVER_BG))
        .active(move |style| {
            style
                .bg(BUTTON_PRESS_BG)
                .scale(scale)
                .duration(motion::duration(motion::PRESS_MS))
        });
    register_button(card, Rc::new(action), None).0
}

/// Builds a rounded linear progress bar clamped cleanly to `[0.0, 1.0]` with a `Progressbar` role.
pub fn progress_bar(
    fraction: impl Fn() -> f32 + 'static,
    tone: ProgressTone,
    size: ProgressSize,
) -> View {
    let value: Rc<dyn Fn() -> f32> = Rc::new(move || fraction().clamp(0.0, 1.0));
    let value_accessibility = value.clone();
    view()
        .w_full()
        .min_w(px(0.0))
        .h(px(size.points()))
        .rounded_full()
        .overflow_hidden()
        .role(AccessibilityRole::Progressbar)
        .accessibility_value(move || {
            Some(AccessibilityValue {
                min: Some(0.0),
                max: Some(1.0),
                now: Some(value_accessibility()),
                text: None,
                ..Default::default()
            })
        })
        .bg(PROGRESS_TRACK)
        .child(
            view()
                .h_full()
                .rounded_full()
                .bg(tone.color())
                .w(move || relative(value())),
        )
}

/// Builds a `1px` full-width hairline horizontal divider.
#[must_use]
pub fn hairline() -> View {
    view().w_full().h(px(1.0)).bg(BORDER)
}

/// Builds a `1px` full-height hairline vertical divider.
#[must_use]
pub fn vertical_hairline() -> View {
    view().h_full().w(px(1.0)).bg(BORDER)
}

/// Builds an accessible `48×24` toggle switch registered in keyboard navigation.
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
        SwitchSize::Regular,
        None,
    )
}

/// Builds an accessible toggle switch that is disabled while `enabled` returns false.
pub fn toggle_switch_with(
    test_id: &str,
    accessibility_label: impl Into<String>,
    checked: impl Fn() -> bool + 'static,
    on_toggle: impl Fn() + 'static,
    enabled: impl Fn() -> bool + 'static,
) -> (View, Option<FocusHandle>) {
    toggle_switch_sized(
        test_id,
        accessibility_label,
        checked,
        on_toggle,
        SwitchSize::Regular,
        Some(Rc::new(enabled)),
    )
}

/// Builds an accessible toggle switch with a [`SwitchSize`] tier and optional `enabled` guard.
pub fn toggle_switch_sized(
    test_id: &str,
    accessibility_label: impl Into<String>,
    checked: impl Fn() -> bool + 'static,
    on_toggle: impl Fn() + 'static,
    size: SwitchSize,
    enabled: Option<Rc<dyn Fn() -> bool>>,
) -> (View, Option<FocusHandle>) {
    let (width, height, padding, thumb) = size.dimensions();
    let checked: Rc<dyn Fn() -> bool> = Rc::new(checked);
    let checked_state = checked.clone();
    let checked_bg = checked.clone();
    let checked_end = checked.clone();
    let checked_start = checked.clone();
    let checked_thumb = checked;
    let enabled_state = enabled.clone();
    let enabled_style = enabled.clone();
    let track = view()
        .test_id(test_id)
        .w(px(width))
        .h(px(height))
        .p(px(padding))
        .rounded_full()
        .flex_shrink(0.0)
        .flex_row()
        .items_center()
        .cursor_pointer()
        .role(AccessibilityRole::Switch)
        .label(accessibility_label.into())
        .accessibility_state(move || AccessibilityState {
            checked: Some(if checked_state() {
                Checked::True
            } else {
                Checked::False
            }),
            disabled: enabled_state.as_ref().is_some_and(|enabled| !enabled()),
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
        .disabled_style(move |style| {
            let ink = if enabled_style.as_ref().is_some_and(|enabled| enabled()) {
                INK
            } else {
                DISABLED_INK
            };
            style.opacity(0.55).text_color(ink)
        })
        .child(view().w(px(thumb)).h(px(thumb)).rounded_full().bg(move || {
            if checked_thumb() {
                SWITCH_ON_THUMB
            } else {
                SWITCH_OFF_THUMB
            }
        }));
    register_button_with_handle(track, move |_| on_toggle(), enabled)
}

/// Builds an accessible toggle switch of a [`SwitchSize`] tier, disabled while `enabled` returns false.
pub fn toggle_switch_sized_with(
    test_id: &str,
    accessibility_label: impl Into<String>,
    checked: impl Fn() -> bool + 'static,
    on_toggle: impl Fn() + 'static,
    size: SwitchSize,
    enabled: impl Fn() -> bool + 'static,
) -> (View, Option<FocusHandle>) {
    toggle_switch_sized(
        test_id,
        accessibility_label,
        checked,
        on_toggle,
        size,
        Some(Rc::new(enabled)),
    )
}

/// Builds a selectable chip or filter button reflecting `selected`.
pub fn selectable_button(
    test_id: &'static str,
    label: impl Into<String>,
    selected: impl Fn() -> bool + Copy + 'static,
    action: impl Fn() + 'static,
) -> View {
    let scale = motion::press_scale();
    let base = secondary_button_style(button_frame(label))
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
        .transition()
        .duration(motion::duration(motion::MICRO_MS))
        .hover(|style| style.bg(CONTROL_HOVER_BG))
        .active(move |style| {
            style
                .bg(BUTTON_PRESS_BG)
                .scale(scale)
                .duration(motion::duration(motion::PRESS_MS))
        })
        .selected(|style| style.bg(NAV_ACTIVE_BG).text_color(NAV_ACTIVE_INK))
        .style_when(selected, |style| style.font_weight(FontWeight::SEMIBOLD));
    register_button(base, Rc::new(action), None).0
}

/// One option of a [`segmented_control`].
pub struct SegmentButton {
    test_id: &'static str,
    label: SharedString,
    selected: Rc<dyn Fn() -> bool>,
    action: Rc<dyn Fn()>,
    handle: Rc<std::cell::Cell<Option<FocusHandle>>>,
}

impl SegmentButton {
    /// Builds one segment with a persistent test identifier and label.
    #[must_use]
    pub fn new(
        test_id: &'static str,
        label: impl Into<SharedString>,
        selected: impl Fn() -> bool + 'static,
        action: impl Fn() + 'static,
    ) -> Self {
        Self {
            test_id,
            label: label.into(),
            selected: Rc::new(selected),
            action: Rc::new(action),
            handle: Rc::new(std::cell::Cell::new(None)),
        }
    }

    /// Shares the focus handle used to return focus from a channel dialog.
    #[must_use]
    pub fn with_handle_cell(mut self, handle: Rc<std::cell::Cell<Option<FocusHandle>>>) -> Self {
        self.handle = handle;
        self
    }

    /// Shares the focus handle registered for this segment (a dialog can
    /// return focus to the segment that opened it).
    #[must_use]
    pub fn handle_cell(&self) -> Rc<std::cell::Cell<Option<FocusHandle>>> {
        self.handle.clone()
    }

    fn build(self, group: Option<FocusGroup>) -> View {
        let selected_state = self.selected.clone();
        let selected_bg = self.selected.clone();
        let selected_border = self.selected.clone();
        let selected_ink = self.selected.clone();
        let selected_weight = self.selected.clone();
        let base = view()
            .test_id(self.test_id)
            .px(px(SPACE_3))
            .py(px(SPACE_1))
            .rounded(px(RADIUS_INNER))
            .flex_shrink(0.0)
            .cursor_pointer()
            .role(AccessibilityRole::Tab)
            .accessibility_state(move || AccessibilityState {
                selected: selected_state(),
                ..Default::default()
            })
            .bg(move || {
                if selected_bg() {
                    CARD
                } else {
                    AdaptiveColor::TRANSPARENT
                }
            })
            .border_1()
            .border_color(move || {
                if selected_border() {
                    BORDER
                } else {
                    AdaptiveColor::TRANSPARENT
                }
            })
            .text_color(move || if selected_ink() { INK } else { MUTED_INK })
            .transition_none()
            .hover(|style| style.bg(CONTROL_HOVER_BG))
            .selected(|style| style.bg(CARD).border_color(BORDER))
            .style_when(
                move || selected_weight(),
                |style| style.font_weight(FontWeight::SEMIBOLD),
            )
            .child(
                text(self.label)
                    .text_size(px(BODY))
                    .tabular_nums()
                    .min_w(px(0.0)),
            );
        let (view, handle) = register_button_in_group(base, self.action, None, group);
        self.handle.set(handle);
        view
    }
}

/// Builds a single option button inside a [`segmented_control`].
#[must_use]
pub fn segment_button(
    test_id: &'static str,
    label: impl Into<SharedString>,
    selected: impl Fn() -> bool + 'static,
    action: impl Fn() + 'static,
) -> SegmentButton {
    SegmentButton::new(test_id, label, selected, action)
}

/// Builds a segmented control track containing mutually exclusive [`segment_button`] options.
pub fn segmented_control(segments: impl IntoIterator<Item = SegmentButton>) -> View {
    let group = create_focus_group();
    let buttons = segments
        .into_iter()
        .map(|segment| segment.build(group))
        .collect::<Vec<_>>();
    view()
        .role(AccessibilityRole::Tablist)
        .self_start()
        .flex_row()
        .flex_wrap()
        .items_center()
        .p(px(MICRO))
        .gap(px(MICRO))
        .rounded(px(RADIUS_CONTROL))
        .bg(CONTROL)
        .border_1()
        .border_color(BORDER)
        .children(buttons)
}

/// Builds a non-blocking status, warning, or error banner styled from [`Tone`].
#[must_use]
pub fn alert_banner(tone: Tone, message: impl IntoReactive<SharedString>) -> View {
    alert_banner_inner(None, tone, message)
}

/// Builds an [`alert_banner`] carrying an explicit test identifier.
#[must_use]
pub fn alert_banner_with_id(
    test_id: &'static str,
    tone: Tone,
    message: impl IntoReactive<SharedString>,
) -> View {
    alert_banner_inner(Some(test_id), tone, message)
}

fn alert_banner_inner(
    test_id: Option<&'static str>,
    tone: Tone,
    message: impl IntoReactive<SharedString>,
) -> View {
    let (bg, border, ink) = tone.banner_colors();
    let (role, icon) = match tone {
        Tone::Neutral => (AccessibilityRole::None, INFO),
        Tone::Accent => (AccessibilityRole::None, CHECK_CIRCLE),
        Tone::Warning => (AccessibilityRole::Alert, ALERT_TRIANGLE),
        Tone::Danger => (AccessibilityRole::Alert, ALERT_CIRCLE),
    };
    let mut banner = view()
        .w_full()
        .min_w(px(0.0))
        .p(px(SPACE_3))
        .rounded(px(RADIUS_CONTROL))
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex_row()
        .items_start()
        .gap(px(SPACE_2))
        .role(role);
    if let Some(test_id) = test_id {
        banner = banner.test_id(test_id);
    }
    banner
        .child(
            icon_svg(icon, IconSize::Small)
                .flex_shrink_0()
                .text_color(ink),
        )
        .child(
            text(message)
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(BODY))
                .text_color(ink),
        )
}

/// Options for [`disclosure_section`] and [`disclosure_section_with`].
#[derive(Clone)]
pub struct DisclosureProps {
    /// Test identifier attached to the toggle trigger button.
    pub toggle_test_id: &'static str,
    /// Test identifier attached to the expanded content container.
    pub content_test_id: &'static str,
    /// Section heading shown on the trigger bar.
    pub title: SharedString,
    /// Optional concise summary shown beside the title.
    pub summary: Option<SharedString>,
    /// Whether the section starts expanded.
    pub default_open: bool,
}

/// Builds a progressive-disclosure section backed by `nsh_base::collapsible`.
pub fn disclosure_section<E: IntoElement + 'static>(
    props: DisclosureProps,
    content: impl Fn() -> E + 'static,
) -> View {
    let open = signal(props.default_open);
    disclosure_section_with(props, open, content)
}

/// Builds a progressive-disclosure section controlled by an external `open` signal.
pub fn disclosure_section_with<E: IntoElement + 'static>(
    props: DisclosureProps,
    open: Signal<bool>,
    content: impl Fn() -> E + 'static,
) -> View {
    let DisclosureProps {
        toggle_test_id,
        content_test_id,
        title,
        summary,
        ..
    } = props;
    let trigger_title = title.clone();
    let trigger = view()
        .test_id(toggle_test_id)
        .w_full()
        .min_w(px(0.0))
        .px(px(SPACE_3))
        .py(px(SPACE_2))
        .rounded(px(RADIUS_CONTROL))
        .bg(SURFACE)
        .border_1()
        .border_color(BORDER)
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_2))
        .cursor_pointer()
        .role(AccessibilityRole::Button)
        .label(move || {
            if open.get() {
                format!("{trigger_title}（点击收起）")
            } else {
                format!("{trigger_title}（点击展开）")
            }
        })
        .accessibility_state(move || AccessibilityState {
            expanded: Some(open.get()),
            ..Default::default()
        })
        .hover(|style| style.bg(BUTTON_HOVER_BG))
        .active(|style| style.bg(BUTTON_PRESS_BG))
        .child(
            text(title)
                .text_size(px(CONTROL_TEXT))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(INK)
                .min_w(px(0.0)),
        )
        .child(summary.map(|summary| {
            text(summary)
                .text_size(px(META))
                .text_color(MUTED_INK)
                .tabular_nums()
                .min_w(px(0.0))
        }))
        .child(view().flex_1().min_w(px(0.0)))
        .child(
            text(move || if open.get() { "收起" } else { "展开" })
                .text_size(px(META))
                .text_color(MUTED_INK),
        )
        .child(
            svg(move || ImageSrc::svg_markup(if open.get() { CHEVRON_UP } else { CHEVRON_DOWN }))
                .w(px(IconSize::Small.points()))
                .h(px(IconSize::Small.points()))
                .flex_shrink_0()
                .text_color(MUTED_INK),
        );
    let toggle = register_button(trigger, Rc::new(move || open.update(|v| *v = !*v)), None).0;
    let body = collapsible()
        .open(move || open.get())
        .content(when(
            move || open.get(),
            move || {
                view()
                    .test_id(content_test_id)
                    .w_full()
                    .min_w(px(0.0))
                    .pt(px(SPACE_2))
                    .child(content())
            },
        ))
        .w_full()
        .min_w(px(0.0));
    view().w_full().min_w(px(0.0)).child(toggle).child(body)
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

/// Builds a standard text input (`360px` max width) registered with keyboard focus.
#[must_use]
pub fn styled_input() -> Input {
    styled_input_with(StyledInputProps::default())
}

/// Builds a bounded text input using an explicit [`InputWidth`] preset.
#[must_use]
pub fn styled_input_width(width: InputWidth) -> Input {
    styled_input_with(StyledInputProps {
        width,
        ..Default::default()
    })
}

/// Builds a `320px` max-width search input registered with keyboard focus.
#[must_use]
pub fn search_input() -> Input {
    styled_input_width(InputWidth::Search)
}

/// Builds a `220px` max-width UID input registered with keyboard focus.
#[must_use]
pub fn uid_input() -> Input {
    styled_input_width(InputWidth::Uid)
}

/// Builds a `520px` max-width file or folder path input registered with keyboard focus.
#[must_use]
pub fn path_input() -> Input {
    styled_input_width(InputWidth::Path)
}

/// Builds a `120px` max-width compact numeric input registered with keyboard focus.
#[must_use]
pub fn compact_input() -> Input {
    styled_input_width(InputWidth::Compact)
}

/// Builds a text input of the given [`InputSize`] with default validity and enabled state.
#[must_use]
pub fn styled_input_sized(size: InputSize) -> Input {
    styled_input_sized_with(StyledInputProps::default(), size)
}

/// Builds a standard text input with explicit invalid, disabled, and width options.
#[must_use]
pub fn styled_input_with(props: StyledInputProps) -> Input {
    styled_input_sized_with(props, InputSize::Regular)
}

/// Builds a text input of the given [`InputSize`] with explicit invalid, disabled, and width options.
#[must_use]
pub fn styled_input_sized_with(props: StyledInputProps, size: InputSize) -> Input {
    let (height, padding) = size.metrics();
    let (surface, border) = size.surface();
    let mut field = input()
        .w_full()
        .h(px(height))
        .min_w(px(0.0))
        .px(px(padding))
        .rounded(px(RADIUS_CONTROL))
        .bg(surface)
        .border_1()
        .border_color(if props.invalid {
            crate::tokens::DANGER_BORDER
        } else {
            border
        })
        .placeholder_color(adaptive_hsla(MUTED_INK))
        .caret_color(adaptive_hsla(INK))
        .text_size(px(CONTROL_TEXT))
        .text_color(INK)
        .disabled(props.disabled)
        .accessibility_state(move || AccessibilityState {
            invalid: props.invalid,
            disabled: props.disabled,
            ..Default::default()
        })
        .focus_visible(|style| {
            style
                .ring(px(2.0))
                .ring_color(crate::tokens::FOCUS_RING)
                .ring_offset(px(1.0))
        })
        .disabled_style(|style| style.opacity(0.5));
    if let Some(max_width) = props.width.max_points() {
        field = field.max_w(px(max_width));
    }
    register_input(field)
}

/// Returns a reactive single-theme text color for host controls that take `Hsla`.
fn adaptive_hsla(color: AdaptiveColor) -> impl Fn() -> Hsla + Copy + 'static {
    move || if dark() { color.dark } else { color.light }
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
        .cursor_pointer()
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
        let (cancel_btn, cancel_handle) =
            dialog_button(cancel_test_id, cancel_label, false, false, cancel.clone());
        restore_focus(cancel_handle);

        let (accept_btn, _) =
            dialog_button(accept_test_id, accept_label, true, destructive, confirm);

        // One entrance stage signal: the card and scrim animate from the
        // reduced-motion-safe first frame to the settled one.
        let entered = signal(motion::reduced());
        if !motion::reduced() {
            request_animation_frame(move |_| entered.set(true));
        }
        let enter_ms = motion::duration(motion::DIALOG_ENTER_MS);
        let card_scale = motion::dialog_enter_scale();
        let modal_cancel = cancel;
        nsh_base::dialog()
            .test_id(dialog_test_id)
            .role(AccessibilityRole::AlertDialog)
            .label(title.clone())
            .animation(motion::dialog_animation())
            .close_on_escape(true)
            .close_on_backdrop_press(false)
            .on_cancel(move || modal_cancel())
            .flex_1()
            .w_full()
            .h_full()
            .bg(move || {
                let alpha = if entered.get() { 0.45 } else { 0.0 };
                DIALOG_BACKDROP.opacity(alpha)
            })
            .transition_colors()
            .duration(enter_ms)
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
                    .bg(DIALOG_SURFACE)
                    .border_1()
                    .border_color(BORDER)
                    .opacity(move || if entered.get() { 1.0_f32 } else { 0.0 })
                    .scale(move || if entered.get() { 1.0 } else { card_scale })
                    .transition()
                    .duration(enter_ms)
                    .ease_out()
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
