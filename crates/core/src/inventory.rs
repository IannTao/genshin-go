//! Inventory snapshots and typed GOOD records.

#[doc(hidden)]
pub mod archive;
#[doc(hidden)]
pub mod snapshot;
#[doc(hidden)]
pub mod store;

pub use snapshot::{
    ArtifactSnapshot, ArtifactSnapshotEntry, artifact_upgrade_state, exact_initial_substat_count,
};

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

/// Weapon records grouped by equipped character from the newest weapon snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EquippedWeapons {
    /// Equipped weapons keyed by the character key recorded in `location`.
    pub by_character: BTreeMap<String, Vec<EquippedWeapon>>,
}

impl EquippedWeapons {
    /// Returns every weapon equipped by `character_key`.
    #[must_use]
    pub fn for_character(&self, character_key: &str) -> &[EquippedWeapon] {
        self.by_character
            .get(character_key)
            .map_or(&[], Vec::as_slice)
    }
}

/// The newest artifact snapshot projected into the single canonical snapshot
/// entry model for warehouse selection and per-character equipment views.
#[derive(Clone, Debug)]
pub struct ArtifactProjection {
    /// Capture time of the newest artifact-covering snapshot.
    pub captured_at: String,
    /// Stable artifact warehouse entries for preset selection.
    pub warehouse: Vec<ArtifactSnapshotEntry>,
    /// Equipped artifacts keyed by the character key recorded in `location`.
    pub by_character: BTreeMap<String, Vec<ArtifactSnapshotEntry>>,
}

impl ArtifactProjection {
    /// Returns the artifacts equipped by `character_key` in this snapshot.
    #[must_use]
    pub fn for_character(&self, character_key: &str) -> &[ArtifactSnapshotEntry] {
        self.by_character
            .get(character_key)
            .map_or(&[], Vec::as_slice)
    }
}

/// Weapon and artifact projections loaded together from one store read.
#[derive(Clone, Debug)]
pub struct EquipmentProjection {
    /// Newest weapon coverage snapshot, or the weapon payload decode error.
    pub weapons: Result<Option<EquippedWeapons>, String>,
    /// Newest artifact coverage snapshot, or the artifact payload decode error.
    pub artifacts: Result<Option<ArtifactProjection>, String>,
}

impl EquipmentProjection {
    /// Returns the first weapon equipped by `character_key`, swallowing decode errors.
    #[must_use]
    pub fn first_weapon(&self, character_key: &str) -> Option<&EquippedWeapon> {
        self.weapons
            .as_ref()
            .ok()
            .and_then(Option::as_ref)
            .and_then(|weapons| weapons.for_character(character_key).first())
    }
}

/// Loads the newest weapon and artifact snapshots in one read transaction,
/// decoding each category JSON at most once and never reading material rows.
pub fn equipment_projection(db: &LocalDb, uid: &str) -> Result<EquipmentProjection, String> {
    store::equipment_projection(db, uid)
}

/// Loads every artifact from the latest artifact snapshot for preset selection.
pub fn artifact_warehouse(db: &LocalDb, uid: &str) -> Result<Vec<ArtifactSnapshotEntry>, String> {
    store::artifact_warehouse(db, uid)
}

/// Localized artifact slot label delegated to the shared key label source.
pub fn slot_label(slot: &str) -> &str {
    genshin_data::keys::SlotKey::from_key(slot).map_or(slot, |value| value.label())
}

