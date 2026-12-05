mod archive;
mod store;
mod ui;

use crate::{local_db::LocalDb, profile::Profile};
use nsh_core::prelude::*;
use std::{collections::BTreeMap, rc::Rc};

const WEAPONS: u8 = 1;
const ARTIFACTS: u8 = 2;
const MATERIALS: u8 = 4;
const ALL: u8 = WEAPONS | ARTIFACTS | MATERIALS;

pub(crate) const SCHEMA: &str = store::SCHEMA;

pub(crate) const COVERAGE_SCHEMA: &str = store::COVERAGE_SCHEMA;

pub(crate) struct MaterialSnapshot {
    pub(crate) captured_at: String,
    pub(crate) quantities: BTreeMap<String, u32>,
}

/// Saves GOOD v3 weapon, artifact, and material arrays captured from the
/// built-in packet pipeline.
pub(crate) fn save_captured_inventory(
    db: &LocalDb,
    uid: &str,
    weapons: &serde_json::Value,
    artifacts: &serde_json::Value,
    materials: &serde_json::Value,
    received_ms: i64,
) -> Result<(Profile, usize, usize), String> {
    store::save_captured_inventory(db, uid, weapons, artifacts, materials, received_ms)
}

pub(crate) fn latest_materials(
    db: &LocalDb,
    uid: &str,
) -> Result<Option<MaterialSnapshot>, String> {
    store::latest_materials(db, uid)
}

#[derive(Clone)]
pub(crate) struct InventoryContext {
    pub(crate) db: Result<LocalDb, String>,
    pub(crate) profile: Signal<Profile>,
    pub(crate) revision: Signal<u64>,
    pub(crate) encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    pub(crate) open_library: Rc<dyn Fn(crate::encyclopedia::EntryRef)>,
}

pub(crate) fn section(context: InventoryContext) -> View {
    ui::section(context)
}
