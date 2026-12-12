//! Standard desktop motion tokens and `reduce_motion()` guards.
//!
//! Every duration here follows `DESIGN.md` §07 and
//! `motion-gate.md`: keyboard and high-frequency paths stay at `0ms`, pointer
//! feedback stays short, and every helper degrades to an instant swap when the
//! platform asks for less motion.

use nsh_core::{
    LayoutAnimation, LayoutCurve, LayoutTransition, ModalAnimation,
    prelude::{animate_layout, reduce_motion},
};

/// Micro hover wash duration in milliseconds (`120ms`).
pub const MICRO_MS: f32 = 120.0;
/// Pressed feedback duration in milliseconds (`150ms`).
pub const PRESS_MS: f32 = 150.0;
/// Button pressed scale (`0.97`).
pub const PRESS_SCALE: f32 = 0.97;
/// Icon button pressed scale (`0.95`).
pub const ICON_PRESS_SCALE: f32 = 0.95;
/// Dialog entrance duration in milliseconds (`200ms`).
pub const DIALOG_ENTER_MS: f32 = 200.0;
/// Dialog exit duration in milliseconds (`150ms`).
pub const DIALOG_EXIT_MS: f32 = 150.0;
/// Dialog entrance scale (`0.95`, never `0`).
pub const DIALOG_ENTER_SCALE: f32 = 0.95;
/// Single user-triggered layout change duration in milliseconds (`200ms`).
pub const LAYOUT_MS: f32 = 200.0;
/// First tooltip delay in milliseconds (`150ms`); later tooltips of one group
/// open at once through the platform's grace period.
pub const TOOLTIP_FIRST_DELAY_MS: f64 = 150.0;
/// Tooltip and compact popover exit duration in milliseconds (`120ms`).
pub const TOOLTIP_EXIT_MS: f32 = 120.0;

/// Whether the platform asks for less motion.
#[must_use]
pub fn reduced() -> bool {
    reduce_motion()
}

/// Returns `ms`, or `0ms` when less motion is asked for.
#[must_use]
pub fn duration(ms: f32) -> f32 {
    if reduced() { 0.0 } else { ms }
}

/// Returns the standard pressed scale, or `1.0` when less motion is asked for.
#[must_use]
pub fn press_scale() -> f32 {
    if reduced() { 1.0 } else { PRESS_SCALE }
}

/// Returns the icon button pressed scale, or `1.0` when less motion is asked for.
#[must_use]
pub fn icon_press_scale() -> f32 {
    if reduced() { 1.0 } else { ICON_PRESS_SCALE }
}

/// Returns the dialog entrance scale, or `1.0` when less motion is asked for.
#[must_use]
pub fn dialog_enter_scale() -> f32 {
    if reduced() { 1.0 } else { DIALOG_ENTER_SCALE }
}

/// The native modal animation that pairs with the card entrance: a fade, or
/// no animation when less motion is asked for.
#[must_use]
pub fn dialog_animation() -> ModalAnimation {
    if reduced() {
        ModalAnimation::None
    } else {
        ModalAnimation::Fade
    }
}

/// Animates the next commit's layout changes once (a user-triggered sidebar
/// collapse), with no interpolation when less motion is asked for.
pub fn animate_layout_once() {
    if reduced() {
        return;
    }
    animate_layout(LayoutAnimation::all(LayoutTransition::new(
        LayoutCurve::EaseInEaseOut,
        LAYOUT_MS,
    )));
}
