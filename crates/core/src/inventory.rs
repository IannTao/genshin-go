//! Inventory snapshots and typed GOOD records.

#[doc(hidden)]
pub mod archive;
#[doc(hidden)]
pub mod store;

use crate::local_db::LocalDb;
use crate::model::{Profile, validate_uid};
use std::collections::BTreeMap;
use std::path::Path;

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

/// Summary returned after writing one exported inventory snapshot file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportedSnapshot {
    /// Capture time recorded in the exported file's metadata.
    pub captured_at: String,
    /// Category coverage bitfield written to the file.
    pub coverage: u8,
    /// Number of weapons written.
    pub weapons: usize,
    /// Number of artifacts written.
    pub artifacts: usize,
    /// Number of distinct materials written.
    pub materials: usize,
    /// Encoded file size in bytes.
    pub bytes: usize,
}

/// Writes the latest combined inventory snapshot for `uid` to `destination`
/// using the standard GOOD v3 export encoding, preserving substat roll lists,
/// initial values, unactivated substats, weapons, and materials.
pub fn export_latest_snapshot(
    db: &LocalDb,
    uid: &str,
    destination: &Path,
) -> Result<ExportedSnapshot, String> {
    validate_uid(uid)?;
    store::write_latest_export(db, uid, destination)
}

/// Net quantity change for one material between two snapshots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialDelta {
    /// GOOD material key.
    pub key: String,
    /// Quantity in the base snapshot.
    pub base: u32,
    /// Quantity in the target snapshot.
    pub target: u32,
}

impl MaterialDelta {
    /// Signed target minus base quantity.
    #[must_use]
    pub fn delta(&self) -> i64 {
        i64::from(self.target) - i64::from(self.base)
    }
}

/// One artifact upgraded or otherwise changed between two snapshots.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtifactTransition {
    /// Artifact level in the base snapshot.
    pub old_level: u8,
    /// Artifact level in the target snapshot.
    pub new_level: u8,
    /// Active substat count in the base snapshot.
    pub old_substats: usize,
    /// Active substat count in the target snapshot.
    pub new_substats: usize,
    /// Target snapshot artifact record.
    pub artifact: archive::Artifact,
}

/// Structured read-only difference between two inventory snapshots of one UID.
#[derive(Clone, Debug, PartialEq)]
pub struct SnapshotDiff {
    /// Base snapshot row id.
    pub base_id: i64,
    /// Target snapshot row id.
    pub target_id: i64,
    /// Base snapshot capture timestamp.
    pub base_captured_at: String,
    /// Target snapshot capture timestamp.
    pub target_captured_at: String,
    /// Base snapshot data source.
    pub base_source: String,
    /// Target snapshot data source.
    pub target_source: String,
    /// Base snapshot category coverage bits.
    pub base_coverage: u8,
    /// Target snapshot category coverage bits.
    pub target_coverage: u8,
    /// Material quantity changes, including changed keys only.
    pub materials: Vec<MaterialDelta>,
    /// Weapon instances present in target but not base (by weapon key count).
    pub new_weapons: Vec<archive::Weapon>,
    /// Artifact instances present in target but not base and not matched as upgrades.
    pub new_artifacts: Vec<archive::Artifact>,
    /// Target artifacts that upgraded or changed substats from a base artifact.
    pub upgraded_artifacts: Vec<ArtifactTransition>,
}

/// Compares two saved snapshot ids without writing anything.
pub fn diff_snapshots(
    db: &LocalDb,
    uid: &str,
    base_id: i64,
    target_id: i64,
) -> Result<SnapshotDiff, String> {
    validate_uid(uid)?;
    store::diff_snapshots(db, uid, base_id, target_id)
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
    /// Active substats.
    pub substats: Vec<ArtifactSubstat>,
}

/// One weapon equipped by a character in the latest weapon snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquippedWeapon {
    /// GOOD weapon key.
    pub key: String,
    /// Weapon level.
    pub level: u8,
    /// Ascension phase.
    pub ascension: u8,
    /// Refinement rank from one to five.
    pub refinement: u8,
}

/// Loads the weapon equipped by `character_key` in the latest weapon snapshot.
pub fn equipped_weapons(
    db: &LocalDb,
    uid: &str,
    character_key: &str,
) -> Result<Option<Vec<EquippedWeapon>>, String> {
    let Some((_captured_at, inventory, coverage)) = store::latest_export_inventory(db, uid)? else {
        return Ok(None);
    };
    if coverage & WEAPONS == 0 {
        return Ok(None);
    }
    Ok(Some(
        inventory
            .weapons
            .into_iter()
            .filter(|weapon| weapon.location.as_deref() == Some(character_key))
            .map(|weapon| EquippedWeapon {
                key: weapon.key,
                level: weapon.level,
                ascension: weapon.ascension,
                refinement: weapon.refinement,
            })
            .collect(),
    ))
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

#[cfg(all(test, target_os = "windows"))]
#[expect(
    clippy::expect_used,
    reason = "fixture setup and roundtrip assertions fail fast with their context"
)]
mod tests {
    use super::*;
    use crate::inventory::archive::{Artifact, Inventory, Substat, Weapon};
    use crate::inventory::store::{ImportEffect, import, preview, save_captured_inventory};
    use crate::local_db::TempDb;

