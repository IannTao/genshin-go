//! The 4px spacing grid, <= 6px radius caps and responsive breakpoints from DESIGN.md.

export const HAIRLINE = 1;
export const MICRO = 2;
export const SPACE_1 = 4;
export const SPACE_2 = 8;
export const SPACE_3 = 12;
export const SPACE_4 = 16;
export const SPACE_5 = 20;
export const SPACE_6 = 24;
export const SPACE_7 = 28;

export const RADIUS_INDICATOR = 2;
export const RADIUS_INNER = 4;
export const RADIUS_CONTROL = 6;
export const RADIUS_CAPSULE = 999;

export const SIDEBAR_EXPANDED_WIDTH = 212;
export const SIDEBAR_COLLAPSED_WIDTH = 72;
export const TOPBAR_HEIGHT = 48;

export const CONTENT_NARROW_MAX_WIDTH = 1120;
export const CONTENT_MAX_WIDTH = 1440;
export const CONTENT_WIDE_MAX_WIDTH = 1600;
export const HERO_MAX_HEIGHT = 320;
export const NARROW_CONTENT_WIDTH = 560;
export const OVERVIEW_ONE_COLUMN_WIDTH = 480;
export const OVERVIEW_TWO_COLUMN_WIDTH = 960;
export const OVERVIEW_SIX_COLUMN_WIDTH = 1280;
export const TIGHT_CONTENT_WIDTH = 280;

export const CONTROL_HEIGHT = 36;
export const NAV_ITEM_HEIGHT = 40;
export const LABEL_SPINE = 96;

// Measured filter-toolbar primitives from the high-fidelity design contracts
// (`toolbar-card`, `filter-bar`, `.chip`, `.gg-pill-btn`, `.gg-btn.is-sm`,
// `.compact-field` inline). They stay named here so the 4px grid lint does not
// treat the design-mandated 5/6/10/13/14 measurements as ad-hoc literals.
export const TOOLBAR_CARD_PADDING_Y = 10;
export const TOOLBAR_CARD_PADDING_X = 14;
export const TOOLBAR_CARD_GAP = 10;
export const FILTER_BAR_PADDING_Y = 10;
export const FILTER_BAR_PADDING_X = 12;
export const FILTER_BAR_GAP = 8;
export const TOOLBAR_GROUP_GAP = 8;
export const INLINE_FIELD_GAP = 6;
export const CHIP_HEIGHT = 28;
export const CHIP_PADDING_X = 10;
export const CHIP_GAP = 5;
export const CHIP_ICON_SIZE = 14;
export const TOOLBAR_PILL_HEIGHT = 28;
export const TOOLBAR_PILL_PADDING_X = 10;
export const TOOLBAR_PILL_GAP = 4;
export const WISHES_TOOLBAR_GAP = 10;
export const WISHES_TOOLBAR_SEPARATOR_HEIGHT = 18;
export const WISHES_SEARCH_WIDTH = 248;
export const TOOLBAR_CONTROL_HEIGHT = 32;
export const TOOLBAR_CONTROL_PADDING_X = 10;
export const TOOLBAR_SEARCH_WIDTH = 210;
export const FILTER_BAR_SEARCH_WIDTH_220 = 220;
export const INVENTORY_SNAPSHOT_SELECT_WIDTH = 268;
export const TOOLBAR_VERSION_WIDTH = 128;
export const TOOLBAR_SORT_WIDTH = 148;
// Profile `.gg-toolbar` widths measured from the owned-character design.
export const PROFILE_ROSTER_SEARCH_MIN_WIDTH = 260;
export const PROFILE_ROSTER_SEARCH_MAX_WIDTH = 520;
export const PROFILE_ROSTER_WEAPON_WIDTH = 132;
export const PROFILE_PLANNER_SCENARIO_WIDTH = 200;
export const PROFILE_PLANNER_EQUIPMENT_WIDTH = 220;
export const PROFILE_PLANNER_ALLOCATION_WIDTH = 180;
export const PROFILE_PLANNER_OBJECTIVE_WIDTH = 180;
export const PROFILE_RESOURCE_TARGET_WIDTH = 220;
export const BUTTON_XS_HEIGHT = 28;
export const BUTTON_XS_PADDING_X = 10;
export const BUTTON_SM_HEIGHT = 28;
export const BUTTON_SM_PADDING_X = 10;

export function isSpacingStep(value: number): boolean {
  return value === 0 || value === HAIRLINE || value === MICRO || value % SPACE_1 === 0;
}
