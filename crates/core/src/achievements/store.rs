use super::archive::{Archive, ArchiveKind, Record, encode};
use crate::local_db::{ArchiveBucket, DbError, LocalDb, ReadTx, WriteTx, write_unique_in};
use rusqlite::params;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const SCHEMA: &str = crate::schema::ACHIEVEMENTS;

#[derive(PartialEq, Eq)]
pub struct Preview {
    pub uid: String,
    before: Vec<Record>,
    changes: Vec<Record>,
    additions: usize,
    unchanged: usize,
    duplicates: usize,
    conflicts: usize,
}

impl Preview {
    /// Returns the number of newly added records.
    pub fn additions(&self) -> usize {
        self.additions
    }

    /// Returns the number of changed existing records.
    pub fn updates(&self) -> usize {
        self.changes.len() - self.additions
    }

    /// Returns the number of unchanged records.
    pub const fn unchanged(&self) -> usize {
        self.unchanged
    }

    /// Returns the number of duplicate incoming records.
    pub const fn duplicates(&self) -> usize {
        self.duplicates
    }

    /// Returns the number of conflicting incoming records merged automatically.
    pub const fn conflicts(&self) -> usize {
        self.conflicts
    }

    pub fn summary(&self) -> String {
        format!(
            "导入至 UID {}：新增 {}，更新 {}，无变化 {}",
            self.uid,
            self.additions,
            self.changes.len() - self.additions,
            self.unchanged
        )
    }

    pub fn has_changes(&self) -> bool {
        !self.changes.is_empty()
    }

    pub fn overlap(&self) -> String {
        format!(
            "重复 {}，冲突 {}（冲突按状态、进度与完成时间自动合并）",
            self.duplicates, self.conflicts
        )
    }
}

pub fn preview(db: &LocalDb, uid: &str, archive: &Archive) -> Result<Preview, String> {
    if archive.uid.as_deref().is_some_and(|source| source != uid) {
        return Err("必须导入文件声明的 UID 数据空间".into());
    }
    db.read(|tx| Ok(plan(uid, archive, load_records(tx, uid)?)))
}

pub fn plan(uid: &str, archive: &Archive, before: Vec<Record>) -> Preview {
    let existing: BTreeMap<_, _> = before.iter().map(|record| (record.id(), *record)).collect();
    let mut result = Preview {
        uid: uid.to_owned(),
        before,
        changes: Vec::new(),
        additions: 0,
        unchanged: 0,
        duplicates: archive.duplicates,
        conflicts: archive.conflicts,
    };
    for (&id, &incoming) in &archive.records {
        if let Some(&saved) = existing.get(&id) {
            if incoming.same_progress(saved) {
                result.duplicates += 1;
            } else {
                result.conflicts += 1;
            }
            let merged = saved.merge(incoming);
            if merged == saved {
                result.unchanged += 1;
            } else {
                result.changes.push(merged);
            }
        } else {
            result.additions += 1;
            result.changes.push(incoming);
        }
    }
    result
}

pub fn import(db: &LocalDb, preview: &Preview) -> Result<PathBuf, String> {
    if !preview.has_changes() {
        return Err("没有需要导入的成就变更".into());
    }
    db.write(|tx| {
        let uid = &preview.uid;
        if load_records(tx, uid)? != preview.before {
            return Err(DbError::from("本机成就进度已变更，请重新预览"));
        }
        let bytes = encode(uid, &preview.before, ArchiveKind::Backup)?;
        let backup = tx
            .write_backup(
                ArchiveBucket::AchievementBackups,
                &format!("UIAF-{uid}"),
                "json",
                &bytes,
            )
            .map_err(|error| format!("导入前备份失败：{error}"))?;
        apply(tx, preview)?;
        Ok(backup)
    })
}

pub fn apply(tx: &WriteTx<'_>, preview: &Preview) -> Result<(), DbError> {
    upsert_records(tx, &preview.uid, &preview.changes)
}

/// Updates one mark without reading the whole achievement table first.
///
/// Single checkbox clicks take this targeted path; batch collection updates use
/// [`set_completions`] so every requested change shares one transaction.
pub fn set_completion(db: &LocalDb, uid: &str, id: u32, completed: bool) -> Result<(), String> {
    db.write(|tx| {
        let saved = tx.query_optional(
            "SELECT record_json FROM achievement_records WHERE uid = ?1 AND achievement_id = ?2",
            params![uid, id],
            |row| row.get::<_, String>(0),
        )?;
        let record = saved
            .as_deref()
            .map_or_else(|| Ok(Record::unfinished(id)), decode_record)?;
        let next = record.with_completion(completed);
        if record != next {
            upsert_records(tx, uid, &[next])?;
        }
        Ok(())
    })
}

