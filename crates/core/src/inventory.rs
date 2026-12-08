//! Inventory snapshots and typed GOOD records.

#[doc(hidden)]
pub mod archive;
#[doc(hidden)]
pub mod store;

use crate::local_db::LocalDb;
use crate::model::Profile;
use std::collections::BTreeMap;

/// Coverage bit for captured weapons.
pub const WEAPONS: u8 = 1;
/// Coverage bit for captured artifacts.
pub const ARTIFACTS: u8 = 2;
/// Coverage bit for captured materials.
pub const MATERIALS: u8 = 4;
/// Coverage mask for every captured category.
pub const ALL: u8 = WEAPONS | ARTIFACTS | MATERIALS;

/// Versioned inventory schema.
pub const SCHEMA: &str = crate::schema::INVENTORY;

/// Versioned category coverage schema.
pub const COVERAGE_SCHEMA: &str = crate::schema::INVENTORY_COVERAGE;

/// Captured material quantities for one UID.
pub struct MaterialSnapshot {
    /// Original capture time.
    pub captured_at: String,
    /// GOOD material key quantities.
    pub quantities: BTreeMap<String, u32>,
}

/// Saved inventory snapshot header summary.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, PartialEq, Eq)]
pub struct SnapshotHeader {
    /// Snapshot row id.
    pub id: i64,
    /// Original capture time.
    pub captured_at: String,
    /// Data source that produced the snapshot.
    pub source: String,
    /// GOOD schema version recorded for the snapshot.
    pub version: u8,
    /// Captured category coverage bitfield.
    pub coverage: u8,
}

/// Saves typed GOOD v3 weapon, artifact, and material records captured from the
/// built-in packet pipeline.
pub fn save_captured_inventory(
    db: &LocalDb,
    uid: &str,
    inventory: &archive::Inventory,
    received_ms: i64,
) -> Result<(Profile, usize, usize), String> {
    store::save_captured_inventory(db, uid, inventory, received_ms)
}

/// Lists saved inventory snapshots for focused tests.
#[cfg(any(test, feature = "test-support"))]
pub fn list_snapshots(db: &LocalDb, uid: &str) -> Result<Vec<SnapshotHeader>, String> {
    Ok(store::list(db, uid)?
        .into_iter()
        .map(|header| SnapshotHeader {
            id: header.id,
            captured_at: header.captured_at,
            source: header.source,
            version: header.version,
            coverage: header.coverage,
        })
        .collect())
}

/// Reads one saved inventory snapshot for focused tests.
#[cfg(any(test, feature = "test-support"))]
pub fn read_snapshot(db: &LocalDb, uid: &str, id: i64) -> Result<archive::Inventory, String> {
    store::read(db, uid, id)
}

/// Loads the latest material quantities for one UID.
pub fn latest_materials(db: &LocalDb, uid: &str) -> Result<Option<MaterialSnapshot>, String> {
    store::latest_materials(db, uid)
}

/// One active substat of a stored artifact.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtifactSubstat {
    /// Stat key.
    pub key: String,
    /// Stat value.
    pub value: f64,
}

/// One artifact from the latest artifact snapshot, identified for preset binding.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtifactEntry {
    /// Stable identity derived from the artifact content because GOOD v3 carries no instance GUID.
    pub instance_guid: String,
    /// Artifact slot key.
    pub slot_key: String,
    /// Artifact set key.
    pub set_key: String,
    /// Artifact rarity.
    pub rarity: u8,
    /// Artifact level.
    pub level: u8,
    /// Main stat key.
    pub main_stat_key: String,
    /// Active substats.
    pub substats: Vec<ArtifactSubstat>,
    /// Equipped character key, if any.
    pub location: Option<String>,
}

/// One artifact equipped by a character in the latest artifact snapshot.
pub struct EquippedArtifact {
    /// Stable artifact identity.
    pub instance_guid: String,
    /// Artifact slot key.
    pub slot_key: String,
    /// Artifact set key.
    pub set_key: String,
    /// Artifact rarity.
    pub rarity: u8,
    /// Artifact level.
    pub level: u8,
    /// Main stat key.
    pub main_stat_key: String,
}

/// The five-slot equipment recorded for one character in a captured snapshot.
pub struct EquippedArtifacts {
    /// Original capture time.
    pub captured_at: String,
    /// Equipped artifacts.
    pub artifacts: Vec<EquippedArtifact>,
}

/// Loads the artifacts equipped by one character in the latest snapshot.
pub fn equipped_artifacts(
    db: &LocalDb,
    uid: &str,
    character_key: &str,
) -> Result<Option<EquippedArtifacts>, String> {
    store::equipped_artifacts(db, uid, character_key)
}

/// Loads every artifact from the latest artifact snapshot for preset selection.
pub fn artifact_warehouse(db: &LocalDb, uid: &str) -> Result<Vec<ArtifactEntry>, String> {
    store::artifact_warehouse(db, uid)
}

/// Localized artifact slot label.
pub fn slot_label(slot: &str) -> &str {
    match slot {
        "flower" => "生之花",
        "plume" => "死之羽",
        "sands" => "时之沙",
        "goblet" => "空之杯",
        "circlet" => "理之冠",
        other => other,
    }
}

/// Localized artifact stat label.
pub fn stat_label(key: &str) -> &str {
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
