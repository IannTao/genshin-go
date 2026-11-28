pub(crate) mod archive;
mod statistics;
pub(crate) mod store;
mod ui;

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

use crate::profile::Profile;
use nsh_core::prelude::*;
use std::{path::PathBuf, rc::Rc};

#[derive(Clone)]
pub(crate) struct WishesContext {
    pub(crate) database: Result<PathBuf, String>,
    pub(crate) profile: Signal<Profile>,
    pub(crate) revision: Signal<u64>,
    pub(crate) open_profile: Rc<dyn Fn()>,
    pub(crate) is_narrow: Rc<dyn Fn() -> bool>,
}

pub(crate) fn section(context: WishesContext) -> View {
    ui::section(context)
}
