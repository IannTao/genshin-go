//! The one dual-theme semantic palette for the TSX shell and shared design system.
//!
//! Values mirror `DESIGN.md` §02 and `crates/ui/src/tokens.rs` exactly. Other
//! TSX modules must read colors from `palette()` here instead of writing raw
//! hex values or rgb()/hsl() expressions.
import { colorScheme } from "nsh";
import type { Tone } from "./tone";

export type { Tone } from "./tone";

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
  secondaryHoverBg: string;
  segmentedThumbBg: string;
  segmentedThumbBorder: string;
  dangerIconBg: string;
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
  upBadgeBg: string;
  upBadgeBorder: string;
  upBadgeInk: string;
  lossBadgeBg: string;
  lossBadgeBorder: string;
  lossBadgeInk: string;
  rarityFiveBg: string;
  rarityFiveInk: string;
  rarityFourBg: string;
  rarityFourInk: string;
  rarityThreeInk: string;
  rarityOtherBg: string;
  rarityOtherInk: string;
  rarityIconOneBg: string;
  rarityIconOneBorder: string;
  rarityIconOneInk: string;
  rarityIconTwoBg: string;
  rarityIconTwoBorder: string;
  rarityIconTwoInk: string;
  rarityIconThreeBg: string;
  rarityIconThreeBorder: string;
  rarityIconThreeInk: string;
  rarityIconFourBg: string;
  rarityIconFourBorder: string;
  rarityIconFourInk: string;
  rarityIconFiveBg: string;
  rarityIconFiveBorder: string;
  rarityIconFiveInk: string;
  abilityIconBg: string;
  abilityIconBorder: string;
  abilityIconInk: string;
  meterGoodFill: string;
  meterMidFill: string;
  meterHighFill: string;
  focusRing: string;
  categoryPalette: readonly string[];
}

export const LIGHT: Palette = {
  paper: "#efe9de",
  surface: "#e5ded0",
  card: "#fbf8f3",
  dialogSurface: "#fbf8f3",
  control: "#ddd5c5",
  tableHeader: "#ece5d8",
  navHoverBg: "#dcd3c3",
  border: "#c6bca9",
  dialogBackdrop: "#252a36",
  ink: "#252a36",
  bodyInk: "#404756",
  mutedInk: "#505766",
  disabledInk: "#888c96",
  tooltipBg: "#252a36",
  tooltipInk: "#fbf8f3",
  primaryBg: "#252a36",
  primaryInk: "#fbf8f3",
  accent: "#845e22",
  navActiveBg: "#ece2cd",
  navActiveInk: "#674715",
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
  buttonHoverBg: "#f4efe5",
  buttonPressBg: "#eae2d4",
  primaryHoverBg: "#363d4d",
  primaryPressBg: "#454d61",
  dangerHoverBg: "#a8322d",
  dangerPressBg: "#922b27",
  controlHoverBg: "#d3cab8",
  cardHoverBg: "#f6f2ea",
  switchOffTrack: "#847e72",
  switchOnTrack: "#845e22",
  switchOffThumb: "#fbf8f3",
  switchOnThumb: "#fbf8f3",
  progressTrack: "#d5ccb9",
  subtleBadgeBg: "#e6dfd1",
  subtleCellBg: "#f4efe5",
  subtleCellBorder: "#ccc2af",
  secondaryHoverBg: "#ddd5c5",
  segmentedThumbBg: "#fbf8f3",
  segmentedThumbBorder: "#ccc2af",
  dangerIconBg: "#b83c361c",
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
  upBadgeBg: "#fdf5e4",
  upBadgeBorder: "#e5cea0",
  upBadgeInk: "#8a560b",
  lossBadgeBg: "#f7e4e3",
  lossBadgeBorder: "#dfa8a6",
  lossBadgeInk: "#b13832",
  rarityFiveBg: "#fef3c7",
  rarityFiveInk: "#b45309",
  rarityFourBg: "#f3e8ff",
  rarityFourInk: "#7c3aed",
  rarityThreeInk: "#2563eb",
  rarityOtherBg: "#e8eef5",
  rarityOtherInk: "#485b73",
  rarityIconOneBg: "#e8ebee",
  rarityIconOneBorder: "#b9c1c8",
  rarityIconOneInk: "#3f4a55",
  rarityIconTwoBg: "#dcebd8",
  rarityIconTwoBorder: "#a6c4a0",
  rarityIconTwoInk: "#1f5a30",
  rarityIconThreeBg: "#d6e4f5",
  rarityIconThreeBorder: "#9fbcdd",
  rarityIconThreeInk: "#194b85",
  rarityIconFourBg: "#e9dcf7",
  rarityIconFourBorder: "#c0a4dc",
  rarityIconFourInk: "#5a2a9e",
  rarityIconFiveBg: "#fbe6b4",
  rarityIconFiveBorder: "#dfb864",
  rarityIconFiveInk: "#7a4308",
  abilityIconBg: "#1f242d",
  abilityIconBorder: "#404756",
  abilityIconInk: "#ffffff",
  meterGoodFill: "#cfe8d9",
  meterMidFill: "#ccd8e8",
  meterHighFill: "#f0d3d3",
  focusRing: "#845e22",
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
  secondaryHoverBg: "#2c3e4c",
  segmentedThumbBg: "#243440",
  segmentedThumbBorder: "#3b5263",
  dangerIconBg: "#f29b9524",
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
  upBadgeBg: "#2c2316",
  upBadgeBorder: "#5e4724",
  upBadgeInk: "#f3c87c",
  lossBadgeBg: "#3d2225",
  lossBadgeBorder: "#70454a",
  lossBadgeInk: "#f29b95",
  rarityFiveBg: "#4a3b16",
  rarityFiveInk: "#fbbf24",
  rarityFourBg: "#362548",
  rarityFourInk: "#c4b5fd",
  rarityThreeInk: "#60a5fa",
  rarityOtherBg: "#283545",
  rarityOtherInk: "#a9bdd6",
  rarityIconOneBg: "#2a3541",
  rarityIconOneBorder: "#4a5b6a",
  rarityIconOneInk: "#c7d3dd",
  rarityIconTwoBg: "#223d2c",
  rarityIconTwoBorder: "#446a50",
  rarityIconTwoInk: "#a8dbb0",
  rarityIconThreeBg: "#1e3a56",
  rarityIconThreeBorder: "#3c607f",
  rarityIconThreeInk: "#a3caf5",
  rarityIconFourBg: "#382a52",
  rarityIconFourBorder: "#614d80",
  rarityIconFourInk: "#d6c5ff",
  rarityIconFiveBg: "#4a3a15",
  rarityIconFiveBorder: "#7c6328",
  rarityIconFiveInk: "#fbd06b",
  abilityIconBg: "#4a3a15",
  abilityIconBorder: "#7c6328",
  abilityIconInk: "#ffffff",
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
  if (tone === "accent") {
    return { background: p.card, border: p.border, foreground: p.ink };
  }
  return toneColors(p, tone);
}

