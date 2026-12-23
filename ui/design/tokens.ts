//! The one dual-theme semantic palette for the TSX shell and shared design system.
//!
//! Values mirror `DESIGN.md` §02 and `crates/ui/src/tokens.rs` exactly. Other
//! TSX modules must read colors from `palette()` here instead of writing raw
//! hex values or rgb()/hsl() expressions.
import { colorScheme } from "nsh";

export interface Palette {
  paper: string;
  surface: string;
  card: string;
  dialogSurface: string;
  control: string;
  tableHeader: string;
  navHoverBg: string;
  border: string;
  dialogBackdrop: string;
  ink: string;
  bodyInk: string;
  mutedInk: string;
  disabledInk: string;
  tooltipBg: string;
  tooltipInk: string;
  primaryBg: string;
  primaryInk: string;
  accent: string;
  navActiveBg: string;
  navActiveInk: string;
  dangerBg: string;
  dangerBorder: string;
  dangerInk: string;
  dangerSolidBg: string;
  dangerSolidInk: string;
  warningBg: string;
  warningBorder: string;
  warningBadgeBg: string;
  warningBadgeInk: string;
  warningInk: string;
  buttonHoverBg: string;
  buttonPressBg: string;
  primaryHoverBg: string;
  primaryPressBg: string;
  dangerHoverBg: string;
  dangerPressBg: string;
  controlHoverBg: string;
  cardHoverBg: string;
  switchOffTrack: string;
  switchOnTrack: string;
  switchOffThumb: string;
  switchOnThumb: string;
  progressTrack: string;
  subtleBadgeBg: string;
  subtleCellBg: string;
  subtleCellBorder: string;
  solidBadgeInk: string;
  positiveBadgeBg: string;
  positiveBadgeInk: string;
  negativeBadgeBg: string;
  negativeBadgeInk: string;
  infoBadgeBg: string;
  infoBorder: string;
  infoBadgeInk: string;
  highlightBadgeBg: string;
  highlightBadgeInk: string;
  rarityFiveBg: string;
  rarityFiveInk: string;
  rarityFourBg: string;
  rarityFourInk: string;
  rarityThreeInk: string;
  rarityOtherBg: string;
  rarityOtherInk: string;
  meterGoodFill: string;
  meterMidFill: string;
  meterHighFill: string;
  focusRing: string;
  categoryPalette: readonly string[];
}

export const LIGHT: Palette = {
  paper: "#f3f6f4",
  surface: "#eaf0ed",
  card: "#ffffff",
  dialogSurface: "#ffffff",
  control: "#e3e9e5",
  tableHeader: "#eff3f1",
  navHoverBg: "#e1e8e4",
  border: "#c9d2cd",
  dialogBackdrop: "#171717",
  ink: "#171717",
  bodyInk: "#4d4d4d",
  mutedInk: "#666666",
  disabledInk: "#999999",
  tooltipBg: "#171717",
  tooltipInk: "#fafafa",
  primaryBg: "#171717",
  primaryInk: "#ffffff",
  accent: "#297a3a",
  navActiveBg: "#e4efe9",
  navActiveInk: "#297a3a",
  dangerBg: "#faeceb",
  dangerBorder: "#d8a2a0",
  dangerInk: "#b83c36",
  dangerSolidBg: "#b83c36",
  dangerSolidInk: "#fff0ee",
  warningBg: "#fef7ec",
  warningBorder: "#e9c992",
  warningBadgeBg: "#f5e2bf",
  warningBadgeInk: "#865715",
  warningInk: "#6e4811",
  buttonHoverBg: "#edf2ef",
  buttonPressBg: "#e4eae6",
  primaryHoverBg: "#2d2d2d",
  primaryPressBg: "#3b3b3b",
  dangerHoverBg: "#a8322d",
  dangerPressBg: "#922b27",
  controlHoverBg: "#d9e1dc",
  cardHoverBg: "#f0f4f2",
  switchOffTrack: "#89928d",
  switchOnTrack: "#297a3a",
  switchOffThumb: "#ffffff",
  switchOnThumb: "#ffffff",
  progressTrack: "#d7dfda",
  subtleBadgeBg: "#e6eeea",
  subtleCellBg: "#eff5f2",
  subtleCellBorder: "#cbd6cf",
  solidBadgeInk: "#ffffff",
  positiveBadgeBg: "#dcfce7",
  positiveBadgeInk: "#166534",
  negativeBadgeBg: "#fee2e2",
  negativeBadgeInk: "#b91c1c",
  infoBadgeBg: "#eaf2ff",
  infoBorder: "#bfd4f2",
  infoBadgeInk: "#1d4e89",
  highlightBadgeBg: "#fff4d6",
  highlightBadgeInk: "#8b6413",
  rarityFiveBg: "#fef3c7",
  rarityFiveInk: "#b45309",
  rarityFourBg: "#f3e8ff",
  rarityFourInk: "#7c3aed",
  rarityThreeInk: "#2563eb",
  rarityOtherBg: "#e8eef5",
  rarityOtherInk: "#485b73",
  meterGoodFill: "#cfe8d9",
  meterMidFill: "#ccd8e8",
  meterHighFill: "#f0d3d3",
  focusRing: "#297a3a",
  categoryPalette: [
    "#377d6a",
    "#466a9e",
    "#705a9b",
    "#855a2d",
    "#823b45",
    "#4b6b36",
    "#734b23",
    "#3d5e7d",
  ],
};

