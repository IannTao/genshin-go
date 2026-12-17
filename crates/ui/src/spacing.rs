//! `4px` spacing grid, corner radius limits, and desktop responsive breakpoints.

/// Hairline `1px` border and divider thickness.
pub const HAIRLINE: f32 = 1.0;
/// Micro `2px` spacing or inset padding.
pub const MICRO: f32 = 2.0;
/// Base `4px` grid unit.
pub const SPACE_1: f32 = 4.0;
/// `8px` spacing unit.
pub const SPACE_2: f32 = 8.0;
/// `12px` spacing unit.
pub const SPACE_3: f32 = 12.0;
/// `16px` standard card padding and section spacing unit.
pub const SPACE_4: f32 = 16.0;
/// `20px` spacing unit.
pub const SPACE_5: f32 = 20.0;
/// `24px` modal card padding unit.
pub const SPACE_6: f32 = 24.0;
/// `28px` wide viewport page padding unit.
pub const SPACE_7: f32 = 28.0;

/// Corner radius for slim active indicators (`2px`).
pub const RADIUS_INDICATOR: f32 = 2.0;
/// Standard corner radius for cards, buttons, inputs, and modals (`6px` maximum).
pub const RADIUS_CONTROL: f32 = 6.0;
/// Concentric inner corner radius for a child inset by [`MICRO`] inside a [`RADIUS_CONTROL`] track (`4px`).
pub const RADIUS_INNER: f32 = 4.0;

/// Expanded sidebar width (`212px`).
pub const SIDEBAR_EXPANDED_WIDTH: f32 = 212.0;
/// Icon-only collapsed sidebar width (`72px`).
pub const SIDEBAR_COLLAPSED_WIDTH: f32 = 72.0;
/// Content width threshold below which compact narrow-window layout applies (`560px`).
pub const NARROW_CONTENT_WIDTH: f32 = 560.0;
/// Content width threshold below which overview grids collapse to one column (`480px`).
pub const OVERVIEW_ONE_COLUMN_WIDTH: f32 = 480.0;
/// Content width threshold below which overview grids use two columns instead of four (`960px`).
pub const OVERVIEW_TWO_COLUMN_WIDTH: f32 = 960.0;
/// Extreme tight content width threshold (`280px`).
pub const TIGHT_CONTENT_WIDTH: f32 = 280.0;
/// Centered max width for narrow form/settings pages (`880px`).
pub const CONTENT_NARROW_MAX_WIDTH: f32 = 880.0;
/// Centered max width for standard workbench pages (`1120px`).
pub const CONTENT_MAX_WIDTH: f32 = 1120.0;
/// Centered max width for dense data/catalog pages (`1280px`).
pub const CONTENT_WIDE_MAX_WIDTH: f32 = 1280.0;
/// Maximum height for the home launcher hero banner (`320px`).
pub const HERO_MAX_HEIGHT: f32 = 320.0;
