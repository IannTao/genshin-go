mod archive;
pub(crate) mod backup;
mod mihoyo;
mod store;
mod ui;

use crate::{
    launcher::LauncherEnvironment,
    profile::{Profile, VerifiedAccount},
};
use nsh_core::prelude::*;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
};

const WEAPONS: u8 = 1;
const ARTIFACTS: u8 = 2;
const MATERIALS: u8 = 4;
const ALL: u8 = WEAPONS | ARTIFACTS | MATERIALS;

pub(crate) const SCHEMA: &str = store::SCHEMA;

pub(crate) const COVERAGE_SCHEMA: &str =
    "ALTER TABLE inventory_snapshots ADD COLUMN coverage INTEGER NOT NULL DEFAULT 7
         CHECK (coverage BETWEEN 1 AND 7);";

pub(crate) struct MaterialSnapshot {
    pub(crate) captured_at: String,
    pub(crate) quantities: BTreeMap<String, u32>,
}

pub(crate) fn latest_materials(path: &Path, uid: &str) -> Result<Option<MaterialSnapshot>, String> {
    store::latest_materials(path, uid)
}

pub(crate) async fn sync_mihoyo_materials(
    path: PathBuf,
    account: VerifiedAccount,
) -> Result<BTreeMap<String, u32>, String> {
    mihoyo::fetch_materials(path, account).await
}

pub(crate) fn section(
    environment: Rc<dyn LauncherEnvironment>,
    path: Result<PathBuf, String>,
    profile: Signal<Profile>,
    revision: Signal<u64>,
) -> View {
    ui::section(environment, path, profile, revision)
}
