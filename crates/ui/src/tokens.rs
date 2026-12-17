//! Dual-theme semantic color palette aligned with `DESIGN.md`.

use nsh_core::prelude::AdaptiveColor;

/// Page background canvas color (`#fafbfa` / `#101720`).
pub const PAPER: AdaptiveColor = AdaptiveColor::rgb(0x00fa_fbfa, 0x0010_1720);
/// Topbar and sidebar surface color (`#fafbfa` / `#151f29`).
pub const SURFACE: AdaptiveColor = AdaptiveColor::rgb(0x00fa_fbfa, 0x0015_1f29);
/// Card, input, and secondary button background color (`#ffffff` / `#17232d`).
pub const CARD: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x0017_232d);
/// Hairline border and divider color (`#eaedeb` / `#304452`).
pub const BORDER: AdaptiveColor = AdaptiveColor::rgb(0x00ea_edeb, 0x0030_4452);
/// Primary heading and high-emphasis text color (`#171717` / `#e6f0f5`).
pub const INK: AdaptiveColor = AdaptiveColor::rgb(0x0017_1717, 0x00e6_f0f5);
/// Standard readable body text color (`#4d4d4d` / `#b9c8d2`).
pub const BODY_INK: AdaptiveColor = AdaptiveColor::rgb(0x004d_4d4d, 0x00b9_c8d2);
/// Muted subtitle, label, and metadata text color (`#666666` / `#a6b8c6`).
pub const MUTED_INK: AdaptiveColor = AdaptiveColor::rgb(0x0066_6666, 0x00a6_b8c6);
/// Terminal green accent for active indicators and confirmation state (`#297a3a` / `#83dfc3`).
pub const ACCENT: AdaptiveColor = AdaptiveColor::rgb(0x0029_7a3a, 0x0083_dfc3);
/// Solid primary action button background color (`#171717` / `#e8eef0`).
pub const PRIMARY_BG: AdaptiveColor = AdaptiveColor::rgb(0x0017_1717, 0x00e8_eef0);
/// Solid primary action button text color (`#ffffff` / `#101720`).
pub const PRIMARY_INK: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x0010_1720);
/// Subtle control, segmented track, and badge background color (`#f1f3f2` / `#1b2733`).
pub const CONTROL: AdaptiveColor = AdaptiveColor::rgb(0x00f1_f3f2, 0x001b_2733);
/// Structured table header background color (`#f7f8f7` / `#1b2733`).
pub const TABLE_HEADER: AdaptiveColor = AdaptiveColor::rgb(0x00f7_f8f7, 0x001b_2733);
/// Active navigation and selected chip background tint (`#e4efe9` / `#1b332e`).
pub const NAV_ACTIVE_BG: AdaptiveColor = AdaptiveColor::rgb(0x00e4_efe9, 0x001b_332e);
/// Active navigation and selected chip foreground color (`#297a3a` / `#83dfc3`).
pub const NAV_ACTIVE_INK: AdaptiveColor = AdaptiveColor::rgb(0x0029_7a3a, 0x0083_dfc3);
/// Danger banner and error card background color (`#faeceb` / `#3d2225`).
pub const DANGER_BG: AdaptiveColor = AdaptiveColor::rgb(0x00fa_eceb, 0x003d_2225);
/// Danger banner and error card border color (`#d8a2a0` / `#70454a`).
pub const DANGER_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x00d8_a2a0, 0x0070_454a);
/// Danger foreground and text link color (`#b83c36` / `#f29b95`).
pub const DANGER_INK: AdaptiveColor = AdaptiveColor::rgb(0x00b8_3c36, 0x00f2_9b95);
/// Solid destructive confirmation button background color (`#b83c36` / `#a3453f`).
pub const DANGER_SOLID_BG: AdaptiveColor = AdaptiveColor::rgb(0x00b8_3c36, 0x00a3_453f);
/// Solid destructive confirmation button text color (`#fff0ee` / `#fff0ee`).
pub const DANGER_SOLID_INK: AdaptiveColor = AdaptiveColor::rgb(0x00ff_f0ee, 0x00ff_f0ee);
/// Warning banner background color (`#fef7ec` / `#2a2216`).
pub const WARNING_BG: AdaptiveColor = AdaptiveColor::rgb(0x00fe_f7ec, 0x002a_2216);
/// Warning banner border color (`#e9c992` / `#5c4626`).
pub const WARNING_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x00e9_c992, 0x005c_4626);
/// Warning badge background color (`#f5e2bf` / `#3d301c`).
pub const WARNING_BADGE_BG: AdaptiveColor = AdaptiveColor::rgb(0x00f5_e2bf, 0x003d_301c);
/// Warning badge foreground color (`#865715` / `#f1c580`).
pub const WARNING_BADGE_INK: AdaptiveColor = AdaptiveColor::rgb(0x0086_5715, 0x00f1_c580);
/// Warning banner text color (`#6e4811` / `#e8cfa3`).
pub const WARNING_INK: AdaptiveColor = AdaptiveColor::rgb(0x006e_4811, 0x00e8_cfa3);
/// Navigation and icon button hover background color (`#f3f5f4` / `#1a2530`).
pub const NAV_HOVER_BG: AdaptiveColor = AdaptiveColor::rgb(0x00f3_f5f4, 0x001a_2530);
/// Secondary button and clickable card hover background color (`#f6f8f7` / `#1d2a36`).
pub const BUTTON_HOVER_BG: AdaptiveColor = AdaptiveColor::rgb(0x00f6_f8f7, 0x001d_2a36);
/// Secondary button and clickable card pressed background color (`#edf0ee` / `#22313e`).
pub const BUTTON_PRESS_BG: AdaptiveColor = AdaptiveColor::rgb(0x00ed_f0ee, 0x0022_313e);
/// Primary button hover background color (`#2d2d2d` / `#f4f8fa`).
pub const PRIMARY_HOVER_BG: AdaptiveColor = AdaptiveColor::rgb(0x002d_2d2d, 0x00f4_f8fa);
/// Primary button pressed background color (`#3b3b3b` / `#dfe8eb`).
pub const PRIMARY_PRESS_BG: AdaptiveColor = AdaptiveColor::rgb(0x003b_3b3b, 0x00df_e8eb);
/// Solid danger button hover background color (`#a8322d` / `#8f3a35`).
pub const DANGER_HOVER_BG: AdaptiveColor = AdaptiveColor::rgb(0x00a8_322d, 0x008f_3a35);
/// Solid danger button pressed background color (`#922b27` / `#7a2f2b`).
pub const DANGER_PRESS_BG: AdaptiveColor = AdaptiveColor::rgb(0x0092_2b27, 0x007a_2f2b);
/// Neutral control hover background color (`#e8ecea` / `#22313e`).
pub const CONTROL_HOVER_BG: AdaptiveColor = AdaptiveColor::rgb(0x00e8_ecea, 0x0022_313e);
/// Elevated card hover background color (`#f7f9f8` / `#1c2a35`).
pub const CARD_HOVER_BG: AdaptiveColor = AdaptiveColor::rgb(0x00f7_f9f8, 0x001c_2a35);
/// Disabled control foreground color (`#999999` / `#6f8494`).
pub const DISABLED_INK: AdaptiveColor = AdaptiveColor::rgb(0x0099_9999, 0x006f_8494);
/// Tooltip surface background color (`#171717` / `#ebebeb`).
pub const TOOLTIP_BG: AdaptiveColor = AdaptiveColor::rgb(0x0017_1717, 0x00eb_ebeb);
/// Tooltip text color (`#fafafa` / `#171717`).
pub const TOOLTIP_INK: AdaptiveColor = AdaptiveColor::rgb(0x00fa_fafa, 0x0017_1717);
/// Modal scrim color behind dialogs; the sole place allowed to use `#000000`.
pub const DIALOG_BACKDROP: AdaptiveColor = AdaptiveColor::rgb(0x0017_1717, 0x0000_0000);
/// Keyboard focus ring color (`#297a3a` / `#83dfc3`).
pub const FOCUS_RING: AdaptiveColor = AdaptiveColor::rgb(0x0029_7a3a, 0x0083_dfc3);
/// Switch track background color when unchecked (`#89928d` / `#5c7182`, WCAG 1.4.11 >= 3:1).
pub const SWITCH_OFF_TRACK: AdaptiveColor = AdaptiveColor::rgb(0x0089_928d, 0x005c_7182);
/// Switch track background color when checked.
pub const SWITCH_ON_TRACK: AdaptiveColor = AdaptiveColor::rgb(0x0029_7a3a, 0x0083_dfc3);
/// Switch thumb fill color when unchecked.
pub const SWITCH_OFF_THUMB: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x00e6_f0f5);
/// Switch thumb fill color when checked.
pub const SWITCH_ON_THUMB: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x0014_2821);
/// Progress bar unfilled track background color.
pub const PROGRESS_TRACK: AdaptiveColor = AdaptiveColor::rgb(0x00ea_edeb, 0x002a_3a48);
/// Muted metadata badge background color.
pub const SUBTLE_BADGE_BG: AdaptiveColor = AdaptiveColor::rgb(0x00ee_f3f1, 0x0024_3440);
/// Elevated dialog card surface background color.
pub const DIALOG_SURFACE: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x001b_2733);
/// Subtle bordered option cell background color inside dialogs.
pub const SUBTLE_CELL_BG: AdaptiveColor = AdaptiveColor::rgb(0x00f6_faf7, 0x001f_2b35);
/// Subtle bordered option cell outline color inside dialogs.
pub const SUBTLE_CELL_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x00de_e7e1, 0x0034_4652);
/// Five-star rarity pill background color.
pub const RARITY_FIVE_BG: AdaptiveColor = AdaptiveColor::rgb(0x00fe_f3c7, 0x004a_3b16);
/// Five-star rarity foreground text color.
pub const RARITY_FIVE_INK: AdaptiveColor = AdaptiveColor::rgb(0x00b4_5309, 0x00fb_bf24);
/// Five-star rarity solid indicator fill color.
pub const RARITY_FIVE_SOLID: AdaptiveColor = AdaptiveColor::rgb(0x00b4_5309, 0x00fb_bf24);
/// Four-star rarity pill background color.
pub const RARITY_FOUR_BG: AdaptiveColor = AdaptiveColor::rgb(0x00f3_e8ff, 0x0036_2548);
/// Four-star rarity foreground text color.
pub const RARITY_FOUR_INK: AdaptiveColor = AdaptiveColor::rgb(0x007c_3aed, 0x00c4_b5fd);
/// Four-star rarity solid indicator fill color.
pub const RARITY_FOUR_SOLID: AdaptiveColor = AdaptiveColor::rgb(0x007c_3aed, 0x00c4_b5fd);
/// Three-star rarity foreground text color.
pub const RARITY_THREE_INK: AdaptiveColor = AdaptiveColor::rgb(0x0025_63eb, 0x0060_a5fa);
/// Three-star rarity solid indicator fill color.
pub const RARITY_THREE_SOLID: AdaptiveColor = AdaptiveColor::rgb(0x0025_63eb, 0x0060_a5fa);
/// Low-tier rarity pill background color.
pub const RARITY_OTHER_BG: AdaptiveColor = AdaptiveColor::rgb(0x00e8_eef5, 0x0028_3545);
/// Low-tier rarity foreground text color.
pub const RARITY_OTHER_INK: AdaptiveColor = AdaptiveColor::rgb(0x0048_5b73, 0x00a9_bdd6);
/// Positive status badge background color.
pub const POSITIVE_BADGE_BG: AdaptiveColor = AdaptiveColor::rgb(0x00dc_fce7, 0x001f_4031);
/// Positive status badge foreground text color.
pub const POSITIVE_BADGE_INK: AdaptiveColor = AdaptiveColor::rgb(0x0016_6534, 0x0086_efac);
/// Negative status badge background color.
pub const NEGATIVE_BADGE_BG: AdaptiveColor = AdaptiveColor::rgb(0x00fe_e2e2, 0x004a_2626);
/// Negative status badge foreground text color.
pub const NEGATIVE_BADGE_INK: AdaptiveColor = AdaptiveColor::rgb(0x00b9_1c1c, 0x00fc_a5a5);
/// Favorable pity distribution meter fill color.
pub const METER_GOOD_FILL: AdaptiveColor = AdaptiveColor::rgb(0x00cf_e8d9, 0x001f_4a37);
/// Mid-range pity distribution meter fill color.
pub const METER_MID_FILL: AdaptiveColor = AdaptiveColor::rgb(0x00cc_d8e8, 0x0029_405c);
/// High-pity distribution meter fill color.
pub const METER_HIGH_FILL: AdaptiveColor = AdaptiveColor::rgb(0x00f0_d3d3, 0x0055_2e34);
/// Informational highlight pill background color.
pub const INFO_BADGE_BG: AdaptiveColor = AdaptiveColor::rgb(0x00ea_f2ff, 0x001b_3342);
/// Informational banner border color.
pub const INFO_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x00bf_d4f2, 0x002c_4e66);
/// Informational highlight pill text color.
pub const INFO_BADGE_INK: AdaptiveColor = AdaptiveColor::rgb(0x001d_4e89, 0x0094_c6f5);
/// Warm highlight pill background color.
pub const HIGHLIGHT_BADGE_BG: AdaptiveColor = AdaptiveColor::rgb(0x00ff_f4d6, 0x004b_3d1a);
/// Warm highlight pill text color.
pub const HIGHLIGHT_BADGE_INK: AdaptiveColor = AdaptiveColor::rgb(0x008b_6413, 0x00e8_c46a);
/// High-contrast text color placed inside solid category and rarity badges.
pub const SOLID_BADGE_INK: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x0011_1c18);