/// Updates several completion marks in one transaction.
///
/// Marks that are already in the requested state are left untouched so an
/// import or capture keeps its existing progress value, completion time, and
/// source. A completion requested for a missing record is created as a manual
/// mark, while an unfinished missing record is not stored.
pub fn set_completions(db: &LocalDb, uid: &str, changes: &[(u32, bool)]) -> Result<(), String> {
    db.write(|tx| {
        let existing: BTreeMap<u32, Record> = load_records(tx, uid)?
            .into_iter()
            .map(|record| (record.id(), record))
            .collect();
        let requested: BTreeMap<u32, bool> = changes.iter().copied().collect();
        let mut updates = Vec::new();
        for (id, completed) in requested {
            let saved = existing.get(&id).copied();
            if saved.is_none() && !completed {
                continue;
            }
            let next = saved
                .unwrap_or_else(|| Record::unfinished(id))
                .with_completion(completed);
            if saved != Some(next) {
                updates.push(next);
            }
        }
        if !updates.is_empty() {
            upsert_records(tx, uid, &updates)?;
        }
        Ok(())
    })
}

/// Saves achievement IDs observed as completed by the built-in packet capture.
///
/// Only newly observed completions are written: a partial capture never
/// revokes existing marks, including manual ones, and records keep the earliest
/// known completion time and source from earlier imports.
pub fn save_captured_completions(
    db: &LocalDb,
    uid: &str,
    ids: &[u32],
) -> Result<(crate::model::Profile, usize), String> {
    db.write(|tx| {
        tx.ensure_uid_space(uid)?;
        let completed: BTreeSet<u32> = load_records(tx, uid)?
            .into_iter()
            .filter(|record| record.completed())
            .map(Record::id)
            .collect();
        let changes: Vec<Record> = ids
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|id| !completed.contains(id))
            .map(Record::captured)
            .collect();
        if !changes.is_empty() {
            upsert_records(tx, uid, &changes)?;
        }
        tx.ensure_active_uid(uid)?;
        Ok((tx.snapshot()?, changes.len()))
    })
}

/// Applies a complete achievement list observed by the built-in packet capture.
///
/// A complete list confirms absent entries too: completion marks missing from
/// it are cleared, including manual edits made between two scans. Records that
/// remain completed keep any earlier known completion time and its source, so
/// imported UIAF dates stay visible.
///
/// Returns the profile snapshot and the number of newly created records.
pub fn save_captured_snapshot(
    db: &LocalDb,
    uid: &str,
    ids: &[u32],
) -> Result<(crate::model::Profile, usize), String> {
    db.write(|tx| {
        tx.ensure_uid_space(uid)?;
        let completed: BTreeSet<u32> = ids.iter().copied().collect();
        let existing: BTreeMap<u32, Record> = load_records(tx, uid)?
            .into_iter()
            .map(|record| (record.id(), record))
            .collect();
        let mut added = 0;
        let mut changes = Vec::new();
        for &id in &completed {
            let record = existing.get(&id).copied().map_or_else(
                || {
                    added += 1;
                    Record::captured(id)
                },
                |saved| saved.merge(Record::captured(id)),
            );
            if existing.get(&id) != Some(&record) {
                changes.push(record);
            }
        }
        for saved in existing.values() {
            if saved.completed() && !completed.contains(&saved.id()) {
                changes.push(saved.with_completion(false));
            }
        }
        if !changes.is_empty() {
            upsert_records(tx, uid, &changes)?;
        }
        tx.ensure_active_uid(uid)?;
        Ok((tx.snapshot()?, added))
    })
}

fn upsert_records(tx: &WriteTx<'_>, uid: &str, records: &[Record]) -> Result<(), DbError> {
    let mut upsert = tx.prepare(
        "INSERT INTO achievement_records (uid, achievement_id, record_json)
         VALUES (?1, ?2, ?3)
         ON CONFLICT (uid, achievement_id)
         DO UPDATE SET record_json = excluded.record_json",
    )?;
    for record in records {
        let json = serde_json::to_string(record).map_err(|error| error.to_string())?;
        upsert.execute(params![uid, record.id(), json])?;
    }
    Ok(())
}

fn decode_record(json: &str) -> Result<Record, DbError> {
    serde_json::from_str(json).map_err(|error| {
        DbError::from(format!(
            "读取成就进度失败：{}",
            crate::player_error::json(&error)
        ))
    })
}

