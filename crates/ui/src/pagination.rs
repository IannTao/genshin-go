//! Shared page math, page state, and focus-registered pager controls.

use crate::components::secondary_button_style;
use crate::keyboard::register_button;
use crate::spacing::{RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3};
use crate::tokens::{INK, MUTED_INK};
use crate::typography::{control_text, meta_text};
use nsh_core::prelude::*;
use std::rc::Rc;

/// Returns the number of pages needed for `total` items at `per_page` per page.
///
/// An empty list still occupies one page so callers can render a stable page
/// status and pager without special casing zero.
#[must_use]
pub fn page_count(total: usize, per_page: usize) -> usize {
    if per_page == 0 {
        return 1;
    }
    total.div_ceil(per_page).max(1)
}

/// A clamped window over a paginated list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageWindow {
    /// Total number of items in the filtered list.
    pub total: usize,
    /// Items mounted per page.
    pub per_page: usize,
    /// Zero-based index of the clamped current page.
    pub index: usize,
    /// Total number of pages, at least one.
    pub pages: usize,
    /// First item index included in this window.
    pub start: usize,
    /// One past the last item index included in this window.
    pub end: usize,
}

impl PageWindow {
    /// Builds a window, clamping `page` into `0..pages` and the slice bounds
    /// into `0..=total`.
    #[must_use]
    pub fn new(total: usize, per_page: usize, page: usize) -> Self {
        let pages = page_count(total, per_page);
        let index = page.min(pages - 1);
        let start = index.saturating_mul(per_page).min(total);
        let end = start.saturating_add(per_page).min(total);
        Self {
            total,
            per_page,
            index,
            pages,
            start,
            end,
        }
    }

    /// Returns the previous page index when this window is not on the first page.
    #[must_use]
    pub fn previous(self) -> Option<usize> {
        self.index.checked_sub(1)
    }

    /// Returns the next page index when this window is not on the last page.
    #[must_use]
    pub fn next(self) -> Option<usize> {
        (self.index + 1 < self.pages).then_some(self.index + 1)
    }

    /// Returns the part of `items` covered by this window.
    #[must_use]
    pub fn slice<T>(self, items: &[T]) -> &[T] {
        let start = self.start.min(items.len());
        let end = self.end.min(items.len()).max(start);
        &items[start..end]
    }
}

/// Reactive page index with clamping and filter-reset helpers.
///
/// Pages that keep one index per tab or UID can keep their own signal and use
/// [`PageWindow`] directly; pages with a plain index should use this state so
/// filter changes reset through one shared operation.
#[derive(Clone, Copy)]
pub struct PageState(Signal<usize>);

impl PageState {
    /// Creates page state starting on the first page.
    #[must_use]
    pub fn new() -> Self {
        Self(signal(0_usize))
    }

    /// Returns the raw stored index; it may be stale until [`PageWindow`] clamps it.
    #[must_use]
    pub fn raw(self) -> usize {
        self.0.get()
    }

    /// Stores an index; rendering clamps it against the current page count.
    pub fn set(self, index: usize) {
        self.0.set(index);
    }

    /// Resets to the first page; call this whenever a filter or query changes.
    pub fn reset(self) {
        self.0.set(0);
    }

    /// Returns the clamped window for the current stored index.
    #[must_use]
    pub fn window(self, total: usize, per_page: usize) -> PageWindow {
        PageWindow::new(total, per_page, self.raw())
    }
}

impl Default for PageState {
    fn default() -> Self {
        Self::new()
    }
}

/// Layout of a combined pager row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PagerLayout {
    /// Status and buttons share one wrapped row with space between them.
    #[default]
    Split,
    /// Status and buttons share one left-aligned wrapped row.
    Inline,
}

/// Test identifiers attached to a pager and its parts.
///
/// [`Self::from_prefix`] derives `{prefix}-pager`, `{prefix}-page-status`,
/// `{prefix}-prev`, and `{prefix}-next` so existing page contracts stay valid.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PagerIds {
    /// Identifier of the combined pager row.
    pub pager: Option<SharedString>,
    /// Identifier of the page status text.
    pub status: Option<SharedString>,
    /// Identifier of the previous-page button.
    pub previous: Option<SharedString>,
    /// Identifier of the next-page button.
    pub next: Option<SharedString>,
}

impl PagerIds {
    /// Derives the shared `{prefix}-…` identifiers used by the workbench pages.
    #[must_use]
    pub fn from_prefix(prefix: &str) -> Self {
        Self {
            pager: Some(format!("{prefix}-pager").into()),
            status: Some(format!("{prefix}-page-status").into()),
            previous: Some(format!("{prefix}-prev").into()),
            next: Some(format!("{prefix}-next").into()),
        }
    }
}

/// Props for [`pager`], [`pager_status`], and [`pager_buttons`].
#[derive(Clone)]
pub struct PagerProps {
    window: PageWindow,
    status: Option<SharedString>,
    ids: PagerIds,
    previous_label: SharedString,
    next_label: SharedString,
    layout: PagerLayout,
    hide_unavailable: bool,
}

impl PagerProps {
    /// Builds pager props with the standard page status and labels.
    #[must_use]
    pub fn new(window: PageWindow) -> Self {
        Self {
            window,
            status: None,
            ids: PagerIds::default(),
            previous_label: "上一页".into(),
            next_label: "下一页".into(),
            layout: PagerLayout::Split,
            hide_unavailable: false,
        }
    }

