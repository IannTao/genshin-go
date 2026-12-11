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
/// Tooltip surface background color (`#171717` / `#ebebeb`).
pub const TOOLTIP_BG: AdaptiveColor = AdaptiveColor::rgb(0x0017_1717, 0x00eb_ebeb);
/// Tooltip text color (`#fafafa` / `#171717`).
pub const TOOLTIP_INK: AdaptiveColor = AdaptiveColor::rgb(0x00fa_fafa, 0x0017_1717);
/// Modal scrim color behind dialogs; the sole place allowed to use `#000000`.
pub const DIALOG_BACKDROP: AdaptiveColor = AdaptiveColor::rgb(0x0017_1717, 0x0000_0000);
/// Keyboard focus ring color (`#297a3a` / `#83dfc3`).
pub const FOCUS_RING: AdaptiveColor = AdaptiveColor::rgb(0x0029_7a3a, 0x0083_dfc3);
/// Switch track background color when unchecked.
pub const SWITCH_OFF_TRACK: AdaptiveColor = AdaptiveColor::rgb(0x00e4_e6e5, 0x002a_3a48);
/// Switch track background color when checked.
pub const SWITCH_ON_TRACK: AdaptiveColor = AdaptiveColor::rgb(0x0029_7a3a, 0x0083_dfc3);
/// Switch thumb fill color when unchecked.
pub const SWITCH_OFF_THUMB: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x00e6_f0f5);
/// Switch thumb fill color when checked.
pub const SWITCH_ON_THUMB: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x0014_2821);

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
}
