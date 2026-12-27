//! Single source of truth for Genshin-Go motion tokens (issue 309).
//!
//! Every duration, easing curve and spring lives here; shared primitives and
//! page-level motion import these values and guard every animated channel with
//! `reduceMotion()`. Hard red lines: never `ease-in`, never `scale(0)` (minimum
//! 0.96/0.95), never `box-shadow` / `drop-shadow`, never `transition: all`.

/** Instant / keyboard / 100+/day high-frequency paths. */
export const MOTION_NONE_MS = 0;

/** Color, opacity and border hover washes. */
export const MOTION_HOVER_MS = 120;
/** Press feedback (`scale(0.97 / 0.95)`). */
export const MOTION_PRESS_MS = 120;

/** Toggle switch thumb (pointer only; keyboard is instant). */
export const MOTION_TOGGLE_MS = 150;
/** Segmented control thumb (pointer only; arrow keys are instant). */
export const MOTION_SEGMENT_MS = 160;

/** Trigger-anchored popovers and select menus. */
export const MOTION_POPOVER_ENTER_MS = 160;
export const MOTION_POPOVER_EXIT_MS = 120;

/** Centered dialogs (ConfirmDialog / ContentDialog / ModalDialog). */
export const MOTION_DIALOG_ENTER_MS = 200;
export const MOTION_DIALOG_EXIT_MS = 150;

/** Right-hand achievement detail drawer. */
export const MOTION_DRAWER_ENTER_MS = 220;
export const MOTION_DRAWER_EXIT_MS = 150;

/** Toasts: asymmetric, exit faster than enter. */
export const MOTION_TOAST_ENTER_MS = 180;
export const MOTION_TOAST_EXIT_MS = 140;

/** User-initiated sidebar collapse/expand only. */
export const MOTION_LAYOUT_MS = 200;

/** Tooltip first-show delay; NSH `Tooltip` natively grants 300ms sibling grace. */
export const MOTION_TOOLTIP_DELAY_MS = 150;
export const MOTION_TOOLTIP_GRACE_MS = 300;

/** Shared geometric offsets for anchored overlays. */
export const MOTION_POPOVER_OFFSET = 6;
export const MOTION_SCALE_FROM = 0.96;
export const MOTION_TOOLTIP_SLIDE = 4;
export const MOTION_DRAWER_TRAVEL = 28;

/** Easing tuples for `createMotion` keyframes and `AnimatedValue` timings. */
export const EASE_OUT_STRONG: [number, number, number, number] = [0.23, 1, 0.32, 1];
export const EASE_OUT_SOFT: [number, number, number, number] = [0.22, 1, 0.36, 1];
export const EASE_IN_OUT: [number, number, number, number] = [0.77, 0, 0.175, 1];

function cubicBezier(curve: readonly [number, number, number, number]): `cubic-bezier(${string})` {
  return `cubic-bezier(${curve.join(", ")})` as `cubic-bezier(${string})`;
}

/** CSS `transitionTimingFunction` strings derived from the easing tuples. */
export const EASE_OUT_STRONG_CSS = cubicBezier(EASE_OUT_STRONG);
export const EASE_OUT_SOFT_CSS = cubicBezier(EASE_OUT_SOFT);
export const EASE_IN_OUT_CSS = cubicBezier(EASE_IN_OUT);

/** Critically damped spring (ζ≈1.0) for disclosure / inline reveal and sibling yield. */
export const SPRING_DISCLOSURE = { stiffness: 420, damping: 41, mass: 1 };
/** Slightly underdamped spring (ζ≈0.92) that carries drag release velocity. */
export const SPRING_DRAG_SETTLE = { stiffness: 360, damping: 35, mass: 1 };