/// Eight dual-theme category accent colors for structured item groups.
pub const CATEGORY_PALETTE: [AdaptiveColor; 8] = [
    AdaptiveColor::rgb(0x0037_7d6a, 0x006b_c4aa),
    AdaptiveColor::rgb(0x0046_6a9e, 0x007f_b0d8),
    AdaptiveColor::rgb(0x0070_5a9b, 0x00b1_9cd6),
    AdaptiveColor::rgb(0x0085_5a2d, 0x00d4_a46c),
    AdaptiveColor::rgb(0x0082_3b45, 0x00d8_8a92),
    AdaptiveColor::rgb(0x004b_6b36, 0x0097_bd74),
    AdaptiveColor::rgb(0x0073_4b23, 0x00c9_9a66),
    AdaptiveColor::rgb(0x003d_5e7d, 0x008a_a9c4),
];

/// Semantic surface tone used by banners and status badges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Neutral informational surface.
    Neutral,
    /// Terminal green confirmation or active surface.
    Accent,
    /// Risk or degraded warning surface.
    Warning,
    /// Error or destructive danger surface.
    Danger,
}

impl Tone {
    /// Returns `(background, border, foreground)` colors for this semantic tone.
    #[must_use]
    pub const fn colors(self) -> (AdaptiveColor, AdaptiveColor, AdaptiveColor) {
        match self {
            Self::Neutral => (CONTROL, BORDER, MUTED_INK),
            Self::Accent => (NAV_ACTIVE_BG, BORDER, NAV_ACTIVE_INK),
            Self::Warning => (WARNING_BG, WARNING_BORDER, WARNING_INK),
            Self::Danger => (DANGER_BG, DANGER_BORDER, DANGER_INK),
        }
    }

    /// Returns `(background, border, foreground)` colors for inline alert banners.
    ///
    /// Neutral banners intentionally use the informational blue tint rather than `CONTROL`
    /// so status notices cannot be confused with disabled inputs.
    #[must_use]
    pub const fn banner_colors(self) -> (AdaptiveColor, AdaptiveColor, AdaptiveColor) {
        match self {
            Self::Neutral => (INFO_BADGE_BG, INFO_BORDER, INFO_BADGE_INK),
            Self::Accent | Self::Warning | Self::Danger => self.colors(),
        }
    }
}
