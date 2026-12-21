//! Shared page math for TSX-leaned list projections.

/// Returns the number of pages needed for `total` items at `per_page` per page.
///
/// An empty list still occupies one page so callers can render a stable page
/// status and pager without special casing zero.
#[must_use]
pub(crate) fn page_count(total: usize, per_page: usize) -> usize {
    if per_page == 0 {
        return 1;
    }
    total.div_ceil(per_page).max(1)
}

/// A clamped window over a paginated list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PageWindow {
    /// Total number of items in the filtered list.
    pub(crate) total: usize,
    /// Items mounted per page.
    pub(crate) per_page: usize,
    /// Zero-based index of the clamped current page.
    pub(crate) index: usize,
    /// Total number of pages, at least one.
    pub(crate) pages: usize,
    /// First item index included in this window.
    pub(crate) start: usize,
    /// One past the last item index included in this window.
    pub(crate) end: usize,
}

impl PageWindow {
    /// Builds a window, clamping `page` into `0..pages` and the slice bounds
    /// into `0..=total`.
    #[must_use]
    pub(crate) fn new(total: usize, per_page: usize, page: usize) -> Self {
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

    /// Returns the part of `items` covered by this window.
    #[must_use]
    pub(crate) fn slice<T>(self, items: &[T]) -> &[T] {
        let start = self.start.min(items.len());
        let end = self.end.min(items.len()).max(start);
        &items[start..end]
    }
}