    /// Uses the shared `{prefix}-…` test identifiers.
    #[must_use]
    pub fn id_prefix(mut self, prefix: &str) -> Self {
        self.ids = PagerIds::from_prefix(prefix);
        self
    }

    /// Replaces the automatic page status text with page-specific context.
    #[must_use]
    pub fn status_text(mut self, status: impl Into<SharedString>) -> Self {
        self.status = Some(status.into());
        self
    }

    /// Overrides the page status test identifier.
    #[must_use]
    pub fn status_test_id(mut self, test_id: &str) -> Self {
        self.ids.status = Some(test_id.to_owned().into());
        self
    }

    /// Overrides the previous-page button label.
    #[must_use]
    pub fn previous_label(mut self, label: impl Into<SharedString>) -> Self {
        self.previous_label = label.into();
        self
    }

    /// Overrides the next-page button label.
    #[must_use]
    pub fn next_label(mut self, label: impl Into<SharedString>) -> Self {
        self.next_label = label.into();
        self
    }

    /// Sets the row layout.
    #[must_use]
    pub fn layout(mut self, layout: PagerLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Hides the prev/next button at a boundary instead of showing it disabled.
    #[must_use]
    pub fn hide_unavailable(mut self) -> Self {
        self.hide_unavailable = true;
        self
    }

    fn resolved_status(&self) -> SharedString {
        self.status
            .clone()
            .unwrap_or_else(|| page_status_text(self.window).into())
    }
}

/// Returns the shared `第 N / M 页` status text.
#[must_use]
pub fn page_status_text(window: PageWindow) -> String {
    format!("第 {} / {} 页", window.index + 1, window.pages)
}

/// Returns the legacy compact `第 N/M 页` status text.
///
/// Pages whose contracts predate the shared spacing keep this variant; new
/// pagers should use [`page_status_text`].
#[must_use]
pub fn page_status_text_compact(window: PageWindow) -> String {
    format!("第 {}/{} 页", window.index + 1, window.pages)
}

/// Builds the shared page status line for `props`.
#[must_use]
pub fn pager_status(props: &PagerProps) -> Text {
    let mut status = meta_text(props.resolved_status()).tabular_nums();
    if let Some(test_id) = &props.ids.status {
        status = status.test_id(test_id.as_str());
    }
    status
}

/// Builds only the focus-registered previous and next buttons for `props`.
///
/// Pages that show the page status above a table (or inside a richer summary
/// line) use this instead of the combined [`pager`].
#[must_use]
pub fn pager_buttons(props: &PagerProps, on_page: impl Fn(usize) + 'static) -> View {
    let window = props.window;
    let action: Rc<dyn Fn(usize)> = Rc::new(on_page);
    let previous = window.previous().map(|target| {
        let action = action.clone();
        pager_button(
            props.previous_label.clone(),
            props.ids.previous.as_ref(),
            move || action(target),
        )
    });
    let next = window.next().map(|target| {
        let action = action.clone();
        pager_button(
            props.next_label.clone(),
            props.ids.next.as_ref(),
            move || action(target),
        )
    });
    let previous = match (props.hide_unavailable, previous) {
        (true, None) => None,
        (false, None) => Some(disabled_pager_button(
            props.previous_label.clone(),
            props.ids.previous.as_ref(),
        )),
        (_, previous) => previous,
    };
    let next = match (props.hide_unavailable, next) {
        (true, None) => None,
        (false, None) => Some(disabled_pager_button(
            props.next_label.clone(),
            props.ids.next.as_ref(),
        )),
        (_, next) => next,
    };
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_2))
        .child(previous)
        .child(next)
}

/// Builds the shared page status and focus-registered pager row.
#[must_use]
pub fn pager(props: &PagerProps, on_page: impl Fn(usize) + 'static) -> View {
    let status = pager_status(props);
    let mut row = view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_2));
    if let Some(test_id) = &props.ids.pager {
        row = row.test_id(test_id.as_str());
    }
    if matches!(props.layout, PagerLayout::Split) {
        row = row.justify_between();
    }
    row.child(status).child(pager_buttons(props, on_page))
}

fn pager_button(
    label: SharedString,
    test_id: Option<&SharedString>,
    action: impl Fn() + 'static,
) -> View {
    let mut button = pager_button_frame(label, true);
    if let Some(test_id) = test_id {
        button = button.test_id(test_id.as_str());
    }
    register_button(secondary_button_style(button), Rc::new(action), None).0
}

fn disabled_pager_button(label: SharedString, test_id: Option<&SharedString>) -> View {
    let mut button = pager_button_frame(label, false);
    if let Some(test_id) = test_id {
        button = button.test_id(test_id.as_str());
    }
    register_button(
        secondary_button_style(button),
        Rc::new(|| {}),
        Some(Rc::new(|| false)),
    )
    .0
}

fn pager_button_frame(label: SharedString, enabled: bool) -> View {
    view()
        .px(px(SPACE_3))
        .py(px(SPACE_1))
        .rounded(px(RADIUS_CONTROL))
        .role(AccessibilityRole::Button)
        .child(
            control_text(label)
                .min_w(px(0.0))
                .text_color(if enabled { INK } else { MUTED_INK }),
        )
}
