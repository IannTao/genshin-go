pub(crate) mod archive;
mod statistics;
pub(crate) mod store;
mod ui;

pub(crate) const PROGRESS_MAX_HEIGHT: f32 = 240.0;
pub(crate) const DETAIL_TABLE_MIN_WIDTH: f32 = 720.0;

pub(crate) const SCHEMA: &str = "
    CREATE TABLE wish_records (
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        record_id TEXT NOT NULL,
        drawn_at TEXT NOT NULL,
        record_json TEXT NOT NULL,
        PRIMARY KEY (uid, record_id)
    );
    CREATE INDEX wish_records_by_time
        ON wish_records (uid, drawn_at DESC, length(record_id) DESC, record_id DESC);
";

use crate::{local_db::LocalDb, profile::Profile};
use nsh_core::prelude::*;
use std::rc::Rc;

#[derive(Clone)]
pub(crate) struct WishesContext {
    pub(crate) db: Result<LocalDb, String>,
    pub(crate) profile: Signal<Profile>,
    pub(crate) revision: Signal<u64>,
    pub(crate) open_profile: Rc<dyn Fn()>,
    pub(crate) overview_columns: Rc<dyn Fn() -> u16>,
    pub(crate) encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    pub(crate) open_library: Rc<dyn Fn(crate::encyclopedia::EntryRef)>,
}

pub(crate) fn section(context: WishesContext) -> View {
    ui::section(context)
}
