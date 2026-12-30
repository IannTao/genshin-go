use super::archive::{Group, Wish, encode};
use crate::local_db::{ArchiveBucket, DbError, LocalDb, ReadTx, WriteTx, write_unique_in};
use rusqlite::params;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub struct ImportPlan {
    pub uid: String,
    pub additions: Vec<Wish>,
    duplicates: usize,
    conflicts: usize,
}

impl ImportPlan {
    pub fn summary(&self) -> String {
        format!(
            "导入至 UID {}：新增 {}，重复 {}，冲突 {}",
            self.uid,
            self.additions.len(),
            self.duplicates,
            self.conflicts
        )
    }

    pub fn result_summary(&self, backup: &Path) -> String {
        format!(
            "已导入 UID {} 的祈愿记录：新增 {}，重复 {}，冲突 {}。导入前备份：{}",
            self.uid,
            self.additions.len(),
            self.duplicates,
            self.conflicts,
            backup.display()
        )
    }

    pub fn additions_count(&self) -> usize {
        self.additions.len()
    }

    pub fn duplicates_count(&self) -> usize {
        self.duplicates
    }

    pub fn conflicts_count(&self) -> usize {
        self.conflicts
    }

    pub fn has_conflicts(&self) -> bool {
        self.conflicts > 0
    }

