use super::{
    ArtifactEntry, ArtifactSubstat, EquippedArtifact, EquippedArtifacts, MaterialSnapshot,
    archive::{Artifact, CaptureTime, Inventory},
};
use crate::local_db::{ArchiveBucket, DbError, LocalDb, ReadTx, WriteTx};
use rusqlite::params;
use std::{
    collections::{BTreeMap, HashMap},
    fmt::Write as _,
    path::PathBuf,
};

pub(super) const SCHEMA: &str = "
    CREATE TABLE inventory_snapshots (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        captured_at TEXT NOT NULL,
        captured_nanos INTEGER NOT NULL,
        source TEXT NOT NULL,
        good_version INTEGER NOT NULL,
        weapons_json TEXT NOT NULL,
        artifacts_json TEXT NOT NULL,
        UNIQUE (uid, captured_nanos)
    );
    CREATE TABLE material_catalog (good_key TEXT NOT NULL PRIMARY KEY);
    CREATE TABLE inventory_materials (
        snapshot_id INTEGER NOT NULL REFERENCES inventory_snapshots(id) ON DELETE CASCADE,
        good_key TEXT NOT NULL REFERENCES material_catalog(good_key),
        quantity INTEGER NOT NULL CHECK (quantity >= 0),
        PRIMARY KEY (snapshot_id, good_key)
    );";

pub(super) const COVERAGE_SCHEMA: &str =
    "ALTER TABLE inventory_snapshots ADD COLUMN coverage INTEGER NOT NULL DEFAULT 7
         CHECK (coverage BETWEEN 1 AND 7);";

const VERSION: u8 = 3;
const SOURCE: &str = "Genshin-Go";

