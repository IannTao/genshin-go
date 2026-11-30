mod archive;
pub(crate) mod backup;
mod mihoyo;
mod store;
mod ui;

use crate::{
    launcher::{MaterialSyncRequest, MiyoushePort},
    local_db::LocalDb,
    profile::Profile,
};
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

/// Saves GOOD v3 weapon and artifact arrays captured from the built-in packet pipeline.
pub(crate) fn save_captured_equipment(
    db: &LocalDb,
    uid: &str,
    weapons: &serde_json::Value,
    artifacts: &serde_json::Value,
    received_ms: i64,
) -> Result<(Profile, usize, usize), String> {
    store::save_captured_equipment(db, uid, weapons, artifacts, received_ms)
}

pub(crate) fn latest_materials(
    db: &LocalDb,
    uid: &str,
) -> Result<Option<MaterialSnapshot>, String> {
    store::latest_materials(db, uid)
}

pub(crate) async fn sync_mihoyo_materials(
    request: MaterialSyncRequest,
) -> Result<BTreeMap<String, u32>, String> {
    mihoyo::fetch_materials(request).await
}

pub(crate) fn section(
    miyoushe: Rc<dyn MiyoushePort>,
    db: Result<LocalDb, String>,
    profile: Signal<Profile>,
    revision: Signal<u64>,
) -> View {
    ui::section(miyoushe, db, profile, revision)
}