    pub fn has_changes(&self) -> bool {
        !self.additions.is_empty()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ClearedWishes {
    pub backup: PathBuf,
    pub removed: usize,
}

impl ClearedWishes {
    pub fn result_summary(&self, uid: &str) -> String {
        format!(
            "已清空 UID {uid} 的祈愿记录（{} 条）。清空前备份：{}",
            self.removed,
            self.backup.display()
        )
    }
}

/// Transactionally backs up and clears only one UID's wish records. The UID
/// space, saved authorization, other UIDs, achievements, roster and inventory
/// records are left untouched.
pub fn clear(db: &LocalDb, uid: &str) -> Result<ClearedWishes, String> {
    db.write(|tx| {
        if !tx.uid_exists(uid)? {
            return Err(DbError::from("该 UID 数据空间不存在"));
        }
        let before = all(tx, uid)?;
        if before.is_empty() {
            return Err(DbError::from("没有可清空的祈愿记录"));
        }
        let bytes = encode(uid, &before)?;
        let backup = tx
            .write_backup(
                ArchiveBucket::WishBackups,
                &format!("UIGF-{uid}"),
                "json",
                &bytes,
            )
            .map_err(|error| format!("清空前备份失败：{error}"))?;
        let removed = tx.execute("DELETE FROM wish_records WHERE uid = ?1", [uid])?;
        Ok(ClearedWishes { backup, removed })
    })
}

pub fn preview(db: &LocalDb, uid: &str, group: &Group) -> Result<ImportPlan, String> {
    db.read(|tx| {
        check_target(tx, uid, group)?;
        Ok(plan(uid, &group.list, &all(tx, uid)?))
    })
}

pub fn import(db: &LocalDb, group: &Group, preview: &ImportPlan) -> Result<PathBuf, String> {
    db.write(|tx| {
        let uid = &preview.uid;
        check_target(tx, uid, group)?;
        let before = all(tx, uid)?;
        let actual = plan(uid, &group.list, &before);
        if actual != *preview {
            return Err(DbError::from("本机祈愿记录已变更，请重新预览"));
        }
        if !actual.has_changes() {
            return Err(DbError::from("没有可导入的新增记录"));
        }
        let bytes = encode(uid, &before)?;
        let backup = tx
            .write_backup(
                ArchiveBucket::WishBackups,
                &format!("UIGF-{uid}"),
                "json",
                &bytes,
            )
            .map_err(|error| format!("导入前备份失败：{error}"))?;
        insert(tx, &actual)?;
        Ok(backup)
    })
}

pub fn insert(tx: &WriteTx<'_>, plan: &ImportPlan) -> Result<(), DbError> {
    let mut insert = tx.prepare(
        "INSERT INTO wish_records (uid, record_id, drawn_at, record_json)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for wish in &plan.additions {
        let json = serde_json::to_string(wish).map_err(|error| error.to_string())?;
        insert.execute(params![plan.uid, wish.id, wish.time, json])?;
    }
    Ok(())
}

fn check_target(tx: &ReadTx<'_>, uid: &str, group: &Group) -> Result<(), DbError> {
    if group.uid.as_deref().is_some_and(|source| source != uid) {
        return Err("必须导入文件所声明的 UID 数据空间".into());
    }
    if !tx.uid_exists(uid)? {
        return Err("该 UID 数据空间不存在，请先创建".into());
    }
    Ok(())
}

pub fn plan(uid: &str, incoming: &[Wish], before: &[Wish]) -> ImportPlan {
    let existing: BTreeMap<&str, &Wish> =
        before.iter().map(|wish| (wish.id.as_str(), wish)).collect();
    let mut by_id = BTreeMap::<&str, Vec<&Wish>>::new();
    for wish in incoming {
        by_id.entry(&wish.id).or_default().push(wish);
    }
    let mut result = ImportPlan {
        uid: uid.to_owned(),
        additions: Vec::new(),
        duplicates: 0,
        conflicts: 0,
    };
    for (id, entries) in by_id {
        if let Some(saved) = existing.get(id) {
            let matching: Vec<_> = entries
                .iter()
                .copied()
                .filter(|wish| saved.agrees_with(wish))
                .collect();
            let duplicates = if merge(saved, matching.iter().copied()).is_some() {
                matching.len()
            } else {
                0
            };
            result.duplicates += duplicates;
            result.conflicts += entries.len() - duplicates;
        } else if let Some((first, rest)) = entries.split_first() {
            if let Some(merged) = merge(first, rest.iter().copied()) {
                result.additions.push(merged);
                result.duplicates += rest.len();
            } else {
                result.conflicts += entries.len();
            }
        }
    }
    result
}

fn merge<'a>(base: &Wish, entries: impl Iterator<Item = &'a Wish>) -> Option<Wish> {
    let mut merged = base.clone();
    for wish in entries {
        if !merged.agrees_with(wish) {
            return None;
        }
        merged.fill_missing_fields(wish);
    }
    Some(merged)
}

pub fn all(tx: &ReadTx<'_>, uid: &str) -> Result<Vec<Wish>, DbError> {
    records(tx, uid, -1, 0)
}

/// Transactionally deduplicates and inserts synced wishes for one UID.
///
/// Refuses to write into a different active UID space; when no UID is active
/// it creates the UID space and activates it in the same transaction. Returns
/// the number of newly inserted records.
pub fn insert_synced(db: &LocalDb, uid: &str, incoming: &[Wish]) -> Result<usize, String> {
    crate::model::validate_uid(uid)?;
    db.write(|tx| {
        let profile = tx.snapshot()?;
        if let Some(active) = profile.active_uid.as_deref()
            && active != uid
        {
            return Err(DbError::from(format!(
                "当前已选 UID {active} 与同步记录所属 UID {uid} 不一致"
            )));
        }
        if profile.active_uid.is_none() {
            tx.ensure_uid_space(uid)?;
            tx.ensure_active_uid(uid)?;
        }
        if !tx.uid_exists(uid)? {
            return Err(DbError::from("该 UID 数据空间不存在，请先创建"));
        }
        let before = all(tx, uid)?;
        let plan = plan(uid, incoming, &before);
        if plan.has_changes() {
            insert(tx, &plan)?;
        }
        Ok(plan.additions.len())
    })
}

pub fn load_uid(db: &LocalDb, uid: &str) -> Result<Vec<Wish>, String> {
    db.read(|tx| all(tx, uid))
}

/// Counts persisted wish records for one UID within the caller transaction.
pub fn count_records(tx: &ReadTx<'_>, uid: &str) -> Result<usize, DbError> {
    let count: i64 = tx.query_row(
        "SELECT COUNT(*) FROM wish_records WHERE uid = ?1",
        [uid],
        |row| row.get(0),
    )?;
    Ok(usize::try_from(count).unwrap_or(0))
}

/// Seeds the isolated fixture's wish history for one UID.
///
/// Only available with the `fixture` feature; production builds never expose
/// this test helper.
#[cfg(all(feature = "fixture", target_os = "windows"))]
impl LocalDb {
    pub fn seed_wish_history_for_tests(&self, uid: &str, records_json: &str) -> Result<(), String> {
        let wishes: Vec<crate::wishes::archive::Wish> = serde_json::from_str(records_json)
            .map_err(|error| format!("测试祈愿记录无效：{error}"))?;
        self.write(|tx| {
            tx.ensure_uid_space(uid)?;
            let mut insert = tx.prepare(
                "INSERT INTO wish_records (uid, record_id, drawn_at, record_json)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for wish in &wishes {
                let json = serde_json::to_string(wish)
                    .map_err(|error| DbError::from(error.to_string()))?;
                insert.execute(rusqlite::params![uid, wish.id, wish.time, json])?;
            }
            Ok(())
        })
    }
}

fn records(tx: &ReadTx<'_>, uid: &str, limit: i64, offset: i64) -> Result<Vec<Wish>, DbError> {
    tx.query_try_collect(
        "SELECT record_json FROM wish_records WHERE uid = ?1
         ORDER BY drawn_at DESC, length(record_id) DESC, record_id DESC LIMIT ?2 OFFSET ?3",
        params![uid, limit, offset],
        |row| row.get::<_, String>(0),
        |json| {
            serde_json::from_str(&json)
                .map_err(|error| DbError::from(format!("读取保存的祈愿记录失败：{error}")))
        },
    )
}

pub fn export(db: &LocalDb, uid: &str, folder: &Path) -> Result<PathBuf, String> {
    let list = load_uid(db, uid)?;
    let bytes = encode(uid, &list)?;
    write_unique_in(folder, &format!("UIGF-{uid}"), "json", &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_db::TempDb;
    use crate::wishes::archive::Archive;
    use std::fs;

    fn sample_wish(id: &str, time: &str, item_id: &str, name: &str) -> Result<Wish, String> {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "time": time,
            "item_id": item_id,
            "name": name,
            "gacha_type": "301",
            "uigf_gacha_type": "301",
            "rank_type": "5",
            "item_type": "角色"
        }))
        .map_err(|error| error.to_string())
    }

    #[test]
    fn previews_backs_up_deduplicates_keeps_local_on_conflict_and_exports_v4_2()
    -> Result<(), String> {
        let uid1 = "100000001";
        let uid2 = "100000002";
        let db = TempDb::with_uids("genshin-go-wishes-roundtrip", &[uid1, uid2])?;

        let first = sample_wish("10", "2025-10-09 08:00:00", "10000002", "神里绫华")?;
        let second = sample_wish("2", "2025-10-09 08:00:00", "10000042", "刻晴")?;
        let initial = Group {
            uid: Some(uid1.to_owned()),
            timezone: 0,
            list: vec![second.clone(), first.clone()],
        };
        let initial_preview = preview(&db, uid1, &initial)?;
        assert_eq!(
            initial_preview.summary(),
            "导入至 UID 100000001：新增 2，重复 0，冲突 0"
        );
        let first_backup = import(&db, &initial, &initial_preview)?;
        assert!(first_backup.exists());
        assert_eq!(
            initial_preview.result_summary(&first_backup),
            format!(
                "已导入 UID 100000001 的祈愿记录：新增 2，重复 0，冲突 0。导入前备份：{}",
                first_backup.display()
            )
        );

        let loaded = load_uid(&db, uid1)?;
        assert_eq!(loaded, vec![first.clone(), second.clone()]);
        assert_eq!(load_uid(&db, uid2)?, []);

        let conflict = sample_wish("10", "2025-10-09 08:00:00", "10000003", "琴")?;
        let added = sample_wish("11", "2025-10-10 08:00:00", "10000022", "温迪")?;
        let incoming = Group {
            uid: Some(uid1.to_owned()),
            timezone: 0,
            list: vec![second, conflict, added.clone()],
        };
        let merge_preview = preview(&db, uid1, &incoming)?;
        assert_eq!(
            merge_preview.summary(),
            "导入至 UID 100000001：新增 1，重复 1，冲突 1"
        );
        assert!(merge_preview.has_conflicts());
        let second_backup = import(&db, &incoming, &merge_preview)?;
        assert_eq!(
            merge_preview.result_summary(&second_backup),
            format!(
                "已导入 UID 100000001 的祈愿记录：新增 1，重复 1，冲突 1。导入前备份：{}",
                second_backup.display()
            )
        );
        let after_merge = load_uid(&db, uid1)?;
        assert_eq!(after_merge.len(), 3);
        assert_eq!(after_merge[0], added);
        assert_eq!(after_merge[1], first);

        let export_dir = db.app_data().bucket_dir(ArchiveBucket::WishExports);
        let exported = export(&db, uid1, &export_dir)?;
        let round_tripped = Archive::read(&exported)?;
        assert_eq!(round_tripped.version, "v4.2");
        let reimport = preview(&db, uid1, &round_tripped.groups[0])?;
        assert_eq!(
            reimport.summary(),
            "导入至 UID 100000001：新增 0，重复 3，冲突 0"
        );
        assert!(!reimport.has_changes());
        Ok(())
    }

    #[test]
    fn refuses_stale_preview_and_rolls_back_when_backup_fails() -> Result<(), String> {
        let uid = "100000001";
        let db = TempDb::with_uids("genshin-go-wishes", &[uid])?;

        let first = sample_wish("100", "2025-10-09 08:00:00", "10000002", "神里绫华")?;
        let second = sample_wish("101", "2025-10-09 09:00:00", "10000042", "刻晴")?;
        let group_a = Group {
            uid: Some(uid.to_owned()),
            timezone: 0,
            list: vec![first.clone()],
        };
        let group_b = Group {
            uid: Some(uid.to_owned()),
            timezone: 0,
            list: vec![first, second],
        };

        let blocked = db.app_data().bucket_dir(ArchiveBucket::WishBackups);
        fs::write(&blocked, "blocked").map_err(|error| error.to_string())?;
        let plan_a = preview(&db, uid, &group_a)?;
        let err = import(&db, &group_a, &plan_a)
            .err()
            .ok_or("expected backup failure")?;
        assert!(
            err.starts_with("导入前备份失败："),
            "unexpected error: {err}"
        );
        assert_eq!(load_uid(&db, uid)?, []);

        fs::remove_file(&blocked).map_err(|error| error.to_string())?;
        let plan_b = preview(&db, uid, &group_b)?;
        let _ = import(&db, &group_a, &plan_a)?;
        let stale = import(&db, &group_b, &plan_b)
            .err()
            .ok_or("expected stale preview error")?;
        assert_eq!(stale, "本机祈愿记录已变更，请重新预览");
        assert_eq!(load_uid(&db, uid)?.len(), 1);
        Ok(())
    }

    #[test]
    fn synced_insert_auto_activates_uid_dedupes_and_blocks_cross_uid() -> Result<(), String> {
        let uid = "100000001";
        let other = "100000002";
        let db = TempDb::open("genshin-go-wishes-sync")?;
        let first = sample_wish("200", "2025-10-09 08:00:00", "10000002", "神里绫华")?;
        let second = sample_wish("201", "2025-10-09 09:00:00", "10000042", "刻晴")?;

        assert_eq!(
            insert_synced(&db, uid, &[first.clone(), second.clone()])?,
            2
        );
        let profile = db.load_profile()?;
        assert_eq!(profile.active_uid.as_deref(), Some(uid));
        assert_eq!(load_uid(&db, uid)?.len(), 2);

        assert_eq!(insert_synced(&db, uid, std::slice::from_ref(&second))?, 0);
        assert_eq!(load_uid(&db, uid)?.len(), 2);

        let switched = db.select_uid(other, true)?;
        assert_eq!(switched.active_uid.as_deref(), Some(other));
        let rejected = insert_synced(&db, uid, &[first])
            .err()
            .ok_or("expected cross-uid refusal")?;
        assert!(rejected.contains(uid) && rejected.contains(other));
        assert_eq!(load_uid(&db, uid)?.len(), 2);
        assert_eq!(load_uid(&db, other)?, []);
        Ok(())
    }

    #[test]
    fn clear_backs_up_only_one_uid_and_keeps_other_data() -> Result<(), String> {
        let first_uid = "100000001";
        let second_uid = "100000002";
        let db = TempDb::with_uids("genshin-go-wishes-clear", &[first_uid, second_uid])?;
        let first = sample_wish("300", "2025-10-09 08:00:00", "10000002", "神里绫华")?;
        let second = sample_wish("301", "2025-10-09 09:00:00", "10000042", "刻晴")?;
        let other = sample_wish("400", "2025-10-09 10:00:00", "10000022", "温迪")?;
        db.select_uid(first_uid, false)?;
        assert_eq!(insert_synced(&db, first_uid, &[first.clone(), second])?, 2);
        db.select_uid(second_uid, false)?;
        assert_eq!(
            insert_synced(&db, second_uid, std::slice::from_ref(&other))?,
            1
        );
        db.select_uid(first_uid, false)?;

        db.write(|tx| {
            tx.execute(
                "INSERT INTO achievement_records (uid, achievement_id, record_json)
                 VALUES (?1, 80001, '{}')",
                [first_uid],
            )?;
            tx.execute(
                "INSERT INTO owned_characters
                     (uid, session, revision, source_ms, received_ms, characters)
                 VALUES (?1, 'builtin-capture', 1, 1, 1, '[]')",
                [first_uid],
            )?;
            tx.execute(
                "INSERT INTO inventory_snapshots
                     (uid, captured_at, captured_nanos, source, good_version,
                      weapons_json, artifacts_json)
                 VALUES (?1, '2025-10-09T00:00:00Z', 1, 'builtin-capture', 1, '[]', '[]')",
                [first_uid],
            )?;
            tx.execute(
                "INSERT INTO account_authorization
                     (singleton, account_id, uid, protected_cookie,
                      protected_community_cookie, revision)
                 VALUES (1, '10001', ?1, X'00', NULL, 'rev')",
                [first_uid],
            )?;
            Ok(())
        })?;

        let cleared = clear(&db, first_uid)?;
        assert_eq!(cleared.removed, 2);
        assert!(cleared.backup.exists());
        assert_eq!(
            cleared.result_summary(first_uid),
            format!(
                "已清空 UID {first_uid} 的祈愿记录（2 条）。清空前备份：{}",
                cleared.backup.display()
            )
        );
        let backup = Archive::read(&cleared.backup)?;
        assert_eq!(backup.groups.len(), 1);
        assert_eq!(backup.groups[0].uid.as_deref(), Some(first_uid));
        assert_eq!(backup.groups[0].list.len(), 2);
        assert!(backup.groups[0].list.contains(&first));

        assert_eq!(load_uid(&db, first_uid)?, []);
        assert_eq!(load_uid(&db, second_uid)?, vec![other]);

        let counts = db.read(|tx| {
            Ok((
                tx.query_row::<i64, _>(
                    "SELECT COUNT(*) FROM achievement_records WHERE uid = ?1",
                    [first_uid],
                    |row| row.get(0),
                )?,
                tx.query_row::<i64, _>(
                    "SELECT COUNT(*) FROM owned_characters WHERE uid = ?1",
                    [first_uid],
                    |row| row.get(0),
                )?,
                tx.query_row::<i64, _>(
                    "SELECT COUNT(*) FROM inventory_snapshots WHERE uid = ?1",
                    [first_uid],
                    |row| row.get(0),
                )?,
                tx.query_row::<i64, _>(
                    "SELECT COUNT(*) FROM account_authorization WHERE uid = ?1",
                    [first_uid],
                    |row| row.get(0),
                )?,
                tx.query_row::<i64, _>(
                    "SELECT COUNT(*) FROM uid_spaces WHERE uid = ?1",
                    [first_uid],
                    |row| row.get(0),
                )?,
                tx.query_row::<i64, _>(
                    "SELECT COUNT(*) FROM uid_history WHERE uid = ?1",
                    [first_uid],
                    |row| row.get(0),
                )?,
            ))
        })?;
        assert_eq!(counts, (1, 1, 1, 1, 1, 1));

        assert_eq!(
            clear(&db, first_uid),
            Err("没有可清空的祈愿记录".to_owned())
        );
        Ok(())
    }

    #[test]
    fn clear_rolls_back_when_backup_fails() -> Result<(), String> {
        let uid = "100000001";
        let db = TempDb::with_uids("genshin-go-wishes-clear-backup", &[uid])?;
        let wish = sample_wish("500", "2025-10-09 08:00:00", "10000002", "神里绫华")?;
        insert_synced(&db, uid, std::slice::from_ref(&wish))?;
        let blocked = db.app_data().bucket_dir(ArchiveBucket::WishBackups);
        fs::write(&blocked, "blocked").map_err(|error| error.to_string())?;
        let error = clear(&db, uid)
            .err()
            .ok_or_else(|| "expected backup failure".to_owned())?;
        assert!(error.starts_with("清空前备份失败："), "unexpected: {error}");
        assert_eq!(load_uid(&db, uid)?, vec![wish]);
        Ok(())
    }

    #[test]
    fn count_records_read_tx_tracks_persisted_wishes() -> Result<(), String> {
        let uid = "100000001";
        let db = TempDb::with_uids("genshin-go-wishes-count", &[uid])?;
        assert_eq!(db.read(|tx| count_records(tx, uid))?, 0);
        let wish = sample_wish("600", "2025-10-09 08:00:00", "10000002", "神里绫华")?;
        insert_synced(&db, uid, &[wish])?;
        assert_eq!(db.read(|tx| count_records(tx, uid))?, 1);
        Ok(())
    }
}
