use super::{
    MaterialSnapshot,
    archive::{Archive, Artifact, CaptureTime, Inventory, Weapon},
};
use crate::{
    local_db::{ArchiveBucket, DbError, LocalDb, ReadTx, WriteTx},
    profile::{Profile, VerifiedAccount},
};
use rusqlite::params;
use std::{collections::BTreeMap, path::PathBuf};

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

#[derive(PartialEq, Eq)]
pub(super) struct Header {
    pub id: i64,
    pub captured_at: String,
    pub source: String,
    pub version: u8,
    pub coverage: u8,
    pub(super) captured_nanos: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ImportEffect {
    Latest,
    Historical,
    Duplicate,
}

#[derive(PartialEq, Eq)]
pub(super) struct Preview {
    pub uid: String,
    pub effect: ImportEffect,
    pub coverage: u8,
    pub replaced: Vec<Header>,
    last_inserted: Option<i64>,
}

pub(super) fn list(db: &LocalDb, uid: &str) -> Result<Vec<Header>, String> {
    db.read(|tx| headers(tx, uid))
}

pub(super) fn headers(tx: &ReadTx<'_>, uid: &str) -> Result<Vec<Header>, DbError> {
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

pub(super) fn preview(
    db: &LocalDb,
    uid: &str,
    archive: &Archive,
    captured_at: &CaptureTime,
    coverage: u8,
) -> Result<Preview, String> {
    db.read(|tx| plan(tx, uid, archive, captured_at, coverage))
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
        return Err("请使用文件所声明的 UID 数据空间".into());
    }
    if !tx.uid_exists(uid)? {
        return Err("请先创建导入目标的 UID 数据空间".into());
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
        last_inserted,
        replaced,
    })
}

pub(super) fn import(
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

/// Saves the equipment captured by the built-in packet pipeline for one UID.
///
/// `weapons` and `artifacts` are the GOOD v3 arrays produced by the capture
/// export. Each save replaces the previous weapon and artifact records and
/// keeps a restorable backup, following the category-sync rules.
pub(super) fn save_captured_equipment(
    db: &LocalDb,
    uid: &str,
    weapons: &serde_json::Value,
    artifacts: &serde_json::Value,
    received_ms: i64,
) -> Result<(Profile, usize, usize), String> {
    let weapons: Vec<Weapon> = decode_captured(weapons, "武器")?;
    let artifacts: Vec<Artifact> = decode_captured(artifacts, "圣遗物")?;
    // A captured item batch only reveals the categories it actually carried.
    // An absent category may simply not have arrived yet, so it keeps its last
    // saved snapshot instead of being cleared by a partial batch.
    let coverage = (if weapons.is_empty() {
        0
    } else {
        super::WEAPONS
    }) | (if artifacts.is_empty() {
        0
    } else {
        super::ARTIFACTS
    });
    if coverage == 0 {
        return Err("内置抓包未收到可保存的武器或圣遗物记录".into());
    }
    let captured_at = CaptureTime::from_millis(received_ms)?;
    let inventory = Inventory {
        weapons,
        artifacts,
        materials: BTreeMap::new(),
    };
    inventory.validate_coverage(coverage)?;
    let counts = (inventory.weapons.len(), inventory.artifacts.len());
    let archive: Archive = Archive {
        version: 3,
        source: "Genshin-Go".to_owned(),
        uid: Some(uid.to_owned()),
        captured_at: Some(captured_at.original.clone()),
        inventory,
        coverage,
        omitted_categories: Vec::new(),
    };
    db.write(|tx| {
        tx.ensure_uid_space(uid)?;
        let actual = plan(tx, uid, &archive, &captured_at, coverage)?;
        if actual.effect != ImportEffect::Duplicate {
            commit_snapshot(
                tx,
                &archive,
                &captured_at,
                &actual,
                "内置抓包同步前备份失败",
            )?;
        }
        tx.ensure_active_uid(uid)?;
        let profile = tx.snapshot()?;
        Ok((profile, counts.0, counts.1))
    })
}

fn decode_captured<T: serde::de::DeserializeOwned>(
    value: &serde_json::Value,
    label: &str,
) -> Result<Vec<T>, String> {
    serde_json::from_value(value.clone())
        .map_err(|error| format!("内置抓包{label}记录无效：{error}"))
}

pub(super) fn save_synced_materials(
    db: &LocalDb,
    account: &VerifiedAccount,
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
        version: 3,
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

pub(super) fn insert(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{accounts::Authorization, local_db::TempDb};

    #[test]
    fn synced_materials_check_authorization_reject_empty_and_flag_historical_writes()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::open("genshin-go-inventory-sync")?;
        let saved = db.save_authorization(
            Authorization {
                account_id: "10001".into(),
                cookie_header: "account_id=10001; cookie_token=t; ltuid=10001; ltoken=l".into(),
                community_cookie: None,
            },
            "123456789",
            None,
        )?;
        let account = saved.account.ok_or("missing saved account")?;

        let t2 = CaptureTime::parse("2026-11-22T12:00:00Z")?;
        assert!(
            save_synced_materials(&db, &account, &t2, "MiYouShe-Calculator", BTreeMap::new())
                .is_err()
        );

        let (effect, backups) = save_synced_materials(
            &db,
            &account,
            &t2,
            "MiYouShe-Calculator",
            BTreeMap::from([("Mora".into(), 500)]),
        )?;
        assert_eq!(effect, ImportEffect::Latest);
        assert_eq!(backups.len(), 1);
        assert!(backups[0].is_file());

        let t1 = CaptureTime::parse("2026-11-21T12:00:00Z")?;
        let (older_effect, _) = save_synced_materials(
            &db,
            &account,
            &t1,
            "MiYouShe-Calculator",
            BTreeMap::from([("Mora".into(), 100)]),
        )?;
        assert_eq!(older_effect, ImportEffect::Historical);
        let latest = latest_materials(&db, &account.uid)?.ok_or("missing latest materials")?;
        assert_eq!(latest.quantities.get("Mora"), Some(&500));

        let stale = VerifiedAccount {
            revision: "stale-revision".into(),
            ..account
        };
        let t3 = CaptureTime::parse("2026-11-23T12:00:00Z")?;
        assert!(
            save_synced_materials(
                &db,
                &stale,
                &t3,
                "MiYouShe-Calculator",
                BTreeMap::from([("Mora".into(), 900)]),
            )
            .is_err()
        );

        Ok(())
    }
}