export type RarityLevel = 1 | 2 | 3 | 4 | 5;

export function normalizeRarity(
  rarity: number | null | undefined,
): RarityLevel | null {
  if (rarity == null || !Number.isFinite(rarity)) return null;
  const rounded = Math.trunc(rarity);
  if (rounded < 1 || rounded > 5) return null;
  return rounded as RarityLevel;
}

/** High-contrast badge tokens for transparent white-line official ability icons. */
export function abilityIconColors(palette: Palette): ToneColors {
  return {
    background: palette.abilityIconBg,
    border: palette.abilityIconBorder,
    foreground: palette.abilityIconInk,
  };
}

/** Flat icon-slot rarity tokens shared by character, weapon, artifact and item icons. */
export function rarityIconColors(
  palette: Palette,
  rarity: number | null | undefined,
): ToneColors {
  switch (normalizeRarity(rarity)) {
    case 1:
      return {
        background: palette.rarityIconOneBg,
        border: palette.rarityIconOneBorder,
        foreground: palette.rarityIconOneInk,
      };
    case 2:
      return {
        background: palette.rarityIconTwoBg,
        border: palette.rarityIconTwoBorder,
        foreground: palette.rarityIconTwoInk,
      };
    case 3:
      return {
        background: palette.rarityIconThreeBg,
        border: palette.rarityIconThreeBorder,
        foreground: palette.rarityIconThreeInk,
      };
    case 4:
      return {
        background: palette.rarityIconFourBg,
        border: palette.rarityIconFourBorder,
        foreground: palette.rarityIconFourInk,
      };
    case 5:
      return {
        background: palette.rarityIconFiveBg,
        border: palette.rarityIconFiveBorder,
        foreground: palette.rarityIconFiveInk,
      };
    default:
      return {
        background: palette.control,
        border: palette.border,
        foreground: palette.mutedInk,
      };
  }
}
