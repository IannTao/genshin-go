//! Seven-step desktop font scale and semantic text helpers.

use crate::tokens::{BODY_INK, INK, MUTED_INK};
use nsh_core::prelude::*;

/// Primary page header font size (`30px`).
pub const PAGE_TITLE: f32 = 30.0;
/// Detail hero or modal headline font size (`20px`).
pub const DETAIL_TITLE: f32 = 20.0;
/// Card and section heading font size (`16px`).
pub const CARD_HEADING: f32 = 16.0;
/// Button, navigation, tab, and standard body font size (`14px`).
pub const CONTROL: f32 = 14.0;
/// Compact body, subtitle, description, and property row font size (`13px`).
pub const BODY: f32 = 13.0;
/// Status label, badge, tooltip, and table metadata font size (`12px`).
pub const META: f32 = 12.0;
/// Compact eyebrow micro-label font size (`11px`).
pub const EYEBROW: f32 = 11.0;

/// Builds the page-level `30px` primary title.
#[must_use]
pub fn page_title(label: impl IntoReactive<SharedString>) -> Text {
    text(label).text_size(px(PAGE_TITLE)).text_color(INK)
}

/// Builds a `30px` primary title that steps down to `20px` on narrow layouts.
#[must_use]
pub fn responsive_page_title(
    label: impl IntoReactive<SharedString>,
    narrow: impl Fn() -> bool + 'static,
) -> Text {
    text(label)
        .text_size(move || px(if narrow() { DETAIL_TITLE } else { PAGE_TITLE }))
        .text_color(INK)
}

/// Builds a `20px` bold detail card or dialog title.
#[must_use]
pub fn detail_title(label: impl IntoReactive<SharedString>) -> Text {
    text(label)
        .text_size(px(DETAIL_TITLE))
        .font_weight(FontWeight::BOLD)
        .text_color(INK)
}

/// Builds a `16px` semibold card or section heading.
#[must_use]
pub fn card_heading(label: impl IntoReactive<SharedString>) -> Text {
    text(label)
        .text_size(px(CARD_HEADING))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(INK)
}

/// Builds a `14px` semibold primary item title for list rows and detail entries.
#[must_use]
pub fn item_title(label: impl IntoReactive<SharedString>) -> Text {
    text(label)
        .text_size(px(CONTROL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(INK)
}

/// Builds a `14px` standard control label or short UI caption.
///
/// Do not place this inside custom solid buttons (whose contrast foreground comes
/// from the button surface) or use it as a substitute for [`body_text`] / [`muted_text`]
/// in list descriptions.
#[must_use]
pub fn control_text(label: impl IntoReactive<SharedString>) -> Text {
    text(label).text_size(px(CONTROL)).text_color(INK)
}

/// Builds a `13px` standard readable body text block.
#[must_use]
pub fn body_text(content: impl IntoReactive<SharedString>) -> Text {
    text(content).text_size(px(BODY)).text_color(BODY_INK)
}

/// Builds a `13px` muted secondary description or label.
#[must_use]
pub fn muted_text(content: impl IntoReactive<SharedString>) -> Text {
    text(content).text_size(px(BODY)).text_color(MUTED_INK)
}

/// Builds a `12px` muted metadata text node.
#[must_use]
pub fn meta_text(content: impl IntoReactive<SharedString>) -> Text {
    text(content).text_size(px(META)).text_color(MUTED_INK)
}

/// Builds an `11px` eyebrow micro-label.
#[must_use]
pub fn eyebrow_text(content: impl IntoReactive<SharedString>) -> Text {
    text(content)
        .text_size(px(EYEBROW))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(MUTED_INK)
}

/// Builds a `13px` tabular-numeral value text node for UIDs, counts, and timestamps.
#[must_use]
pub fn tabular_value(content: impl IntoReactive<SharedString>) -> Text {
    text(content)
        .text_size(px(BODY))
        .text_color(INK)
        .tabular_nums()
}