#[derive(PartialEq, Eq)]
pub(super) struct Header {
    pub id: i64,
    pub captured_at: String,
    pub coverage: u8,
    captured_nanos: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ImportEffect {
    Latest,
    Historical,
    Duplicate,
}

struct Preview {
    uid: String,
    effect: ImportEffect,
    replaced: Vec<Header>,
}

pub(super) fn list(db: &LocalDb, uid: &str) -> Result<Vec<Header>, String> {
    db.read(|tx| headers(tx, uid))
}

pub(super) fn headers(tx: &ReadTx<'_>, uid: &str) -> Result<Vec<Header>, DbError> {
    tx.query_vec(
        "SELECT id, captured_at, captured_nanos, coverage
         FROM inventory_snapshots WHERE uid = ?1 ORDER BY captured_nanos DESC",
        [uid],
        |row| {
            Ok(Header {
                id: row.get(0)?,
                captured_at: row.get(1)?,
                captured_nanos: row.get(2)?,
                coverage: row.get(3)?,
            })
        },
    )
}

pub(super) fn read(db: &LocalDb, uid: &str, id: i64) -> Result<Inventory, String> {
    db.read(|tx| inventory(tx, uid, id))
}

pub(super) fn latest_materials(
    db: &LocalDb,
    uid: &str,
) -> Result<Option<MaterialSnapshot>, String> {
    db.read(|tx| {
        let snapshot = tx.query_optional(
            "SELECT id, captured_at FROM inventory_snapshots
             WHERE uid = ?1 AND (coverage & ?2) <> 0 ORDER BY captured_nanos DESC LIMIT 1",
            params![uid, super::MATERIALS],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        snapshot
            .map(|(id, captured_at)| {
                Ok(MaterialSnapshot {
                    captured_at,
                    quantities: materials(tx, id)?,
                })
            })
            .transpose()
    })
}

/// Loads the artifacts equipped by `character_key` from the latest artifact snapshot.
pub(super) fn equipped_artifacts(
    db: &LocalDb,
    uid: &str,
    character_key: &str,
) -> Result<Option<EquippedArtifacts>, String> {
    db.read(|tx| {
        let Some((captured_at, artifacts)) = latest_artifacts(tx, uid)? else {
            return Ok(None);
        };
        Ok(Some(EquippedArtifacts {
            captured_at,
            artifacts: artifacts
                .into_iter()
                .filter(|artifact| artifact.location.as_deref() == Some(character_key))
                .map(|artifact| EquippedArtifact {
                    instance_guid: artifact.instance_guid,
                    slot_key: artifact.slot_key,
                    set_key: artifact.set_key,
                    rarity: artifact.rarity,
                    level: artifact.level,
                    main_stat_key: artifact.main_stat_key,
                })
                .collect(),
        }))
    })
}

/// Loads every artifact from the latest artifact snapshot for preset selection.
pub(super) fn artifact_warehouse(db: &LocalDb, uid: &str) -> Result<Vec<ArtifactEntry>, String> {
    db.read(|tx| Ok(latest_artifacts(tx, uid)?.map_or_else(Vec::new, |(_, artifacts)| artifacts)))
}

fn latest_artifacts(
    tx: &ReadTx<'_>,
    uid: &str,
) -> Result<Option<(String, Vec<ArtifactEntry>)>, DbError> {
    let Some((id, captured_at)) = tx.query_optional(
        "SELECT id, captured_at FROM inventory_snapshots
         WHERE uid = ?1 AND (coverage & ?2) <> 0 ORDER BY captured_nanos DESC LIMIT 1",
        params![uid, super::ARTIFACTS],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
    )?
    else {
        return Ok(None);
    };
    let json: String = tx.query_row(
        "SELECT artifacts_json FROM inventory_snapshots WHERE id = ?1 AND uid = ?2",
        params![id, uid],
        |row| row.get(0),
    )?;
    let artifacts: Vec<Artifact> = serde_json::from_str(&json)
        .map_err(|error| DbError::from(format!("无法读取已保存的圣遗物快照：{error}")))?;
    Ok(Some((captured_at, artifact_entries(&artifacts))))
}

fn artifact_entries(artifacts: &[Artifact]) -> Vec<ArtifactEntry> {
    let mut occurrences: HashMap<String, usize> = HashMap::new();
    artifacts
        .iter()
        .map(|artifact| {
            let base = artifact_identity(artifact);
            let occurrence = occurrences.entry(base.clone()).or_insert(0);
            let instance_guid = if *occurrence == 0 {
                base
            } else {
                format!("{base}-{occurrence}")
            };
            *occurrence += 1;
            ArtifactEntry {
                instance_guid,
                slot_key: artifact.slot_key.clone(),
                set_key: artifact.set_key.clone(),
                rarity: artifact.rarity,
                level: artifact.level,
                main_stat_key: artifact.main_stat_key.clone(),
                substats: artifact
                    .substats
                    .iter()
                    .map(|stat| ArtifactSubstat {
                        key: stat.key.clone(),
                        value: stat.value,
                    })
                    .collect(),
                location: artifact.location.clone(),
            }
        })
        .collect()
}

/// Hashes the artifact content into a stable identity because GOOD v3 has no instance GUID.
fn artifact_identity(artifact: &Artifact) -> String {
    let mut canonical = format!(
        "{}|{}|{}|{}|{}",
        artifact.set_key,
        artifact.slot_key,
        artifact.rarity,
        artifact.level,
        artifact.main_stat_key
    );
    for stat in artifact
        .substats
        .iter()
        .chain(&artifact.unactivated_substats)
    {
        let _ = write!(canonical, "|{}={}", stat.key, stat.value.to_bits());
    }
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in canonical.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("artifact-{hash:016x}")
}

pub(super) fn inventory(tx: &ReadTx<'_>, uid: &str, id: i64) -> Result<Inventory, DbError> {
    let (weapons, artifacts) = tx.query_row(
        "SELECT weapons_json, artifacts_json FROM inventory_snapshots WHERE uid = ?1 AND id = ?2",
        params![uid, id],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    )?;
    let decode_error = |error| DbError::from(format!("无法读取已保存的背包记录：{error}"));
    Ok(Inventory {
        weapons: serde_json::from_str(&weapons).map_err(decode_error)?,
        artifacts: serde_json::from_str(&artifacts).map_err(decode_error)?,
        materials: materials(tx, id)?,
    })
}

fn materials(tx: &ReadTx<'_>, id: i64) -> Result<BTreeMap<String, u32>, DbError> {
    tx.query_collect(
        "SELECT good_key, quantity FROM inventory_materials WHERE snapshot_id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
}

fn plan(
    tx: &ReadTx<'_>,
    uid: &str,
    inventory: &Inventory,
    captured_at: &CaptureTime,
    coverage: u8,
) -> Result<Preview, DbError> {
    if !tx.uid_exists(uid)? {
        return Err("请先创建 UID 数据空间".into());
    }
    let history = headers(tx, uid)?;
    let effect = if let Some(existing) = history
        .iter()
        .find(|entry| entry.captured_nanos == captured_at.nanos)
    {
        if existing.coverage != coverage || self::inventory(tx, uid, existing.id)? != *inventory {
            return Err("已有采集时间相同但内容不同的快照，请核对采集时间".into());
        }
        ImportEffect::Duplicate
    } else if history
        .iter()
        .take_while(|header| header.captured_nanos > captured_at.nanos)
        .fold(0, |newer, header| newer | header.coverage)
        & coverage
        == coverage
    {
        ImportEffect::Historical
    } else {
        ImportEffect::Latest
    };
    let mut remaining = coverage;
    let replaced = history
        .into_iter()
        .filter(|header| {
            let affected = header.coverage & remaining;
            remaining &= !affected;
            affected != 0
        })
        .collect();
    Ok(Preview {
        uid: uid.to_owned(),
        effect,
        replaced,
    })
}

/// Saves the inventory captured by the built-in packet pipeline for one UID.
///
/// Each save replaces the previous records for the categories present in the
/// batch and keeps a restorable backup. Missing categories keep their last
/// saved snapshot.
pub(super) fn save_captured_inventory(
    db: &LocalDb,
    uid: &str,
    inventory: &Inventory,
    received_ms: i64,
) -> Result<(crate::profile::Profile, usize, usize), String> {
    // A captured item batch only reveals the categories it actually carried.
    // An absent category may simply not have arrived yet, so it keeps its last
    // saved snapshot instead of being cleared by a partial batch.
    let coverage = (if inventory.weapons.is_empty() {
        0
    } else {
        super::WEAPONS
    }) | (if inventory.artifacts.is_empty() {
        0
    } else {
        super::ARTIFACTS
    }) | (if inventory.materials.is_empty() {
        0
    } else {
        super::MATERIALS
    });
    if coverage == 0 {
        return Err("内置抓包未收到可保存的背包记录".into());
    }
    let captured_at = CaptureTime::from_millis(received_ms)?;
    inventory.validate_coverage(coverage)?;
    inventory.ensure_encoded_within_limit(VERSION, SOURCE, uid, &captured_at.original, coverage)?;
    let counts = (inventory.weapons.len(), inventory.artifacts.len());
    db.write(|tx| {
        tx.ensure_uid_space(uid)?;
        let preview = plan(tx, uid, inventory, &captured_at, coverage)?;
        if preview.effect != ImportEffect::Duplicate {
            backup(tx, &preview)
                .map_err(|error| DbError::from(format!("内置抓包同步前备份失败：{error}")))?;
            insert(tx, uid, &captured_at, inventory, coverage)?;
        }
        tx.ensure_active_uid(uid)?;
        let profile = tx.snapshot()?;
        Ok((profile, counts.0, counts.1))
    })
}

pub(super) fn insert(
    tx: &WriteTx<'_>,
    uid: &str,
    captured_at: &CaptureTime,
    inventory: &Inventory,
    coverage: u8,
) -> Result<(), DbError> {
    let encode_error = |error| DbError::from(format!("无法编码背包记录：{error}"));
    let weapons = if coverage & super::WEAPONS != 0 {
        serde_json::to_string(&inventory.weapons).map_err(encode_error)?
    } else {
        "[]".into()
    };
    let artifacts = if coverage & super::ARTIFACTS != 0 {
        serde_json::to_string(&inventory.artifacts).map_err(encode_error)?
    } else {
        "[]".into()
    };
    tx.execute(
        "INSERT INTO inventory_snapshots
             (uid, captured_at, captured_nanos, source, good_version, weapons_json, artifacts_json, coverage)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            uid,
            captured_at.original,
            captured_at.nanos,
            SOURCE,
            VERSION,
            weapons,
            artifacts,
            coverage,
        ],
    )?;
    if coverage & super::MATERIALS != 0 {
        save_materials(tx, tx.last_insert_rowid(), inventory)?;
    }
    Ok(())
}

fn save_materials(tx: &WriteTx<'_>, id: i64, inventory: &Inventory) -> Result<(), DbError> {
    let mut catalog = tx.prepare(
        "INSERT INTO material_catalog (good_key) VALUES (?1) ON CONFLICT(good_key) DO NOTHING",
    )?;
    let mut amount = tx.prepare(
        "INSERT INTO inventory_materials (snapshot_id, good_key, quantity) VALUES (?1, ?2, ?3)",
    )?;
    for (key, quantity) in &inventory.materials {
        catalog.execute([key])?;
        amount.execute(params![id, key, quantity])?;
    }
    Ok(())
}

fn backup(tx: &WriteTx<'_>, preview: &Preview) -> Result<Vec<PathBuf>, String> {
    let uid = &preview.uid;
    if preview.replaced.is_empty() {
        let bytes = serde_json::to_vec(&serde_json::json!({
            "format": "genshin-go-inventory-backup",
            "version": 1,
            "uid": uid,
            "snapshot": null
        }))
        .map_err(|error| format!("无法编码背包备份：{error}"))?;
        return tx
            .write_backup(ArchiveBucket::InventoryBackups, uid, "json", &bytes)
            .map(|path| vec![path])
            .map_err(DbError::into_message);
    }
    let payloads = preview
        .replaced
        .iter()
        .map(|header| {
            inventory(tx, uid, header.id)
                .map_err(DbError::into_message)?
                .encode(VERSION, SOURCE, uid, &header.captured_at, header.coverage)
        })
        .collect::<Result<Vec<_>, String>>()?;
    tx.write_backup_series(ArchiveBucket::InventoryBackups, uid, "json", &payloads)
        .map_err(DbError::into_message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::archive::{Artifact, Substat, Weapon};
    use crate::local_db::TempDb;

    #[test]
    fn captured_materials_and_equipment_share_one_snapshot_with_backups()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::open("genshin-go-inventory-capture")?;
        let first = Inventory {
            weapons: vec![Weapon {
                key: "DullBlade".into(),
                level: 20,
                ascension: 1,
                refinement: 1,
                location: Some(String::new()),
                lock: Some(false),
                extra: BTreeMap::new(),
            }],
            artifacts: vec![Artifact {
                set_key: "DeepwoodMemories".into(),
                slot_key: "flower".into(),
                rarity: 5,
                main_stat_key: "hp".into(),
                level: 20,
                substats: vec![Substat {
                    key: "critRate_".into(),
                    value: 6.6,
                    initial_value: Some(3.1),
                    rolls: vec![3.1, 3.5],
                    extra: BTreeMap::new(),
                }],
                unactivated_substats: vec![Substat {
                    key: "critDMG_".into(),
                    value: 7.0,
                    initial_value: Some(7.0),
                    rolls: vec![7.0],
                    extra: BTreeMap::new(),
                }],
                location: Some(String::new()),
                lock: Some(true),
                extra: BTreeMap::new(),
            }],
            materials: BTreeMap::from([("Mora".into(), 500)]),
        };

        let (profile, weapons_count, artifacts_count) =
            save_captured_inventory(&db, "123456789", &first, 1_760_000_000_000)?;
        assert_eq!(profile.active_uid.as_deref(), Some("123456789"));
        assert_eq!((weapons_count, artifacts_count), (1, 1));

        let latest = latest_materials(&db, "123456789")?.ok_or("missing materials")?;
        assert_eq!(latest.quantities.get("Mora"), Some(&500));
        let history = list(&db, "123456789")?;
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].coverage, super::super::ALL);
        let stored = read(&db, "123456789", history[0].id)?;
        assert_eq!(stored.artifacts, first.artifacts);

        let newer = Inventory {
            weapons: Vec::new(),
            artifacts: Vec::new(),
            materials: BTreeMap::from([("Mora".into(), 900)]),
        };
        let (_, _, _) = save_captured_inventory(&db, "123456789", &newer, 1_760_000_001_000)?;
        let latest = latest_materials(&db, "123456789")?.ok_or("missing latest materials")?;
        assert_eq!(latest.quantities.get("Mora"), Some(&900));
        assert_eq!(list(&db, "123456789")?.len(), 2);
        Ok(())
    }
}
