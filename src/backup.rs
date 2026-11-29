#[cfg(test)]
mod tests;
mod ui;

use crate::achievements::{archive::Archive, archive::Record, store as achievements};
use crate::archive_json::{Object, object_list};
use crate::growth::backup as growth;
use crate::inventory::backup as inventory;
use crate::local_db::{ArchiveBucket, DbError, LocalDb, ReadTx};
use crate::profile::{Profile, validate_uid};
use crate::role_data::{RoleDataChanges, RoleDataRevisions};
use crate::wishes::{archive::Wish, store as wishes};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn section(
    db: Result<LocalDb, String>,
    profile: nsh_core::prelude::Signal<Profile>,
    revisions: RoleDataRevisions,
) -> nsh_core::prelude::View {
    ui::section(db, profile, revisions)
}

const VERSION: u32 = 2;

#[derive(Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Format {
    GenshinGoBackup,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Backup {
    format: Format,
    version: u32,
    #[serde(deserialize_with = "object_list")]
    uids: Vec<UidBackup>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct UidBackup {
    uid: String,
    #[serde(deserialize_with = "object_list")]
    wishes: Vec<Wish>,
    #[serde(deserialize_with = "object_list")]
    achievements: Vec<Record>,
    #[serde(default)]
    growth: growth::Data,
    #[serde(default)]
    inventory: inventory::Data,
}

impl Backup {
    fn read(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|error| format!("无法读取整体备份：{error}"))?;
        let Object(mut backup): Object<Self> =
            serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
                .map_err(|error| format!("整体备份格式无效：{error}"))?;
        if !matches!(backup.version, 1 | VERSION) {
            return Err(format!("不支持整体备份版本 {}", backup.version));
        }
        let mut uids = BTreeSet::new();
        for entry in &mut backup.uids {
            validate_uid(&entry.uid).map_err(|_| format!("整体备份中的 UID {} 无效", entry.uid))?;
            if !uids.insert(entry.uid.clone()) {
                return Err(format!("整体备份中的 UID {} 重复", entry.uid));
            }
            if backup.version == 1 && !(entry.growth.is_empty() && entry.inventory.is_empty()) {
                return Err("第 1 版整体备份仅支持祈愿记录和成就进度".into());
            }
            entry
                .growth
                .validate()
                .and_then(|()| entry.inventory.validate(&entry.uid))
                .map_err(|error| format!("UID {}：{error}", entry.uid))?;
            for (index, wish) in entry.wishes.iter_mut().enumerate() {
                wish.normalize(0).map_err(|error| {
                    format!(
                        "UID {} 的第 {} 条祈愿记录无效：{error}",
                        entry.uid,
                        index + 1
                    )
                })?;
            }
        }
        backup.uids.sort_by(|left, right| left.uid.cmp(&right.uid));
        Ok(backup)
    }

    fn capture(tx: &ReadTx<'_>) -> Result<Self, DbError> {
        let uids = tx
            .list_uids()?
            .into_iter()
            .map(|uid| {
                Ok(UidBackup {
                    wishes: wishes::all(tx, &uid)?,
                    achievements: achievements::load_records(tx, &uid)?,
                    growth: growth::Data::capture(tx, &uid)?,
                    inventory: inventory::Data::capture(tx, &uid)?,
                    uid,
                })
            })
            .collect::<Result<_, DbError>>()?;
        Ok(Self {
            format: Format::GenshinGoBackup,
            version: VERSION,
            uids,
        })
    }
}

fn export(db: &LocalDb) -> Result<PathBuf, String> {
    let backup = db.read(Backup::capture)?;
    let bytes = serde_json::to_vec_pretty(&backup).map_err(|error| error.to_string())?;
    db.app_data()
        .write_bucket_archive(ArchiveBucket::UidBackups, "Genshin-Go", "json", &bytes)
}

#[derive(PartialEq, Eq)]
struct UidRestore {
    uid: String,
    create: bool,
    wishes: wishes::ImportPlan,
    achievements: achievements::Preview,
    growth: growth::Restore,
    inventory: inventory::Restore,
}

impl UidRestore {
    fn has_changes(&self, choices: Option<&growth::Choices>) -> bool {
        self.create
            || self.wishes.has_changes()
            || self.achievements.has_changes()
            || self.growth.has_changes(choices)
            || self.inventory.has_additions()
    }