    const UID_A: &str = "123456789";
    const UID_B: &str = "987654321";

    fn rolled_substat(key: &str, value: f64, rolls: &[f64]) -> Substat {
        Substat {
            key: key.to_owned(),
            value,
            initial_value: rolls.first().copied(),
            rolls: rolls.to_vec(),
            extra: BTreeMap::new(),
        }
    }

    fn sample_inventory() -> Inventory {
        Inventory {
            weapons: vec![Weapon {
                key: "StaffOfHoma".to_owned(),
                level: 90,
                ascension: 6,
                refinement: 1,
                location: Some("HuTao".to_owned()),
                lock: Some(true),
                extra: BTreeMap::new(),
            }],
            artifacts: vec![Artifact {
                set_key: "CrimsonWitchOfFlames".to_owned(),
                slot_key: "flower".to_owned(),
                rarity: 5,
                main_stat_key: "hp".to_owned(),
                level: 20,
                substats: vec![
                    rolled_substat("critRate_", 15.6, &[3.9, 3.9, 3.9, 3.9]),
                    rolled_substat("critDMG_", 14.0, &[7.0, 7.0]),
                ],
                unactivated_substats: vec![rolled_substat("eleMas", 16.32, &[])],
                location: Some("HuTao".to_owned()),
                lock: Some(false),
                extra: BTreeMap::new(),
            }],
            materials: BTreeMap::from([("Mora".to_owned(), 100), ("HerosWit".to_owned(), 20)]),
        }
    }

    #[test]
    fn snapshot_diff_reports_material_deltas_new_weapons_and_artifact_upgrades()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-inventory-diff", &[UID_A])?;
        let mut base = sample_inventory();
        base.artifacts[0].level = 0;
        base.artifacts[0].substats = vec![rolled_substat("critRate_", 3.9, &[3.9])];
        base.materials = BTreeMap::from([("Mora".to_owned(), 100), ("HerosWit".to_owned(), 20)]);
        save_captured_inventory(&temp, UID_A, &base, 1_759_900_000_000)?;

        let mut target = sample_inventory();
        target.weapons.push(Weapon {
            key: "StaffOfHoma".to_owned(),
            level: 90,
            ascension: 6,
            refinement: 1,
            location: Some("HuTao".to_owned()),
            lock: Some(true),
            extra: BTreeMap::new(),
        });
        target.materials = BTreeMap::from([
            ("Mora".to_owned(), 500),
            ("HerosWit".to_owned(), 15),
            ("Primogem".to_owned(), 10),
        ]);
        target.artifacts.push(Artifact {
            set_key: "GladiatorsFinale".to_owned(),
            slot_key: "plume".to_owned(),
            rarity: 5,
            main_stat_key: "atk".to_owned(),
            level: 0,
            substats: Vec::new(),
            unactivated_substats: Vec::new(),
            location: None,
            lock: Some(false),
            extra: BTreeMap::new(),
        });
        save_captured_inventory(&temp, UID_A, &target, 1_760_000_000_000)?;
        let history = list_snapshots(&temp, UID_A)?;
        let target_id = history.first().ok_or("target header")?.id;
        let base_id = history.get(1).ok_or("base header")?.id;

        let diff = diff_snapshots(&temp, UID_A, base_id, target_id)?;
        assert_eq!(diff.base_id, base_id);
        assert_eq!(diff.target_id, target_id);
        let deltas: BTreeMap<_, _> = diff
            .materials
            .iter()
            .map(|delta| {
                (
                    delta.key.as_str(),
                    (delta.base, delta.target, delta.delta()),
                )
            })
            .collect();
        assert_eq!(deltas.get("Mora"), Some(&(100, 500, 400)));
        assert_eq!(deltas.get("HerosWit"), Some(&(20, 15, -5)));
        assert_eq!(deltas.get("Primogem"), Some(&(0, 10, 10)));
        assert_eq!(diff.new_weapons.len(), 1);
        assert!(
            diff.new_weapons
                .iter()
                .any(|weapon| weapon.key == "StaffOfHoma")
        );
        assert_eq!(diff.upgraded_artifacts.len(), 1);
        assert_eq!(diff.upgraded_artifacts[0].old_level, 0);
        assert_eq!(diff.upgraded_artifacts[0].new_level, 20);
        assert_eq!(diff.new_artifacts.len(), 1);
        assert_eq!(diff.new_artifacts[0].slot_key, "plume");

