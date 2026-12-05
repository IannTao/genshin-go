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

/// One active substat of a stored artifact.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ArtifactSubstat {
    pub(crate) key: String,
    pub(crate) value: f64,
}

/// One artifact from the latest artifact snapshot, identified for preset binding.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ArtifactEntry {
    /// Stable identity derived from the artifact content because GOOD v3 carries no instance GUID.
    pub(crate) instance_guid: String,
    pub(crate) slot_key: String,
    pub(crate) set_key: String,
    pub(crate) rarity: u8,
    pub(crate) level: u8,
    pub(crate) main_stat_key: String,
    pub(crate) substats: Vec<ArtifactSubstat>,
    pub(crate) location: Option<String>,
}

/// One artifact equipped by a character in the latest artifact snapshot.
pub(crate) struct EquippedArtifact {
    pub(crate) instance_guid: String,
    pub(crate) slot_key: String,
    pub(crate) set_key: String,
    pub(crate) rarity: u8,
    pub(crate) level: u8,
    pub(crate) main_stat_key: String,
}

/// The five-slot equipment recorded for one character in a captured snapshot.
pub(crate) struct EquippedArtifacts {
    pub(crate) captured_at: String,
    pub(crate) artifacts: Vec<EquippedArtifact>,
}

pub(crate) fn equipped_artifacts(
    db: &LocalDb,
    uid: &str,
    character_key: &str,
) -> Result<Option<EquippedArtifacts>, String> {
    store::equipped_artifacts(db, uid, character_key)
}

/// Loads every artifact from the latest artifact snapshot for preset selection.
pub(crate) fn artifact_warehouse(db: &LocalDb, uid: &str) -> Result<Vec<ArtifactEntry>, String> {
    store::artifact_warehouse(db, uid)
}

pub(crate) fn slot_label(slot: &str) -> &str {
    match slot {
        "flower" => "生之花",
        "plume" => "死之羽",
        "sands" => "时之沙",
        "goblet" => "空之杯",
        "circlet" => "理之冠",
        other => other,
    }
}

pub(crate) fn stat_label(key: &str) -> &str {
    match key {
        "hp" => "生命值",
        "hp_" => "生命值百分比",
        "atk" => "攻击力",
        "atk_" => "攻击力百分比",
        "def" => "防御力",
        "def_" => "防御力百分比",
        "eleMas" => "元素精通",
        "enerRech_" => "元素充能效率",
        "critRate_" => "暴击率",
        "critDMG_" => "暴击伤害",
        "heal_" => "治疗加成",
        "pyro_dmg_" => "火元素伤害加成",
        "electro_dmg_" => "雷元素伤害加成",
        "cryo_dmg_" => "冰元素伤害加成",
        "hydro_dmg_" => "水元素伤害加成",
        "anemo_dmg_" => "风元素伤害加成",
        "geo_dmg_" => "岩元素伤害加成",
        "dendro_dmg_" => "草元素伤害加成",
        "physical_dmg_" => "物理伤害加成",
        other => other,
    }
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
