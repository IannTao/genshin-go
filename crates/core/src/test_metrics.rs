//! Thread-local store instrumentation used by performance regression tests.

use std::cell::Cell;

/// Counters collected by the shared local store since the last [`reset`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoreMetrics {
    /// SQLite connections opened.
    pub connections: u64,
    /// Deferred read transactions started.
    pub read_transactions: u64,
    /// Immediate write transactions started.
    pub write_transactions: u64,
    /// Read queries executed through the typed transaction helpers.
    pub queries: u64,
    /// Rows returned by those read queries.
    pub rows: u64,
    /// JSON payloads decoded from saved roster or inventory rows.
    pub json_decodes: u64,
}

const ZERO: StoreMetrics = StoreMetrics {
    connections: 0,
    read_transactions: 0,
    write_transactions: 0,
    queries: 0,
    rows: 0,
    json_decodes: 0,
};

thread_local! {
    static METRICS: Cell<StoreMetrics> = const { Cell::new(ZERO) };
}

fn update(change: impl FnOnce(&mut StoreMetrics)) {
    METRICS.with(|cell| {
        let mut metrics = cell.get();
        change(&mut metrics);
        cell.set(metrics);
    });
}

/// Clears every counter before a measurement window.
pub fn reset() {
    METRICS.with(|cell| cell.set(ZERO));
}

/// Returns the counters for the current thread's measurement window.
#[must_use]
pub fn snapshot() -> StoreMetrics {
    METRICS.with(Cell::get)
}

pub(crate) fn record_connection() {
    update(|metrics| metrics.connections += 1);
}

pub(crate) fn record_read_transaction() {
    update(|metrics| metrics.read_transactions += 1);
}

pub(crate) fn record_write_transaction() {
    update(|metrics| metrics.write_transactions += 1);
}

pub(crate) fn record_query(rows: usize) {
    update(|metrics| {
        metrics.queries += 1;
        metrics.rows += rows as u64;
    });
}

pub(crate) fn record_json_decode() {
    update(|metrics| metrics.json_decodes += 1);
}