/// Localized artifact stat label delegated to the shared key label source.
pub fn stat_label(key: &str) -> &str {
    genshin_data::keys::StatKey::from_key(key).map_or(key, |value| value.label())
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
    use std::sync::{Arc, Barrier};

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

    #[expect(
        clippy::too_many_lines,
        reason = "one projection test covers multi-snapshot weapons, artifacts and targeted material reads"
    )]
    #[test]
    fn equipment_projection_reads_latest_weapon_and_artifact_snapshots_without_materials()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-equipment-projection", &[UID_A])?;
        let piece = |slot_key: &str, set_key: &str, location: Option<&str>| Artifact {
            set_key: set_key.to_owned(),
            slot_key: slot_key.to_owned(),
            rarity: 5,
            main_stat_key: "hp".to_owned(),
            level: 20,
            substats: Vec::new(),
            unactivated_substats: Vec::new(),
            location: location.map(str::to_owned),
            lock: Some(true),
            extra: BTreeMap::new(),
        };
        let equipped_weapon = |key: &str, location: &str| Weapon {
            key: key.to_owned(),
            level: 90,
            ascension: 6,
            refinement: 1,
            location: Some(location.to_owned()),
            lock: Some(true),
            extra: BTreeMap::new(),
        };
        let original = Inventory {
            weapons: vec![equipped_weapon("DullBlade", "HuTao")],
            artifacts: vec![
                piece("flower", "GladiatorsFinale", Some("HuTao")),
                piece("plume", "GladiatorsFinale", None),
            ],
            materials: BTreeMap::from([("Mora".to_owned(), 100)]),
        };
        save_captured_inventory(&temp, UID_A, &original, 1_760_000_000_000)?;
        let newer_artifacts = Inventory {
            weapons: Vec::new(),
            artifacts: vec![
                piece("flower", "BlizzardStrayer", Some("HuTao")),
                piece("sands", "BlizzardStrayer", Some("HuTao")),
                piece("plume", "NoblesseOblige", None),
            ],
            materials: BTreeMap::new(),
        };
        save_captured_inventory(&temp, UID_A, &newer_artifacts, 1_760_000_001_000)?;
        let newer_weapons = Inventory {
            weapons: vec![equipped_weapon("StaffOfHoma", "HuTao")],
            artifacts: Vec::new(),
            materials: BTreeMap::new(),
        };
        save_captured_inventory(&temp, UID_A, &newer_weapons, 1_760_000_002_000)?;
        let newer_materials = Inventory {
            weapons: Vec::new(),
            artifacts: Vec::new(),
            materials: (0_u32..200)
                .map(|index| (format!("Material{index}"), index + 1))
                .collect(),
        };
        save_captured_inventory(&temp, UID_A, &newer_materials, 1_760_000_003_000)?;

        crate::test_metrics::reset();
        let projection = equipment_projection(&temp, UID_A)?;
        let metrics = crate::test_metrics::snapshot();
        assert_eq!(metrics.connections, 1);
        assert_eq!(metrics.read_transactions, 1);
        assert_eq!(metrics.queries, 2);
        assert_eq!(metrics.rows, 2);
        assert_eq!(metrics.json_decodes, 2);

        let weapons = projection
            .weapons
            .as_ref()
            .map_err(Clone::clone)?
            .as_ref()
            .ok_or("missing weapon projection")?;
        assert_eq!(weapons.for_character("HuTao").len(), 1);
        assert_eq!(weapons.for_character("HuTao")[0].key, "StaffOfHoma");
        assert_eq!(weapons.for_character("Missing").len(), 0);

        let artifacts = projection
            .artifacts
            .as_ref()
            .map_err(Clone::clone)?
            .as_ref()
            .ok_or("missing artifact projection")?;
        assert_eq!(artifacts.for_character("HuTao").len(), 2);
        assert!(
            artifacts
                .for_character("HuTao")
                .iter()
                .all(|artifact| artifact.set_key == "BlizzardStrayer")
        );
        assert_eq!(artifacts.warehouse.len(), 3);
        assert_eq!(
            artifacts
                .warehouse
                .iter()
                .filter(|artifact| artifact.location.is_none())
                .count(),
            1
        );
        assert!(artifacts.captured_at.starts_with("2025-10-09T08:53:21"));
        let warehouse = artifact_warehouse(&temp, UID_A)?;
        assert_eq!(
            warehouse
                .iter()
                .map(|artifact| artifact.instance_guid.as_str())
                .collect::<Vec<_>>(),
            artifacts
                .warehouse
                .iter()
                .map(|artifact| artifact.instance_guid.as_str())
                .collect::<Vec<_>>()
        );

        crate::test_metrics::reset();
        let found = crate::inventory::store::latest_materials_for_keys(
            &temp,
            UID_A,
            &["Material5", "Material199", "Missing"],
        )?
        .ok_or("missing material snapshot")?;
        let metrics = crate::test_metrics::snapshot();
        assert_eq!(found.get("Material5"), Some(&6));
        assert_eq!(found.get("Material199"), Some(&200));
        assert!(!found.contains_key("Missing"));
        assert_eq!(metrics.connections, 1);
        assert_eq!(metrics.rows, 3);
        assert_eq!(metrics.json_decodes, 0);
        Ok(())
    }

    #[test]
    fn diff_snapshots_reads_headers_and_both_snapshots_in_one_read_transaction()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-inventory-diff-single-tx", &[UID_A])?;
        let base = sample_inventory();
        save_captured_inventory(&temp, UID_A, &base, 1_760_000_000_000)?;
        let mut target = sample_inventory();
        target.materials.insert("Primogem".to_owned(), 160);
        save_captured_inventory(&temp, UID_A, &target, 1_760_000_001_000)?;
        let history = list_snapshots(&temp, UID_A)?;
        let target_id = history.first().ok_or("target header")?.id;
        let base_id = history.get(1).ok_or("base header")?.id;

        crate::test_metrics::reset();
        let diff = diff_snapshots(&temp, UID_A, base_id, target_id)?;
        let metrics = crate::test_metrics::snapshot();
        assert_eq!(metrics.connections, 1);
        assert_eq!(metrics.read_transactions, 1);
        assert_eq!(diff.base_id, base_id);
        assert_eq!(diff.target_id, target_id);
        assert_eq!(diff.materials.len(), 1);
        assert_eq!(diff.materials[0].key, "Primogem");
        Ok(())
    }

    #[test]
    fn diff_snapshots_keeps_a_consistent_view_while_writer_appends_snapshots()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-inventory-diff-concurrent", &[UID_A])?;
        let base = sample_inventory();
        save_captured_inventory(&temp, UID_A, &base, 1_760_000_000_000)?;
        let mut target = sample_inventory();
        target.materials.insert("Primogem".to_owned(), 160);
        save_captured_inventory(&temp, UID_A, &target, 1_760_000_001_000)?;
        let history = list_snapshots(&temp, UID_A)?;
        let target_id = history.first().ok_or("target header")?.id;
        let base_id = history.get(1).ok_or("base header")?.id;
        let expected = diff_snapshots(&temp, UID_A, base_id, target_id)?;

        let barrier = Arc::new(Barrier::new(2));
        let writer_db = (*temp).clone();
        let writer_barrier = Arc::clone(&barrier);
        let writer = std::thread::spawn(move || -> Result<(), String> {
            writer_barrier.wait();
            for index in 0..8_u32 {
                let inventory = Inventory {
                    weapons: Vec::new(),
                    artifacts: Vec::new(),
                    materials: BTreeMap::from([("Primogem".to_owned(), 200 + index)]),
                };
                save_captured_inventory(
                    &writer_db,
                    UID_A,
                    &inventory,
                    1_760_000_010_000 + i64::from(index) * 1_000,
                )?;
            }
            Ok(())
        });
        barrier.wait();
        for _ in 0..24 {
            let diff = diff_snapshots(&temp, UID_A, base_id, target_id)?;
            assert_eq!(diff, expected);
        }
        writer
            .join()
            .map_err(|_| "snapshot writer thread panicked")??;
        assert_eq!(list_snapshots(&temp, UID_A)?.len(), 10);
        Ok(())
    }
}
