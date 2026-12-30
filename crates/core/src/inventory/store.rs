use super::{
    ArtifactProjection, ArtifactSnapshotEntry, EquipmentProjection, EquippedWeapon,
    EquippedWeapons, MaterialSnapshot,
    archive::{Archive, Artifact, CaptureTime, Inventory, Weapon},
    snapshot,
};
use crate::local_db::{ArchiveBucket, DbError, LocalDb, ReadTx, WriteTx};
use rusqlite::params;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::PathBuf,
};

pub(crate) use snapshot::artifact_identities;

pub const SCHEMA: &str = crate::schema::INVENTORY;

pub const COVERAGE_SCHEMA: &str = crate::schema::INVENTORY_COVERAGE;

const VERSION: u8 = 3;
const SOURCE: &str = "Genshin-Go";

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static INVENTORY_DECODES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts persisted inventory JSON decodes observed by tests.
#[cfg(any(test, feature = "test-support"))]
pub fn inventory_decode_count() -> usize {
    INVENTORY_DECODES.with(std::cell::Cell::get)
}

/// Resets the test-only inventory JSON decode counter.
#[cfg(any(test, feature = "test-support"))]
pub fn reset_inventory_decode_count() {
    INVENTORY_DECODES.with(|counter| counter.set(0));
}

#[derive(PartialEq, Eq)]
pub struct Header {
    pub id: i64,
    pub captured_at: String,
    pub source: String,
    pub version: u8,
    pub coverage: u8,
    captured_nanos: i64,
}

/// How an imported snapshot relates to the UID's saved history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportEffect {
    /// The snapshot becomes the newest data for its categories.
    Latest,
    /// A newer snapshot already covers every imported category.
    Historical,
    /// The same capture time and content is already saved.
    Duplicate,
}

/// Read-only import plan produced before any write.
#[derive(PartialEq, Eq)]
pub struct Preview {
    /// Target UID.
    pub uid: String,
    /// Effect the snapshot will have on the UID's history.
    pub effect: ImportEffect,
    /// Categories the snapshot writes.
    pub coverage: u8,
    /// Newest existing snapshots for each imported category.
    pub replaced: Vec<Header>,
    last_inserted: Option<i64>,
}

pub fn list(db: &LocalDb, uid: &str) -> Result<Vec<Header>, String> {
    db.read(|tx| headers(tx, uid))
}

pub fn headers(tx: &ReadTx<'_>, uid: &str) -> Result<Vec<Header>, DbError> {
    tx.query_vec(
        "SELECT id, captured_at, source, good_version, captured_nanos, coverage
         FROM inventory_snapshots WHERE uid = ?1 ORDER BY captured_nanos DESC",
        [uid],
        |row| {
            Ok(Header {
                id: row.get(0)?,
                captured_at: row.get(1)?,
                source: row.get(2)?,
                version: row.get(3)?,
                captured_nanos: row.get(4)?,
                coverage: row.get(5)?,
            })
        },
    )
}

pub fn read(db: &LocalDb, uid: &str, id: i64) -> Result<Inventory, String> {
    db.read(|tx| inventory(tx, uid, id))
}