export const DARK: Palette = {
  paper: "#101720",
  surface: "#151f29",
  card: "#17232d",
  dialogSurface: "#1b2733",
  control: "#1b2733",
  tableHeader: "#1b2733",
  navHoverBg: "#1a2530",
  border: "#304452",
  dialogBackdrop: "#000000",
  ink: "#e6f0f5",
  bodyInk: "#b9c8d2",
  mutedInk: "#a6b8c6",
  disabledInk: "#6f8494",
  tooltipBg: "#ebebeb",
  tooltipInk: "#171717",
  primaryBg: "#e8eef0",
  primaryInk: "#101720",
  accent: "#83dfc3",
  navActiveBg: "#1b332e",
  navActiveInk: "#83dfc3",
  dangerBg: "#3d2225",
  dangerBorder: "#70454a",
  dangerInk: "#f29b95",
  dangerSolidBg: "#a3453f",
  dangerSolidInk: "#fff0ee",
  warningBg: "#2a2216",
  warningBorder: "#5c4626",
  warningBadgeBg: "#3d301c",
  warningBadgeInk: "#f1c580",
  warningInk: "#e8cfa3",
  buttonHoverBg: "#1d2a36",
  buttonPressBg: "#22313e",
  primaryHoverBg: "#f4f8fa",
  primaryPressBg: "#dfe8eb",
  dangerHoverBg: "#8f3a35",
  dangerPressBg: "#7a2f2b",
  controlHoverBg: "#22313e",
  cardHoverBg: "#1c2a35",
  switchOffTrack: "#5c7182",
  switchOnTrack: "#83dfc3",
  switchOffThumb: "#e6f0f5",
  switchOnThumb: "#142821",
  progressTrack: "#2a3a48",
  subtleBadgeBg: "#243440",
  subtleCellBg: "#1f2b35",
  subtleCellBorder: "#344652",
  solidBadgeInk: "#111c18",
  positiveBadgeBg: "#1f4031",
  positiveBadgeInk: "#86efac",
  negativeBadgeBg: "#4a2626",
  negativeBadgeInk: "#fca5a5",
  infoBadgeBg: "#1b3342",
  infoBorder: "#2c4e66",
  infoBadgeInk: "#94c6f5",
  highlightBadgeBg: "#4b3d1a",
  highlightBadgeInk: "#e8c46a",
  rarityFiveBg: "#4a3b16",
  rarityFiveInk: "#fbbf24",
  rarityFourBg: "#362548",
  rarityFourInk: "#c4b5fd",
  rarityThreeInk: "#60a5fa",
  rarityOtherBg: "#283545",
  rarityOtherInk: "#a9bdd6",
  meterGoodFill: "#1f4a37",
  meterMidFill: "#29405c",
  meterHighFill: "#552e34",
  focusRing: "#83dfc3",
  categoryPalette: [
    "#6bc4aa",
    "#7fb0d8",
    "#b19cd6",
    "#d4a46c",
    "#d88a92",
    "#97bd74",
    "#c99a66",
    "#8aa9c4",
  ],
};

export type Tone = "neutral" | "accent" | "warning" | "danger";

/** Reactive palette for the current effective light/dark appearance. */
export function p(): Palette {
  return colorScheme() === "dark" ? DARK : LIGHT;
}

export interface ToneColors {
  background: string;
  border: string;
  foreground: string;
}

export function toneColors(p: Palette, tone: Tone): ToneColors {
  switch (tone) {
    case "accent":
      return { background: p.navActiveBg, border: p.border, foreground: p.navActiveInk };
    case "warning":
      return { background: p.warningBg, border: p.warningBorder, foreground: p.warningInk };
    case "danger":
      return { background: p.dangerBg, border: p.dangerBorder, foreground: p.dangerInk };
    default:
      return { background: p.control, border: p.border, foreground: p.mutedInk };
  }
}

export function alertColors(p: Palette, tone: Tone): ToneColors {
  if (tone === "neutral") {
    return { background: p.infoBadgeBg, border: p.infoBorder, foreground: p.infoBadgeInk };
  }
  return toneColors(p, tone);
}
