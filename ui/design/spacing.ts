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

export function isSpacingStep(value: number): boolean {
  return value === 0 || value === HAIRLINE || value === MICRO || value % SPACE_1 === 0;
}