/// Compares two saved snapshots of one UID from headers and rows read in one transaction.
pub fn diff_snapshots(
    db: &LocalDb,
    uid: &str,
    base_id: i64,
    target_id: i64,
) -> Result<super::SnapshotDiff, String> {
    db.read(|tx| {
        let history = headers(tx, uid)?;
        let (base_captured_at, base_source, base_coverage) = history
            .iter()
            .find(|header| header.id == base_id)
            .map(|header| {
                (
                    header.captured_at.clone(),
                    header.source.clone(),
                    header.coverage,
                )
            })
            .ok_or_else(|| DbError::from("未找到基准背包快照"))?;
        let (target_captured_at, target_source, target_coverage) = history
            .iter()
            .find(|header| header.id == target_id)
            .map(|header| {
                (
                    header.captured_at.clone(),
                    header.source.clone(),
                    header.coverage,
                )
            })
            .ok_or_else(|| DbError::from("未找到对比背包快照"))?;
        let base_inventory = inventory(tx, uid, base_id)?;
        let target_inventory = inventory(tx, uid, target_id)?;
        let mut diff = diff_inventories(
            &base_inventory,
            &target_inventory,
            base_coverage,
            target_coverage,
        );
        diff.base_id = base_id;
        diff.target_id = target_id;
        diff.base_captured_at = base_captured_at;
        diff.target_captured_at = target_captured_at;
        diff.base_source = base_source;
        diff.target_source = target_source;
        Ok(diff)
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "one inventory diff pass keeps material, weapon and artifact transition matching together"
)]
fn diff_inventories(
    base: &Inventory,
    target: &Inventory,
    base_coverage: u8,
    target_coverage: u8,
) -> super::SnapshotDiff {
    let material_keys = base
        .materials
        .keys()
        .chain(target.materials.keys())
        .cloned()
        .collect::<BTreeSet<_>>();
    let materials = material_keys
        .into_iter()
        .filter_map(|key| {
            let base_quantity = base.materials.get(&key).copied().unwrap_or(0);
            let target_quantity = target.materials.get(&key).copied().unwrap_or(0);
            (base_quantity != target_quantity).then_some(super::MaterialDelta {
                key,
                base: base_quantity,
                target: target_quantity,
            })
        })
        .collect();

    let mut base_weapon_counts: HashMap<&str, usize> = HashMap::new();
    for weapon in &base.weapons {
        *base_weapon_counts.entry(weapon.key.as_str()).or_insert(0) += 1;
    }
    let new_weapons = target
        .weapons
        .iter()
        .filter(
            |weapon| match base_weapon_counts.get_mut(weapon.key.as_str()) {
                Some(remaining) if *remaining > 0 => {
                    *remaining -= 1;
                    false
                }
                _ => true,
            },
        )
        .cloned()
        .collect();

    let base_identities = artifact_identities(&base.artifacts);
    let target_identities = artifact_identities(&target.artifacts);
    let target_identity_set: HashSet<&str> = target_identities.iter().map(String::as_str).collect();
    let mut base_used = vec![false; base.artifacts.len()];
    for (index, identity) in base_identities.iter().enumerate() {
        if target_identity_set.contains(identity.as_str()) {
            base_used[index] = true;
        }
    }
    let base_identity_set: HashSet<&str> = base_identities.iter().map(String::as_str).collect();
    let mut new_artifacts = Vec::new();
    let mut upgraded_artifacts = Vec::new();
    for (target_index, identity) in target_identities.iter().enumerate() {
        if base_identity_set.contains(identity.as_str()) {
            continue;
        }
        let Some(target_artifact) = target.artifacts.get(target_index) else {
            continue;
        };
        let mut best: Option<usize> = None;
        for (base_index, base_artifact) in base.artifacts.iter().enumerate() {
            if base_used[base_index] || !artifact_lineage_matches(base_artifact, target_artifact) {
                continue;
            }
            if base_artifact.level > target_artifact.level {
                continue;
            }
            if !artifact_is_upgrade_of(base_artifact, target_artifact) {
                continue;
            }
            let replace = best.is_none_or(|current| {
                base.artifacts
                    .get(current)
                    .is_none_or(|artifact| artifact.level < base_artifact.level)
            });
            if replace {
                best = Some(base_index);
            }
        }
        if let Some(base_index) = best {
            base_used[base_index] = true;
            if let Some(base_artifact) = base.artifacts.get(base_index) {
                upgraded_artifacts.push(super::ArtifactTransition {
                    old_level: base_artifact.level,
                    new_level: target_artifact.level,
                    old_substats: base_artifact.substats.len(),
                    new_substats: target_artifact.substats.len(),
                    artifact: target_artifact.clone(),
                });
            }
        } else {
            new_artifacts.push(target_artifact.clone());
        }
    }

    super::SnapshotDiff {
        base_id: 0,
        target_id: 0,
        base_captured_at: String::new(),
        target_captured_at: String::new(),
        base_source: String::new(),
        target_source: String::new(),
        base_coverage,
        target_coverage,
        materials,
        new_weapons,
        new_artifacts,
        upgraded_artifacts,
    }
}

fn artifact_lineage_matches(base: &Artifact, target: &Artifact) -> bool {
    base.set_key == target.set_key
        && base.slot_key == target.slot_key
        && base.rarity == target.rarity
        && base.main_stat_key == target.main_stat_key
}

fn artifact_is_upgrade_of(base: &Artifact, target: &Artifact) -> bool {
    let target_keys: HashSet<&str> = target
        .substats
        .iter()
        .chain(&target.unactivated_substats)
        .map(|stat| stat.key.as_str())
        .collect();
    let base_keys_kept = base
        .substats
        .iter()
        .chain(&base.unactivated_substats)
        .all(|stat| target_keys.contains(stat.key.as_str()));
    if !base_keys_kept {
        return false;
    }
    target.level > base.level
        || target.substats.len() > base.substats.len()
        || target.unactivated_substats.len() > base.unactivated_substats.len()
        || target.substats != base.substats
        || target.unactivated_substats != base.unactivated_substats
}

pub fn latest_materials(db: &LocalDb, uid: &str) -> Result<Option<MaterialSnapshot>, String> {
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

/// Reads only the requested GOOD material quantities from the newest material snapshot.
pub fn latest_materials_for_keys(
    db: &LocalDb,
    uid: &str,
    keys: &[&str],
) -> Result<Option<BTreeMap<String, u32>>, String> {
    db.read(|tx| {
        let Some(id) = tx.query_optional(
            "SELECT id FROM inventory_snapshots
             WHERE uid = ?1 AND (coverage & ?2) <> 0 ORDER BY captured_nanos DESC LIMIT 1",
            params![uid, super::MATERIALS],
            |row| row.get::<_, i64>(0),
        )?
        else {
            return Ok(None);
        };
        let mut found = BTreeMap::new();
        for key in keys {
            if let Some(quantity) = tx.query_optional(
                "SELECT quantity FROM inventory_materials WHERE snapshot_id = ?1 AND good_key = ?2",
                params![id, key],
                |row| row.get::<_, u32>(0),
            )? {
                found.insert((*key).to_owned(), quantity);
            }
        }
        Ok(Some(found))
    })
}

/// Loads the newest available weapons, artifacts, and materials for one UID,
/// merging category snapshots so later partial imports do not hide earlier
/// data. Returns `None` when the UID has no saved snapshot yet.
pub fn latest_export_inventory(
    db: &LocalDb,
    uid: &str,
) -> Result<Option<(String, Inventory, u8)>, String> {
    db.read(|tx| {
        let history = headers(tx, uid)?;
        let Some(newest) = history.first() else {
            return Ok(None);
        };
        let mut loaded: HashMap<i64, Inventory> = HashMap::new();
        let mut coverage = 0_u8;
        let mut weapons = Vec::new();
        let mut artifacts = Vec::new();
        let mut material_counts = BTreeMap::new();
        for bit in [super::WEAPONS, super::ARTIFACTS, super::MATERIALS] {
            let Some(header) = history.iter().find(|header| header.coverage & bit != 0) else {
                continue;
            };
            coverage |= bit;
            if let std::collections::hash_map::Entry::Vacant(entry) = loaded.entry(header.id) {
                entry.insert(inventory(tx, uid, header.id)?);
            }
            let Some(source) = loaded.get(&header.id) else {
                continue;
            };
            match bit {
                super::WEAPONS => weapons.clone_from(&source.weapons),
                super::ARTIFACTS => artifacts.clone_from(&source.artifacts),
                super::MATERIALS => material_counts.clone_from(&source.materials),
                _ => {}
            }
        }
        let merged = Inventory {
            weapons,
            artifacts,
            materials: material_counts,
        };
        merged.validate_coverage(coverage).map_err(DbError::from)?;
        Ok(Some((newest.captured_at.clone(), merged, coverage)))
    })
}

/// Encodes the latest combined inventory as a standard GOOD snapshot file and
/// writes it to `destination`.
pub fn write_latest_export(
    db: &LocalDb,
    uid: &str,
    destination: &std::path::Path,
) -> Result<super::ExportedSnapshot, String> {
    let Some((captured_at, inventory, coverage)) = latest_export_inventory(db, uid)? else {
        return Err("当前游戏 UID 暂无背包快照".into());
    };
    let bytes = inventory.encode(VERSION, SOURCE, uid, &captured_at, coverage)?;
    std::fs::write(destination, &bytes)
        .map_err(|error| format!("无法写入背包快照文件：{}", crate::player_error::io(&error)))?;
    Ok(super::ExportedSnapshot {
        captured_at,
        coverage,
        weapons: inventory.weapons.len(),
        artifacts: inventory.artifacts.len(),
        materials: inventory.materials.len(),
        bytes: bytes.len(),
    })
}

/// Loads the newest weapon and artifact snapshots together in one read transaction.
pub fn equipment_projection(db: &LocalDb, uid: &str) -> Result<EquipmentProjection, String> {
    db.read(|tx| {
        let weapon_json = tx.query_optional(
            "SELECT weapons_json FROM inventory_snapshots
             WHERE uid = ?1 AND (coverage & ?2) <> 0 ORDER BY captured_nanos DESC LIMIT 1",
            params![uid, super::WEAPONS],
            |row| row.get::<_, String>(0),
        )?;
        let weapons = weapon_json.map_or(Ok(None), |json| match decode_inventory_weapons(&json) {
            Ok(weapons) => Ok(Some(group_weapons(&weapons))),
            Err(error) => Err(error),
        });
        let artifacts = match snapshot::latest(tx, uid) {
            Ok(snapshot) => Ok(snapshot
                .map(|snapshot| project_artifacts(snapshot.captured_at, snapshot.artifacts))),
            Err(DbError::Message(error)) => Err(error),
            Err(error) => return Err(error),
        };
        Ok(EquipmentProjection { weapons, artifacts })
    })
}

/// Loads every artifact from the latest artifact snapshot for preset selection.
pub fn artifact_warehouse(db: &LocalDb, uid: &str) -> Result<Vec<ArtifactSnapshotEntry>, String> {
    db.read(
        |tx| Ok(snapshot::latest(tx, uid)?.map_or_else(Vec::new, |snapshot| snapshot.artifacts)),
    )
}

/// Counts persisted weapon records for one snapshot without decoding the JSON payload.
pub fn snapshot_weapon_count(tx: &ReadTx<'_>, uid: &str, id: i64) -> Result<usize, DbError> {
    let count: i64 = tx.query_row(
        "SELECT json_array_length(weapons_json)
         FROM inventory_snapshots
         WHERE uid = ?1 AND id = ?2",
        params![uid, id],
        |row| row.get(0),
    )?;
    Ok(usize::try_from(count).unwrap_or(0))
}

/// Counts persisted artifacts and 4/3-star totals through the canonical snapshot decoder.
pub fn snapshot_artifact_counts(
    tx: &ReadTx<'_>,
    uid: &str,
    id: i64,
) -> Result<(usize, usize, usize), DbError> {
    let snapshot = snapshot::require_snapshot(tx, uid, id)?;
    let four_star = snapshot
        .artifacts
        .iter()
        .filter(|artifact| artifact.rarity == 4)
        .count();
    let three_star = snapshot
        .artifacts
        .iter()
        .filter(|artifact| artifact.rarity == 3)
        .count();
    Ok((snapshot.artifacts.len(), four_star, three_star))
}

/// Reads one material quantity for a snapshot row.
pub fn snapshot_material(
    tx: &ReadTx<'_>,
    snapshot_id: i64,
    good_key: &str,
) -> Result<Option<u32>, DbError> {
    let value = tx.query_optional(
        "SELECT quantity FROM inventory_materials WHERE snapshot_id = ?1 AND good_key = ?2",
        params![snapshot_id, good_key],
        |row| row.get::<_, i64>(0),
    )?;
    Ok(value.and_then(|quantity| u32::try_from(quantity).ok()))
}

/// Counts saved inventory snapshots per UID in one grouped read.
pub fn snapshot_counts_by_uid(tx: &ReadTx<'_>) -> Result<BTreeMap<String, usize>, DbError> {
    let rows: Vec<(String, i64)> = tx.query_vec(
        "SELECT uid, COUNT(*) FROM inventory_snapshots GROUP BY uid",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(rows
        .into_iter()
        .map(|(uid, count)| (uid, usize::try_from(count).unwrap_or(0)))
        .collect())
}

fn decode_inventory_weapons(json: &str) -> Result<Vec<Weapon>, String> {
    crate::test_metrics::record_json_decode();
    serde_json::from_str(json).map_err(|error| {
        format!(
            "无法读取已保存的背包记录：{}",
            crate::player_error::json(&error)
        )
    })
}

fn equipped_weapon(weapon: Weapon) -> EquippedWeapon {
    EquippedWeapon {
        key: weapon.key,
        level: weapon.level,
        ascension: weapon.ascension,
        refinement: weapon.refinement,
    }
}

fn group_weapons(weapons: &[Weapon]) -> EquippedWeapons {
    let mut by_character: BTreeMap<String, Vec<EquippedWeapon>> = BTreeMap::new();
    for weapon in weapons {
        if let Some(location) = weapon.location.as_deref() {
            by_character
                .entry(location.to_owned())
                .or_default()
                .push(equipped_weapon(weapon.clone()));
        }
    }
    EquippedWeapons { by_character }
}

fn project_artifacts(
    captured_at: String,
    artifacts: Vec<ArtifactSnapshotEntry>,
) -> ArtifactProjection {
    let mut by_character: BTreeMap<String, Vec<ArtifactSnapshotEntry>> = BTreeMap::new();
    for artifact in &artifacts {
        if let Some(location) = artifact.location.as_deref() {
            by_character
                .entry(location.to_owned())
                .or_default()
                .push(artifact.clone());
        }
    }
    ArtifactProjection {
        captured_at,
        warehouse: artifacts,
        by_character,
    }
}

pub fn inventory(tx: &ReadTx<'_>, uid: &str, id: i64) -> Result<Inventory, DbError> {
    #[cfg(any(test, feature = "test-support"))]
    INVENTORY_DECODES.with(|counter| counter.set(counter.get() + 1));
    let (weapons, artifacts) = tx.query_row(
        "SELECT weapons_json, artifacts_json FROM inventory_snapshots WHERE uid = ?1 AND id = ?2",
        params![uid, id],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    )?;
    let weapons = decode_inventory_weapons(&weapons).map_err(DbError::from)?;
    let artifacts = snapshot::decode_artifacts_json(&artifacts)
        .map_err(DbError::from)?
        .into_iter()
        .map(ArtifactSnapshotEntry::into_artifact)
        .collect();
    Ok(Inventory {
        weapons,
        artifacts,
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
    archive: &Archive,
    captured_at: &CaptureTime,
    coverage: u8,
) -> Result<Preview, DbError> {
    if archive
        .uid
        .as_deref()
        .is_some_and(|declared| declared != uid)
    {
        return Err("请使用文件声明的游戏 UID".into());
    }
    if !tx.uid_exists(uid)? {
        return Err("请先创建导入目标的游戏 UID".into());
    }
    let history = headers(tx, uid)?;
    let last_inserted = history.iter().map(|header| header.id).max();
    let effect = if let Some(existing) = history
        .iter()
        .find(|entry| entry.captured_nanos == captured_at.nanos)
    {
        if existing.coverage != coverage || inventory(tx, uid, existing.id)? != archive.inventory {
            return Err("已有采集时间相同但内容不同的快照，请核对原始采集时间".into());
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
        coverage,
        replaced,
        last_inserted,
    })
}

/// Plans an import without writing anything.
pub fn preview(
    db: &LocalDb,
    uid: &str,
    archive: &Archive,
    captured_at: &CaptureTime,
    coverage: u8,
) -> Result<Preview, String> {
    db.read(|tx| plan(tx, uid, archive, captured_at, coverage))
}

/// Backs up the replaced snapshots and then writes the imported snapshot.
pub fn import(
    db: &LocalDb,
    archive: &Archive,
    captured_at: &CaptureTime,
    preview: &Preview,
) -> Result<Vec<PathBuf>, String> {
    db.write(|tx| {
        let actual = plan(tx, &preview.uid, archive, captured_at, preview.coverage)?;
        if &actual != preview {
            return Err(DbError::from("背包快照已变化，请重新预览"));
        }
        commit_snapshot(tx, archive, captured_at, &actual, "导入前备份失败")
    })
}

/// Saves the inventory captured by the built-in packet pipeline for one UID.
///
/// Each save replaces the previous records for the categories present in the
/// batch and keeps a restorable backup. Missing categories keep their last
/// saved snapshot.
pub fn save_captured_inventory(
    db: &LocalDb,
    uid: &str,
    inventory: &Inventory,
    received_ms: i64,
) -> Result<(crate::model::Profile, usize, usize), String> {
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
    let archive = Archive {
        version: VERSION,
        source: SOURCE.to_owned(),
        uid: Some(uid.to_owned()),
        captured_at: Some(captured_at.original.clone()),
        inventory: inventory.clone(),
        coverage,
        omitted_categories: Vec::new(),
    };
    db.write(|tx| {
        tx.ensure_uid_space(uid)?;
        let preview = plan(tx, uid, &archive, &captured_at, coverage)?;
        if preview.effect != ImportEffect::Duplicate {
            commit_snapshot(
                tx,
                &archive,
                &captured_at,
                &preview,
                "内置抓包同步前备份失败",
            )?;
        }
        tx.ensure_active_uid(uid)?;
        let profile = tx.snapshot()?;
        Ok((profile, counts.0, counts.1))
    })
}

/// Saves a materials-only snapshot produced by the `MiYouShe` calculator.
///
/// The saved account revision is checked again under the write transaction so a
/// stale authorization cannot write materials for a different account.
pub fn save_synced_materials(
    db: &LocalDb,
    account: &crate::model::VerifiedAccount,
    captured_at: &CaptureTime,
    source: &str,
    materials: BTreeMap<String, u32>,
) -> Result<(ImportEffect, Vec<PathBuf>), String> {
    if materials.is_empty() {
        return Err("米游社未返回有效的培养材料数量".into());
    }
    let inventory = Inventory {
        weapons: Vec::new(),
        artifacts: Vec::new(),
        materials,
    };
    inventory.validate()?;
    let archive = Archive {
        version: VERSION,
        source: source.to_owned(),
        uid: Some(account.uid.clone()),
        captured_at: Some(captured_at.original.clone()),
        inventory,
        coverage: super::MATERIALS,
        omitted_categories: Vec::new(),
    };
    db.write(|tx| {
        if !tx.is_current_authorization(account)? {
            return Err(DbError::from(
                "米游社授权已变化或移除，本次材料同步结果未写入",
            ));
        }
        let actual = plan(tx, &account.uid, &archive, captured_at, super::MATERIALS)?;
        let backups = commit_snapshot(tx, &archive, captured_at, &actual, "同步前备份失败")?;
        Ok((actual.effect, backups))
    })
}

fn commit_snapshot(
    tx: &WriteTx<'_>,
    archive: &Archive,
    captured_at: &CaptureTime,
    actual: &Preview,
    backup_error_prefix: &str,
) -> Result<Vec<PathBuf>, DbError> {
    if actual.effect == ImportEffect::Duplicate {
        return Err("这份背包快照已保存".into());
    }
    archive.inventory.ensure_encoded_within_limit(
        archive.version,
        &archive.source,
        &actual.uid,
        &captured_at.original,
        actual.coverage,
    )?;
    let backups = backup(tx, actual)
        .map_err(|error| DbError::from(format!("{backup_error_prefix}：{error}")))?;
    insert(
        tx,
        &actual.uid,
        captured_at,
        archive.version,
        &archive.source,
        &archive.inventory,
        actual.coverage,
    )?;
    Ok(backups)
}

pub fn insert(
    tx: &WriteTx<'_>,
    uid: &str,
    captured_at: &CaptureTime,
    version: u8,
    source: &str,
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
            source,
            version,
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
                .encode(
                    header.version,
                    &header.source,
                    uid,
                    &header.captured_at,
                    header.coverage,
                )
        })
        .collect::<Result<Vec<_>, String>>()?;
    tx.write_backup_series(ArchiveBucket::InventoryBackups, uid, "json", &payloads)
        .map_err(DbError::into_message)
}

/// Seeds one built-in-capture weapon snapshot for the isolated fixture.
///
/// Only available with the `fixture` feature; production builds never expose
/// this test helper.
#[cfg(all(feature = "fixture", target_os = "windows"))]
impl LocalDb {
    pub fn seed_weapon_snapshot_for_tests(
        &self,
        uid: &str,
        captured_at: &str,
        captured_nanos: i64,
        weapons_json: &str,
    ) -> Result<(), String> {
        self.write(|tx| {
            tx.ensure_uid_space(uid)?;
            tx.execute(
                "INSERT INTO inventory_snapshots
                     (uid, captured_at, captured_nanos, source, good_version, weapons_json, artifacts_json, coverage)
                     VALUES (?1, ?2, ?3, 'Genshin-Go', 3, ?4, '[]', 1)",
                rusqlite::params![uid, captured_at, captured_nanos, weapons_json],
            )?;
            Ok(())
        })
    }

    /// Seeds one built-in-capture material snapshot for the isolated fixture.
    ///
    /// Only available with the `fixture` feature; production builds never expose
    /// this test helper.
    pub fn seed_material_snapshot_for_tests(
        &self,
        uid: &str,
        captured_at: &str,
        captured_nanos: i64,
        materials: &[(&str, u32)],
    ) -> Result<(), String> {
        self.write(|tx| {
            tx.ensure_uid_space(uid)?;
            tx.execute(
                "INSERT INTO inventory_snapshots
                     (uid, captured_at, captured_nanos, source, good_version, weapons_json, artifacts_json, coverage)
                     VALUES (?1, ?2, ?3, 'Genshin-Go', 3, '[]', '[]', 4)",
                rusqlite::params![uid, captured_at, captured_nanos],
            )?;
            let id = tx.last_insert_rowid();
            let mut catalog = tx.prepare(
                "INSERT INTO material_catalog (good_key) VALUES (?1) ON CONFLICT(good_key) DO NOTHING",
            )?;
            let mut amount = tx.prepare(
                "INSERT INTO inventory_materials (snapshot_id, good_key, quantity) VALUES (?1, ?2, ?3)",
            )?;
            for (key, quantity) in materials {
                catalog.execute([key])?;
                amount.execute(rusqlite::params![id, key, quantity])?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "fixture setup and assertions fail fast with their context"
)]
mod tests {
    use super::*;
    use crate::inventory::archive::{Artifact, Substat, Weapon};
    use crate::local_db::TempDb;

    #[test]
    fn snapshot_stat_read_sees_rarities_counts_and_materials_through_canonical_model()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::with_uids("genshin-go-inventory-stat-read", &["123456789"])?;
        let inventory = Inventory {
            weapons: Vec::new(),
            artifacts: vec![
                Artifact {
                    set_key: "GladiatorsFinale".into(),
                    slot_key: "flower".into(),
                    rarity: 5,
                    main_stat_key: "hp".into(),
                    level: 20,
                    substats: Vec::new(),
                    unactivated_substats: Vec::new(),
                    location: None,
                    lock: None,
                    extra: BTreeMap::new(),
                },
                Artifact {
                    set_key: "Instructor".into(),
                    slot_key: "plume".into(),
                    rarity: 4,
                    main_stat_key: "atk".into(),
                    level: 8,
                    substats: Vec::new(),
                    unactivated_substats: Vec::new(),
                    location: None,
                    lock: None,
                    extra: BTreeMap::new(),
                },
                Artifact {
                    set_key: "Adventurer".into(),
                    slot_key: "sands".into(),
                    rarity: 3,
                    main_stat_key: "hp_".into(),
                    level: 0,
                    substats: Vec::new(),
                    unactivated_substats: Vec::new(),
                    location: None,
                    lock: None,
                    extra: BTreeMap::new(),
                },
            ],
            materials: BTreeMap::from([("Primogem".into(), 160), ("Mora".into(), 900)]),
        };
        save_captured_inventory(&db, "123456789", &inventory, 1_760_000_000_000)?;
        let history = list(&db, "123456789")?;
        let id = history.first().ok_or("missing snapshot")?.id;

        let (counts, latest_rarities, primogem, mora, by_uid, weapon_count) = db.read(|tx| {
            let counts = snapshot_artifact_counts(tx, "123456789", id)?;
            let latest = snapshot::latest(tx, "123456789")?.ok_or("missing canonical snapshot")?;
            let rarities: Vec<u8> = latest
                .artifacts
                .iter()
                .map(|artifact| artifact.rarity)
                .collect();
            Ok::<_, DbError>((
                counts,
                rarities,
                snapshot_material(tx, id, "Primogem")?,
                snapshot_material(tx, id, "Mora")?,
                snapshot_counts_by_uid(tx)?,
                snapshot_weapon_count(tx, "123456789", id)?,
            ))
        })?;
        assert_eq!(counts, (3, 1, 1));
        assert_eq!(latest_rarities, [5, 4, 3]);
        assert_eq!((primogem, mora), (Some(160), Some(900)));
        assert_eq!(by_uid.get("123456789"), Some(&1));
        assert_eq!(weapon_count, 0);
        Ok(())
    }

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

    #[test]
    fn decode_counter_is_isolated_per_thread() -> Result<(), Box<dyn std::error::Error>> {
        use std::sync::{Arc, Barrier};

        let db = TempDb::open("genshin-go-inventory-decode-counter")?;
        let captured = Inventory {
            weapons: Vec::new(),
            artifacts: Vec::new(),
            materials: BTreeMap::from([("Mora".into(), 7)]),
        };
        save_captured_inventory(&db, "123456789", &captured, 1_760_000_000_000)?;
        let id = list(&db, "123456789")?
            .first()
            .ok_or("missing seeded snapshot")?
            .id;
        reset_inventory_decode_count();

        let read_done = Arc::new(Barrier::new(2));
        let main_checked = Arc::new(Barrier::new(2));
        let worker_db = (*db).clone();
        let worker_read_done = Arc::clone(&read_done);
        let worker_main_checked = Arc::clone(&main_checked);
        let worker = std::thread::spawn(move || -> Result<usize, String> {
            reset_inventory_decode_count();
            let _ = read(&worker_db, "123456789", id)?;
            let count = inventory_decode_count();
            worker_read_done.wait();
            worker_main_checked.wait();
            Ok(count)
        });

        read_done.wait();
        assert_eq!(
            inventory_decode_count(),
            0,
            "another thread's inventory decode must not pollute this thread's counter"
        );
        let _ = read(&db, "123456789", id)?;
        assert_eq!(inventory_decode_count(), 1);
        main_checked.wait();
        let worker_count = worker
            .join()
            .map_err(|_| "decode counter worker panicked")??;
        assert_eq!(worker_count, 1);
        Ok(())
    }

    fn imported_archive(
        uid: &str,
        captured_at: &str,
        coverage: u8,
        inventory: Inventory,
    ) -> (Archive, CaptureTime) {
        let captured_at = CaptureTime::parse(captured_at).expect("valid capture time");
        (
            Archive {
                version: 3,
                source: "Test-Export".into(),
                uid: Some(uid.into()),
                captured_at: Some(captured_at.original.clone()),
                inventory,
                coverage,
                omitted_categories: Vec::new(),
            },
            captured_at,
        )
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one seeded import proves backup, per-category retention, UID isolation, and explicit empty snapshots"
    )]
    fn good_material_import_backs_up_and_keeps_equipment_per_category()
    -> Result<(), Box<dyn std::error::Error>> {
        const UID_A: &str = "123456789";
        const UID_B: &str = "123456790";
        let db = TempDb::open("genshin-go-inventory-import")?;
        let captured = Inventory {
            weapons: vec![Weapon {
                key: "DullBlade".into(),
                level: 20,
                ascension: 1,
                refinement: 1,
                location: None,
                lock: None,
                extra: BTreeMap::new(),
            }],
            artifacts: vec![Artifact {
                set_key: "GladiatorsFinale".into(),
                slot_key: "flower".into(),
                rarity: 5,
                main_stat_key: "hp".into(),
                level: 20,
                substats: Vec::new(),
                unactivated_substats: Vec::new(),
                location: None,
                lock: None,
                extra: BTreeMap::new(),
            }],
            materials: BTreeMap::from([("Mora".into(), 100)]),
        };
        save_captured_inventory(&db, UID_A, &captured, 1_760_000_000_000)?;

        let materials = Inventory {
            weapons: Vec::new(),
            artifacts: Vec::new(),
            materials: BTreeMap::from([("Mora".into(), 500), ("Wolfhook".into(), 12)]),
        };
        let (archive, captured_at) = imported_archive(
            UID_A,
            "2026-10-09T08:00:00+08:00",
            super::super::MATERIALS,
            materials,
        );
        let plan = preview(&db, UID_A, &archive, &captured_at, super::super::MATERIALS)?;
        assert_eq!(plan.effect, ImportEffect::Latest);
        assert_eq!(plan.replaced.len(), 1);
        let backups = import(&db, &archive, &captured_at, &plan)?;
        assert_eq!(backups.len(), 1);
        assert!(
            backups[0].is_file(),
            "backup must exist before the overwrite"
        );
        assert_eq!(
            latest_materials(&db, UID_A)?
                .expect("latest")
                .quantities
                .get("Mora"),
            Some(&500)
        );
        assert_eq!(artifact_warehouse(&db, UID_A)?.len(), 1);
        assert_eq!(list(&db, UID_A)?.len(), 2);
        assert_eq!(list(&db, UID_A)?[0].source, "Test-Export");
        assert_eq!(list(&db, UID_A)?[0].version, 3);
        assert!(latest_materials(&db, UID_B)?.is_none());
        assert_eq!(artifact_warehouse(&db, UID_B)?.len(), 0);

        let other_uid = imported_archive(
            UID_A,
            "2026-10-10T08:00:00+08:00",
            super::super::MATERIALS,
            Inventory {
                weapons: Vec::new(),
                artifacts: Vec::new(),
                materials: BTreeMap::from([("Mora".into(), 1)]),
            },
        );
        assert!(
            preview(
                &db,
                UID_B,
                &other_uid.0,
                &other_uid.1,
                super::super::MATERIALS
            )
            .is_err()
        );
        assert!(list(&db, UID_B)?.is_empty());

        let empty = imported_archive(
            UID_A,
            "2026-10-11T08:00:00+08:00",
            super::super::MATERIALS,
            Inventory {
                weapons: Vec::new(),
                artifacts: Vec::new(),
                materials: BTreeMap::new(),
            },
        );
        let plan = preview(&db, UID_A, &empty.0, &empty.1, super::super::MATERIALS)?;
        import(&db, &empty.0, &empty.1, &plan)?;
        assert!(
            latest_materials(&db, UID_A)?
                .expect("explicit empty snapshot")
                .quantities
                .is_empty()
        );
        assert_eq!(artifact_warehouse(&db, UID_A)?.len(), 1);
        Ok(())
    }

    #[test]
    fn synced_materials_check_authorization_reject_empty_and_flag_historical_writes()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::open("genshin-go-inventory-sync")?;
        let saved = db.save_authorization(
            crate::model::Authorization {
                account_id: "10001".into(),
                cookie_header: "account_id=10001; cookie_token=t; ltuid=10001; ltoken=l".into(),
                community_cookie: None,
            },
            "123456789",
            None,
        )?;
        let account = saved.account.ok_or("missing saved account")?;
        assert!(db.is_current_authorization(&account)?);

        let newer = CaptureTime::parse("2026-11-22T12:00:00Z")?;
        assert!(
            save_synced_materials(
                &db,
                &account,
                &newer,
                "MiYouShe-Calculator",
                BTreeMap::new(),
            )
            .is_err()
        );

        let (effect, backups) = save_synced_materials(
            &db,
            &account,
            &newer,
            "MiYouShe-Calculator",
            BTreeMap::from([("Mora".into(), 500)]),
        )?;
        assert_eq!(effect, ImportEffect::Latest);
        assert_eq!(backups.len(), 1);
        assert!(backups[0].is_file());
        assert_eq!(
            latest_materials(&db, &account.uid)?
                .expect("latest")
                .quantities
                .get("Mora"),
            Some(&500)
        );

        let older = CaptureTime::parse("2026-11-21T12:00:00Z")?;
        let (older_effect, _) = save_synced_materials(
            &db,
            &account,
            &older,
            "MiYouShe-Calculator",
            BTreeMap::from([("Mora".into(), 100)]),
        )?;
        assert_eq!(older_effect, ImportEffect::Historical);
        assert_eq!(
            latest_materials(&db, &account.uid)?
                .expect("latest")
                .quantities
                .get("Mora"),
            Some(&500)
        );

        let stale = crate::model::VerifiedAccount {
            revision: "stale-revision".into(),
            ..account
        };
        assert!(
            save_synced_materials(
                &db,
                &stale,
                &CaptureTime::parse("2026-11-23T12:00:00Z")?,
                "MiYouShe-Calculator",
                BTreeMap::from([("Mora".into(), 900)]),
            )
            .is_err()
        );
        Ok(())
    }
}
