use super::archive::{Group, Wish, encode};
use crate::account_store::{database_error, open};
use crate::native_environment::atomic_write;
use rusqlite::{Connection, TransactionBehavior, params};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Records the target, additions and skipped records approved in an import preview.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ImportPlan {
    /// Identifies the destination UID.
    pub(super) uid: String,
    /// Holds the validated records ready to insert.
    pub(super) additions: Vec<Wish>,
    duplicates: usize,
    conflicts: usize,
}

impl ImportPlan {
    /// Formats the target and import counts for confirmation.
    pub(super) fn summary(&self) -> String {
        format!(
            "导入至 UID {}：新增 {}，重复 {}，冲突 {}",
            self.uid,
            self.additions.len(),
            self.duplicates,
            self.conflicts
        )
    }

    /// Formats the completed write counts and pre-import backup location.
    pub(super) fn result_summary(&self, backup: &Path) -> String {
        format!(
            "已导入 UID {} 的祈愿记录：新增 {}，重复 {}，冲突 {}。导入前备份：{}",
            self.uid,
            self.additions.len(),
            self.duplicates,
            self.conflicts,
            backup.display()
        )
    }

    /// Indicates whether any incoming records conflict and will be skipped.
    pub(super) fn has_conflicts(&self) -> bool {
        self.conflicts > 0
    }

    /// Indicates whether the merge would add any wish records.
    pub(crate) fn has_changes(&self) -> bool {
        !self.additions.is_empty()
    }

    /// Describes the effects of restoring wishes for this UID.
    pub(crate) fn restore_summary(&self) -> String {
        format!(
            "UID {} · 祈愿新增 {}，重复 {}，冲突 {}",
            self.uid,
            self.additions.len(),
            self.duplicates,
            self.conflicts
        )
    }
}

/// Classifies the selected source group against a consistent view of the target UID.
pub(super) fn preview(path: &Path, uid: &str, group: &Group) -> Result<ImportPlan, String> {
    let mut db = open(path)?;
    let read = db.transaction().map_err(|error| database_error(&error))?;
    check_target(&read, uid, group)?;
    Ok(plan(uid, &group.list, &all(&read, uid)?))
}

/// Rechecks the preview, backs up the target history, and inserts all additions atomically.
pub(super) fn import(path: &Path, group: &Group, preview: &ImportPlan) -> Result<PathBuf, String> {
    let mut db = open(path)?;
    let write = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| database_error(&error))?;
    let uid = &preview.uid;
    check_target(&write, uid, group)?;
    let before = all(&write, uid)?;
    let actual = plan(uid, &group.list, &before);
    if actual != *preview {
        return Err("本机祈愿记录已变更，请重新预览".into());
    }
    if !actual.has_changes() {
        return Err("没有可导入的新增记录".into());
    }
    let backup = write_archive(&path.with_file_name("wish-backups"), uid, &before)
        .map_err(|error| format!("导入前备份失败：{error}"))?;
    insert(&write, &actual)?;
    write.commit().map_err(|error| database_error(&error))?;
    Ok(backup)
}

/// Inserts the additions from the merge into the caller's transaction.
pub(crate) fn insert(db: &Connection, plan: &ImportPlan) -> Result<(), String> {
    let mut insert = db
        .prepare(
            "INSERT INTO wish_records (uid, record_id, drawn_at, record_json)
             VALUES (?1, ?2, ?3, ?4)",
        )
        .map_err(|error| database_error(&error))?;
    for wish in &plan.additions {
        let json = serde_json::to_string(wish).map_err(|error| error.to_string())?;
        insert
            .execute(params![plan.uid, wish.id, wish.time, json])
            .map_err(|error| database_error(&error))?;
    }
    Ok(())
}

fn check_target(db: &Connection, uid: &str, group: &Group) -> Result<(), String> {
    if group.uid.as_deref().is_some_and(|source| source != uid) {
        return Err("必须导入文件所声明的 UID 数据空间".into());
    }
    let found: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM uid_history WHERE uid = ?1)",
            [uid],
            |row| row.get(0),
        )
        .map_err(|error| database_error(&error))?;
    if !found {
        return Err("该 UID 数据空间不存在，请先创建".into());
    }
    Ok(())
}