pub fn load_records(tx: &ReadTx<'_>, uid: &str) -> Result<Vec<Record>, DbError> {
    if !tx.uid_exists(uid)? {
        return Err("该 UID 数据空间不存在，请先在账号管理中创建".into());
    }
    tx.query_try_collect(
        "SELECT record_json FROM achievement_records
         WHERE uid = ?1 ORDER BY achievement_id",
        [uid],
        |row| row.get::<_, String>(0),
        |json| decode_record(&json),
    )
}

pub fn records(db: &LocalDb, uid: &str) -> Result<Vec<Record>, String> {
    db.read(|tx| load_records(tx, uid))
}

/// Counts completed achievement records for one UID within the caller transaction.
pub fn completed_count(tx: &ReadTx<'_>, uid: &str) -> Result<usize, DbError> {
    Ok(load_records(tx, uid)?
        .into_iter()
        .filter(|record| record.completed())
        .count())
}

pub fn export(db: &LocalDb, uid: &str, folder: &Path) -> Result<PathBuf, String> {
    let list = records(db, uid)?;
    let bytes = encode(uid, &list, ArchiveKind::Export)?;
    write_unique_in(folder, &format!("UIAF-{uid}"), "json", &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_db::TempDb;
    use serde_json::{Value, json};
    use std::fs;

    const UID: &str = "123450018";
    const OTHER_UID: &str = "123450019";
    const FIXTURE: &str = include_str!("../../../../tests/data/uiaf-v1.1.json");

    #[test]
    fn backs_up_then_merges_and_round_trips_uiaf_progress() -> Result<(), Box<dyn std::error::Error>>
    {
        let db = TempDb::with_uids("genshin-go-achievements-roundtrip", &[UID, OTHER_UID])?;
        let directory = db.app_data().root();
        let file = directory.join("input.json");
        fs::write(&file, FIXTURE)?;
        let original = Archive::read(&file)?;
        import(&db, &preview(&db, UID, &original)?)?;
        import(&db, &preview(&db, OTHER_UID, &original)?)?;

        let mut incoming: Value = serde_json::from_str(FIXTURE)?;
        incoming["info"]["uid"] = json!(123_450_018);
        incoming["info"]["genshin_go_completion_sources"] = json!("unrecognized metadata");
        incoming["list"] = json!([
            { "id": 80001.0, "current": 2.0, "status": 1.0, "timestamp": 0.0 },
            { "id": 80001, "current": 2, "status": 1, "timestamp": 0 },
            { "id": 80002, "current": 0, "status": 3, "timestamp": 253_402_271_999_i64 },
            { "id": 80002, "current": 40, "status": 2, "timestamp": 1_600_963_300 },
            { "id": 80003, "current": 0, "status": 0 }
        ]);
        fs::write(&file, serde_json::to_vec(&incoming)?)?;
        let incoming = Archive::read(&file)?;
        assert!(preview(&db, OTHER_UID, &incoming).is_err());
        let merge = preview(&db, UID, &incoming)?;
        assert_eq!(
            merge.summary(),
            "导入至 UID 123450018：新增 1，更新 2，无变化 0"
        );
        assert_eq!(
            merge.overlap(),
            "重复 1，冲突 3（冲突按状态、进度与完成时间自动合并）"
        );

        let backup = import(&db, &merge)?;
        let saved_before = Archive::read(&backup)?;
        assert_eq!(saved_before.uid.as_deref(), Some(UID));
        assert_eq!(saved_before.records, original.records);
        assert!(!preview(&db, UID, &incoming)?.has_changes());
        let export_path = export(&db, UID, directory)?;
        let exported: Value = serde_json::from_slice(&fs::read(&export_path)?)?;
        assert_eq!(exported["info"]["uiaf_version"], "v1.1");
        assert_eq!(
            exported["list"],
            json!([
                { "id": 80001, "current": 2, "status": 3, "timestamp": 1_600_963_200 },
                { "id": 80002, "current": 40, "status": 3, "timestamp": 1_600_963_300 },
                { "id": 80003, "current": 0, "status": 0, "timestamp": 253_402_271_999_i64 }
            ])
        );
        let saved = records(&db, UID)?;
        db.delete_uid_history(UID)?;
        assert_eq!(records(&db, UID)?, []);
        assert_eq!(
            records(&db, OTHER_UID)?,
            original.records.values().copied().collect::<Vec<_>>()
        );
        let archive = Archive::read(&export_path)?;
        import(&db, &preview(&db, UID, &archive)?)?;
        assert_eq!(records(&db, UID)?, saved);
        Ok(())
    }

    #[test]
    fn complete_capture_list_overwrites_between_scan_marks_and_keeps_uiaf_dates()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::with_uids("genshin-go-achievements-capture", &[UID])?;
        let uiaf = r#"{"id":80001,"current":0,"status":2,"timestamp":1600963200,"completion_source":"uiaf"}"#;
        let manual = r#"{"id":83009,"current":0,"status":2,"timestamp":253402271999,"completion_source":"manual"}"#;
        db.write(|tx| {
            for (id, json) in [(80_001, uiaf), (83_009, manual)] {
                tx.execute(
                    "INSERT INTO achievement_records (uid, achievement_id, record_json) VALUES (?1, ?2, ?3)",
                    params![UID, id, json],
                )?;
            }
            Ok(())
        })?;

        let (_, added) = save_captured_snapshot(&db, UID, &[80_001, 80_002])?;
        assert_eq!(added, 1);
        let saved = records(&db, UID)?;
        let find = |id: u32| saved.iter().find(|record| record.id() == id).copied();

        let kept = find(80_001).ok_or("known completion missing")?;
        assert_eq!(
            kept.completion_details().as_deref(),
            Some("完成时间：2020-09-25 00:00:00 (UTC+8) · 来源：UIAF 导入")
        );
        let captured = find(80_002).ok_or("new completion missing")?;
        assert_eq!(
            captured.completion_details().as_deref(),
            Some("完成时间未知 · 来源：内置抓包")
        );
        let revoked = find(83_009).ok_or("revoked record missing")?;
        assert!(!revoked.completed());

        set_completion(&db, UID, 80_001, false)?;
        save_captured_snapshot(&db, UID, &[80_001, 80_002])?;
        let saved = records(&db, UID)?;
        let remarked = saved
            .iter()
            .find(|record| record.id() == 80_001)
            .ok_or("re-marked completion missing")?;
        assert!(remarked.completed());
        assert_eq!(
            remarked.completion_details().as_deref(),
            Some("完成时间未知 · 来源：内置抓包")
        );

        save_captured_snapshot(&db, UID, &[])?;
        assert!(records(&db, UID)?.iter().all(|record| !record.completed()));
        Ok(())
    }

    #[test]
    fn restores_completion_sources_from_uiaf_backups() -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::with_uids("genshin-go-achievements", &[UID])?;
        let directory = db.app_data().root();
        set_completion(&db, UID, 80003, true)?;
        let file = directory.join("input.json");
        fs::write(&file, FIXTURE)?;
        let archive = Archive::read(&file)?;
        let backup = import(&db, &preview(&db, UID, &archive)?)?;
        let exported = export(&db, UID, directory)?;
        let exported: Value = serde_json::from_slice(&fs::read(exported)?)?;
        assert!(
            exported["info"]
                .get("genshin_go_completion_sources")
                .is_none()
        );

        db.delete_uid_history(UID)?;
        let archive = Archive::read(&backup)?;
        import(&db, &preview(&db, UID, &archive)?)?;
        let restored = records(&db, UID)?;
        assert_eq!(restored.len(), 1);
        assert_eq!(
            restored[0].completion_details().as_deref(),
            Some("完成时间未知 · 来源：手动标记")
        );
        let legacy = decode_record(r#"{"id":80001,"current":1,"status":2,"timestamp":1600963200}"#)
            .map_err(DbError::into_message)?;
        assert_eq!(
            legacy.completion_details().as_deref(),
            Some("完成时间：2020-09-25 00:00:00 (UTC+8) · 来源：UIAF 导入")
        );
        let backup = serde_json::from_slice::<Value>(&fs::read(backup)?)?;
        assert_eq!(
            backup["list"][0],
            json!({
                "id": 80003, "current": 0, "status": 2, "timestamp": 253_402_271_999_i64
            })
        );
        Ok(())
    }

    #[test]
    fn batch_completion_keeps_existing_progress_and_skips_absent_unfinished_marks()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::with_uids("genshin-go-achievements-batch", &[UID])?;
        let uiaf = r#"{"id":80001,"current":3,"status":2,"timestamp":1600963200,"completion_source":"uiaf"}"#;
        db.write(|tx| {
            tx.execute(
                "INSERT INTO achievement_records (uid, achievement_id, record_json) VALUES (?1, ?2, ?3)",
                params![UID, 80_001, uiaf],
            )?;
            Ok(())
        })?;

        set_completions(&db, UID, &[(80_001, true), (80_002, true)])?;
        let saved = records(&db, UID)?;
        let find = |id: u32| saved.iter().find(|record| record.id() == id).copied();
        let kept = find(80_001).ok_or("existing mark missing")?;
        assert_eq!(
            kept.completion_details().as_deref(),
            Some("完成时间：2020-09-25 00:00:00 (UTC+8) · 来源：UIAF 导入")
        );
        assert_eq!(kept.label(), "已完成 · 进度 3");
        let added = find(80_002).ok_or("new mark missing")?;
        assert_eq!(
            added.completion_details().as_deref(),
            Some("完成时间未知 · 来源：手动标记")
        );
        let exported = export(&db, UID, db.app_data().root())?;
        let exported: Value = serde_json::from_slice(&fs::read(exported)?)?;
        assert_eq!(
            exported["list"],
            json!([
                { "id": 80001, "current": 3, "status": 2, "timestamp": 1_600_963_200 },
                { "id": 80002, "current": 0, "status": 2, "timestamp": 253_402_271_999_i64 }
            ])
        );

        set_completions(
            &db,
            UID,
            &[(80_001, false), (80_002, false), (80_003, false)],
        )?;
        let saved = records(&db, UID)?;
        assert_eq!(saved.len(), 2);
        let cleared = saved
            .iter()
            .find(|record| record.id() == 80_001)
            .ok_or("cleared mark missing")?;
        assert_eq!(cleared.label(), "未完成 · 进度 3");
        assert!(saved.iter().all(|record| !record.completed()));
        let exported = export(&db, UID, db.app_data().root())?;
        let exported: Value = serde_json::from_slice(&fs::read(exported)?)?;
        assert_eq!(
            exported["list"],
            json!([
                { "id": 80001, "current": 3, "status": 1, "timestamp": 253_402_271_999_i64 },
                { "id": 80002, "current": 0, "status": 1, "timestamp": 253_402_271_999_i64 }
            ])
        );
        Ok(())
    }

    #[test]
    fn batch_completion_rolls_back_every_mark_when_one_write_fails()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::with_uids("genshin-go-achievements-batch-rollback", &[UID])?;
        db.write(|tx| {
            tx.execute(
                "CREATE TRIGGER fail_batch BEFORE INSERT ON achievement_records
                 WHEN NEW.achievement_id = 80002
                  AND EXISTS (SELECT 1 FROM achievement_records WHERE achievement_id = 80001)
                 BEGIN SELECT RAISE(ABORT, 'batch write failed'); END",
                [],
            )?;
            Ok(())
        })?;

        let error = set_completions(&db, UID, &[(80_001, true), (80_002, true), (80_003, true)])
            .err()
            .ok_or("triggered batch must fail")?;
        assert!(
            error.contains("本机数据读写失败"),
            "unexpected error: {error}"
        );
        assert!(
            !error.contains("batch write failed"),
            "storage internals must not leak: {error}"
        );
        assert_eq!(records(&db, UID)?, []);
        Ok(())
    }

    #[test]
    fn refuses_stale_previews_and_keeps_progress_when_backup_fails()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::with_uids("genshin-go-achievements", &[UID])?;
        let file = db.app_data().root().join("input.json");
        fs::write(&file, FIXTURE)?;
        let archive = Archive::read(&file)?;
        let initial = preview(&db, UID, &archive)?;
        let backup_folder = db.app_data().bucket_dir(ArchiveBucket::AchievementBackups);
        fs::write(&backup_folder, "blocks the backup directory")?;
        let error = import(&db, &initial).err().ok_or("backup must fail")?;
        assert!(error.contains("导入前备份失败"));
        assert_eq!(records(&db, UID)?, []);

        fs::remove_file(&backup_folder)?;
        import(&db, &initial)?;
        let error = import(&db, &initial)
            .err()
            .ok_or("stale preview must fail")?;
        assert!(error.contains("请重新预览"));
        assert!(!preview(&db, UID, &archive)?.has_changes());
        Ok(())
    }

    #[test]
    fn completed_count_read_tx_counts_only_completed_records()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::with_uids("genshin-go-achievements-count", &[UID])?;
        assert_eq!(db.read(|tx| completed_count(tx, UID))?, 0);
        set_completion(&db, UID, 80_001, true)?;
        set_completion(&db, UID, 80_002, true)?;
        set_completion(&db, UID, 80_002, false)?;
        assert_eq!(db.read(|tx| completed_count(tx, UID))?, 1);
        Ok(())
    }
}
