pub(crate) mod archive;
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

/// Saved inventory snapshot header summary.
#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SnapshotHeader {
    pub(crate) id: i64,
    pub(crate) captured_at: String,
    pub(crate) coverage: u8,
}

/// Saves typed GOOD v3 weapon, artifact, and material records captured from the
/// built-in packet pipeline.
pub(crate) fn save_captured_inventory(
    db: &LocalDb,
    uid: &str,
    inventory: &archive::Inventory,
    received_ms: i64,
) -> Result<(Profile, usize, usize), String> {
    store::save_captured_inventory(db, uid, inventory, received_ms)
}

#[cfg(test)]
pub(crate) fn list_snapshots(db: &LocalDb, uid: &str) -> Result<Vec<SnapshotHeader>, String> {
    Ok(store::list(db, uid)?
        .into_iter()
        .map(|header| SnapshotHeader {
            id: header.id,
            captured_at: header.captured_at,
            coverage: header.coverage,
        })
        .collect())
}

#[cfg(test)]
pub(crate) fn read_snapshot(
    db: &LocalDb,
    uid: &str,
    id: i64,
) -> Result<archive::Inventory, String> {
    store::read(db, uid, id)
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