/// Classifies incoming wishes by ID using the existing records for the same UID.
pub(crate) fn plan(uid: &str, incoming: &[Wish], before: &[Wish]) -> ImportPlan {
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

/// Reads all stored draws for a UID from the caller's database view.
pub(crate) fn all(db: &Connection, uid: &str) -> Result<Vec<Wish>, String> {
    records(db, uid, -1, 0)
}

/// Reads all stored draws for a UID in newest-first order.
pub(super) fn load_uid(path: &Path, uid: &str) -> Result<Vec<Wish>, String> {
    all(&open(path)?, uid)
}

fn records(db: &Connection, uid: &str, limit: i64, offset: i64) -> Result<Vec<Wish>, String> {
    let mut select = db
        .prepare(
            "SELECT record_json FROM wish_records WHERE uid = ?1
         ORDER BY drawn_at DESC, length(record_id) DESC, record_id DESC LIMIT ?2 OFFSET ?3",
        )
        .map_err(|error| database_error(&error))?;
    select
        .query_map(params![uid, limit, offset], |row| row.get::<_, String>(0))
        .map_err(|error| database_error(&error))?
        .map(|json| {
            let json = json.map_err(|error| database_error(&error))?;
            serde_json::from_str(&json).map_err(|error| format!("读取保存的祈愿记录失败：{error}"))
        })
        .collect()
}

/// Writes the selected UID's complete wish history to a new UIGF archive.
pub(super) fn export(path: &Path, uid: &str, folder: &Path) -> Result<PathBuf, String> {
    let list = all(&open(path)?, uid)?;
    write_archive(folder, uid, &list)
}

fn write_archive(folder: &Path, uid: &str, list: &[Wish]) -> Result<PathBuf, String> {
    let unique = windows::core::GUID::new().map_err(|_| "无法生成祈愿档案文件名")?;
    let file = folder.join(format!("UIGF-{uid}-{unique:?}.json"));
    atomic_write(&file, &encode(uid, list)?)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account_store::select_uid;
    use crate::wishes::archive::Archive;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Result<Self, String> {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos());
            let dir = std::env::temp_dir().join(format!(
                "genshin-go-wish-store-{name}-{}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
            Ok(Self(dir))
        }

        fn db(&self) -> PathBuf {
            self.0.join("launcher.sqlite3")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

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
        let dir = TempDir::new("exchange")?;
        let db = dir.db();
        let uid1 = "100000001";
        let uid2 = "100000002";
        select_uid(&db, uid1, true)?;
        select_uid(&db, uid2, true)?;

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

        let export_dir = dir.0.join("wish-exports");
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
        let dir = TempDir::new("rollback")?;
        let db = dir.db();
        let uid = "100000001";
        select_uid(&db, uid, true)?;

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

        // Block wish-backups by creating a file at its path.
        fs::write(dir.0.join("wish-backups"), "blocked").map_err(|error| error.to_string())?;
        let plan_a = preview(&db, uid, &group_a)?;
        let err = import(&db, &group_a, &plan_a)
            .err()
            .ok_or("expected backup failure")?;
        assert!(
            err.starts_with("导入前备份失败："),
            "unexpected error: {err}"
        );
        assert_eq!(load_uid(&db, uid)?, []);

        fs::remove_file(dir.0.join("wish-backups")).map_err(|error| error.to_string())?;
        let plan_b = preview(&db, uid, &group_b)?;
        let _ = import(&db, &group_a, &plan_a)?;
        let stale = import(&db, &group_b, &plan_b)
            .err()
            .ok_or("expected stale preview error")?;
        assert_eq!(stale, "本机祈愿记录已变更，请重新预览");
        assert_eq!(load_uid(&db, uid)?.len(), 1);
        Ok(())
    }
}