    fn summaries(&self) -> impl Iterator<Item = String> + '_ {
        [
            self.wishes.restore_summary(),
            self.achievements.restore_summary(),
        ]
        .into_iter()
        .chain(self.growth.summaries(&self.uid))
        .chain(self.inventory.summaries(&self.uid))
    }
}

struct RestorePreview {
    source: Backup,
    entries: Vec<UidRestore>,
}

type Choices = BTreeMap<String, growth::Choices>;

impl RestorePreview {
    fn choices_complete(&self, choices: &Choices) -> bool {
        self.entries
            .iter()
            .all(|entry| entry.growth.choices_complete(choices.get(&entry.uid)))
    }

    fn has_changes(&self, choices: &Choices) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.has_changes(choices.get(&entry.uid)))
    }
}

/// Paths and state produced by one applied restore.
pub(crate) struct RestoreOutcome {
    pub(crate) backup: PathBuf,
    pub(crate) profile: Profile,
    pub(crate) changes: RoleDataChanges,
}

fn plan(source: &Backup, local: &Backup) -> Vec<UidRestore> {
    let existing: BTreeMap<_, _> = local.uids.iter().map(|entry| (&entry.uid, entry)).collect();
    let empty_growth = growth::Data::default();
    let empty_inventory = inventory::Data::default();
    source
        .uids
        .iter()
        .map(|entry| {
            let before = existing.get(&entry.uid);
            let progress = Archive::from_records(None, entry.achievements.iter().copied());
            UidRestore {
                uid: entry.uid.clone(),
                create: before.is_none(),
                wishes: wishes::plan(
                    &entry.uid,
                    &entry.wishes,
                    before.map_or(&[], |saved| saved.wishes.as_slice()),
                ),
                achievements: achievements::plan(
                    &entry.uid,
                    &progress,
                    before.map_or_else(Vec::new, |saved| saved.achievements.clone()),
                ),
                growth: entry
                    .growth
                    .plan(before.map_or(&empty_growth, |saved| &saved.growth)),
                inventory: entry
                    .inventory
                    .plan(before.map_or(&empty_inventory, |saved| &saved.inventory)),
            }
        })
        .collect()
}

fn preview(db: &LocalDb, file: &Path) -> Result<RestorePreview, String> {
    let source = Backup::read(file)?;
    let local = db.read(Backup::capture)?;
    let entries = plan(&source, &local);
    Ok(RestorePreview { source, entries })
}

fn restore(
    db: &LocalDb,
    preview: &RestorePreview,
    choices: &Choices,
) -> Result<RestoreOutcome, String> {
    db.write(|tx| {
        let before = Backup::capture(tx)?;
        let entries = plan(&preview.source, &before);
        if entries != preview.entries {
            return Err(DbError::from("本机 UID 记录已变更，请重新预览"));
        }
        if !preview.choices_complete(choices) {
            return Err(DbError::from("请先为每项冲突选择要保留的版本"));
        }
        if !preview.has_changes(choices) {
            return Err(DbError::from("没有需要恢复的变更"));
        }
        let bytes = serde_json::to_vec_pretty(&before).map_err(|error| error.to_string())?;
        let backup = tx
            .write_backup(ArchiveBucket::UidBackups, "Genshin-Go", "json", &bytes)
            .map_err(|error| format!("恢复前备份失败：{error}"))?;
        let mut changes = RoleDataChanges::none();
        for (entry, source) in entries.iter().zip(&preview.source.uids) {
            let selected = choices.get(&entry.uid);
            if !entry.has_changes(selected) {
                continue;
            }
            changes.wishes |= entry.wishes.has_changes();
            changes.achievements |= entry.achievements.has_changes();
            changes.growth |= entry.growth.has_changes(selected);
            changes.inventory |= entry.inventory.has_additions();
            if entry.create {
                tx.ensure_uid_space(&entry.uid)?;
            }
            wishes::insert(tx, &entry.wishes)?;
            achievements::apply(tx, &entry.achievements)?;
            entry.growth.apply(tx, &entry.uid, selected)?;
            source.inventory.apply(tx, &entry.uid, &entry.inventory)?;
        }
        if let Some(first) = entries.first() {
            tx.ensure_active_uid(&first.uid)?;
        }
        let profile = tx.snapshot()?;
        Ok(RestoreOutcome {
            backup,
            profile,
            changes,
        })
    })
}