        let same = diff_snapshots(&temp, UID_A, target_id, target_id)?;
        assert_eq!(same.materials, Vec::new());
        assert_eq!(same.new_weapons, Vec::new());
        assert_eq!(same.new_artifacts, Vec::new());
        assert_eq!(same.upgraded_artifacts, Vec::new());
        assert!(diff_snapshots(&temp, UID_A, base_id, 999_999).is_err());
        assert!(diff_snapshots(&temp, "invalid", base_id, target_id).is_err());
        Ok(())
    }

    #[test]
    fn exported_snapshot_round_trips_rolls_unactivated_substats_and_materials()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-inventory-export", &[UID_A, UID_B])?;
        assert!(
            export_latest_snapshot(&temp, UID_A, &temp.app_data().root().join("none.json"))
                .is_err()
        );
        assert!(
            export_latest_snapshot(&temp, "invalid", &temp.app_data().root().join("x.json"))
                .is_err()
        );

        let original = sample_inventory();
        save_captured_inventory(&temp, UID_A, &original, 1_760_000_000_000)?;
        let destination = temp.app_data().root().join("exported.json");
        let exported = export_latest_snapshot(&temp, UID_A, &destination)?;
        assert_eq!(exported.weapons, 1);
        assert_eq!(exported.artifacts, 1);
        assert_eq!(exported.materials, 2);
        assert_eq!(exported.coverage, ALL);
        assert_eq!(exported.captured_at, "2025-10-09T08:53:20.000Z");
        assert_eq!(
            exported.bytes,
            usize::try_from(std::fs::metadata(&destination)?.len())?
        );

        let archive = archive::Archive::read(&destination)?;
        assert_eq!(archive.version, 3);
        assert_eq!(archive.source, "Genshin-Go");
        assert_eq!(archive.uid.as_deref(), Some(UID_A));
        assert_eq!(
            archive.captured_at.as_deref(),
            Some("2025-10-09T08:53:20.000Z")
        );
        assert_eq!(archive.coverage, ALL);
        assert_eq!(archive.inventory, original);
        let artifact = archive.inventory.artifacts.first().expect("artifact");
        assert_eq!(artifact.substats[0].rolls, [3.9, 3.9, 3.9, 3.9]);
        assert_eq!(artifact.substats[0].initial_value, Some(3.9));
        assert_eq!(artifact.unactivated_substats[0].key, "eleMas");

        let mut for_uid_b = archive;
        for_uid_b.uid = Some(UID_B.to_owned());
        let captured_at =
            archive::CaptureTime::parse(for_uid_b.captured_at.as_deref().expect("captured time"))?;
        let plan = preview(&temp, UID_B, &for_uid_b, &captured_at, ALL)?;
        assert_eq!(plan.effect, ImportEffect::Latest);
        import(&temp, &for_uid_b, &captured_at, &plan)?;
        assert_eq!(
            store::read(&temp, UID_B, store::list(&temp, UID_B)?[0].id)?,
            original
        );

        let blocked = temp.app_data().root().join("blocked-dir");
        std::fs::create_dir_all(&blocked)?;
        assert!(export_latest_snapshot(&temp, UID_A, &blocked).is_err());
        assert!(export_latest_snapshot(&temp, UID_B, &destination).is_ok());
        Ok(())
    }

    #[test]
    fn export_merges_latest_category_snapshots_over_partial_updates()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-inventory-export-merge", &[UID_A])?;
        save_captured_inventory(&temp, UID_A, &sample_inventory(), 1_760_000_000_000)?;
        let materials_only = Inventory {
            weapons: Vec::new(),
            artifacts: Vec::new(),
            materials: BTreeMap::from([("Mora".to_owned(), 500)]),
        };
        save_captured_inventory(&temp, UID_A, &materials_only, 1_760_000_100_000)?;
        let destination = temp.app_data().root().join("merged.json");
        let exported = export_latest_snapshot(&temp, UID_A, &destination)?;
        assert_eq!(exported.coverage, ALL);
        assert_eq!(exported.weapons, 1);
        assert_eq!(exported.artifacts, 1);
        assert_eq!(exported.materials, 1);
        assert_eq!(exported.captured_at, "2025-10-09T08:55:00.000Z");
        let archive = archive::Archive::read(&destination)?;
        assert_eq!(archive.inventory.weapons.len(), 1);
        assert_eq!(archive.inventory.artifacts.len(), 1);
        assert_eq!(archive.inventory.materials.get("Mora"), Some(&500));
        assert_eq!(archive.inventory.materials.get("HerosWit"), None);
        Ok(())
    }
}
