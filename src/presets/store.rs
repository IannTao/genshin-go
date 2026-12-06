use super::{
    AutoWear, AutoWearSummary, Automation, GlobalAutoWear, Preset, PresetDraft, PresetSlotBinding,
    Slot, WearOutcome, WearResult,
};
use crate::local_db::{DbError, LocalDb, ReadTx, WriteTx};
use rusqlite::params;
use std::collections::HashSet;

pub(super) const SCHEMA: &str = "
    CREATE TABLE artifact_presets (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        character_guid TEXT NOT NULL,
        config_id TEXT NOT NULL,
        character_name TEXT NOT NULL,
        name TEXT NOT NULL,
        created_at INTEGER NOT NULL DEFAULT (unixepoch()),
        updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
        UNIQUE (uid, character_guid, name)
    );
    CREATE INDEX artifact_presets_character
        ON artifact_presets (uid, character_guid);
    CREATE TABLE artifact_preset_slots (
        preset_id INTEGER NOT NULL REFERENCES artifact_presets(id) ON DELETE CASCADE,
        slot TEXT NOT NULL CHECK(slot IN ('flower', 'plume', 'sands', 'goblet', 'circlet')),
        instance_guid TEXT NOT NULL,
        set_key TEXT NOT NULL,
        rarity INTEGER NOT NULL CHECK(rarity BETWEEN 1 AND 5),
        level INTEGER NOT NULL CHECK(level BETWEEN 0 AND 20),
        main_stat_key TEXT NOT NULL,
        PRIMARY KEY (preset_id, slot),
        UNIQUE (preset_id, instance_guid)
    );
    CREATE INDEX artifact_preset_slots_instance
        ON artifact_preset_slots (instance_guid);
    CREATE TABLE artifact_preset_automation (
        preset_id INTEGER PRIMARY KEY REFERENCES artifact_presets(id) ON DELETE CASCADE,
        enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0, 1)),
        scene_ids TEXT NOT NULL DEFAULT '[]',
        team_members TEXT NOT NULL DEFAULT '[]'
    );
    CREATE TABLE artifact_preset_results (
        preset_id INTEGER PRIMARY KEY REFERENCES artifact_presets(id) ON DELETE CASCADE,
        outcome TEXT NOT NULL CHECK(outcome IN ('complete', 'partial', 'failed')),
        slots_json TEXT NOT NULL,
        recorded_at INTEGER NOT NULL
    );
    CREATE TABLE artifact_auto_wear (
        uid TEXT NOT NULL PRIMARY KEY REFERENCES uid_history(uid) ON DELETE CASCADE,
        enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0, 1)),
        risk_confirmed INTEGER NOT NULL DEFAULT 0 CHECK(risk_confirmed IN (0, 1))
    );";

pub(super) const GLOBAL_AUTO_WEAR_SCHEMA: &str = "
    CREATE TABLE artifact_auto_wear_global (
        singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
        enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0, 1)),
        risk_confirmed INTEGER NOT NULL DEFAULT 0 CHECK(risk_confirmed IN (0, 1)),
        last_result_json TEXT NOT NULL DEFAULT ''
    );
    INSERT INTO artifact_auto_wear_global (singleton, enabled, risk_confirmed, last_result_json)
    VALUES (1, 0, 0, '');";

struct PresetRow {
    id: i64,
    uid: String,
    character_guid: String,
    config_id: String,
    character_name: String,
    name: String,
}

/// Inserts a preset and its non-empty slot bindings.
pub(crate) fn save_preset(db: &LocalDb, draft: &PresetDraft) -> Result<i64, String> {
    let name = draft.name.trim();
    if name.is_empty() {
        return Err("请输入圣遗物预设名称".into());
    }
    if draft.character_guid.trim().is_empty() {
        return Err("圣遗物预设缺少角色实例".into());
    }
    if draft.config_id.trim().is_empty() {
        return Err("圣遗物预设缺少角色配置标识".into());
    }
    if draft.character_name.trim().is_empty() {
        return Err("圣遗物预设缺少角色名称".into());
    }
    validate_slots(&draft.slots)?;
    let uid = draft.uid.as_str();
    let character_guid = draft.character_guid.trim();
    let config_id = draft.config_id.trim();
    let character_name = draft.character_name.trim();
    db.write(|tx| {
        tx.ensure_uid_space(uid)?;
        let duplicate: bool = tx.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM artifact_presets
                WHERE uid = ?1 AND character_guid = ?2 AND name = ?3
            )",
            params![uid, character_guid, name],
            |row| row.get(0),
        )?;
        if duplicate {
            return Err("同一角色下已存在同名圣遗物预设".into());
        }
        tx.execute(
            "INSERT INTO artifact_presets (uid, character_guid, config_id, character_name, name)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![uid, character_guid, config_id, character_name, name],
        )?;
        let preset_id = tx.last_insert_rowid();
        insert_slots(tx, preset_id, &draft.slots)?;
        Ok(preset_id)
    })
}

/// Renames one preset owned by `uid` and replaces every slot binding.
pub(crate) fn update_preset(
    db: &LocalDb,
    uid: &str,
    preset_id: i64,
    name: &str,
    slots: &[PresetSlotBinding],
) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("请输入圣遗物预设名称".into());
    }
    validate_slots(slots)?;
    db.write(|tx| {
        ensure_preset(tx, uid, preset_id)?;
        let character_guid: String = tx.query_row(
            "SELECT character_guid FROM artifact_presets WHERE id = ?1 AND uid = ?2",
            params![preset_id, uid],
            |row| row.get(0),
        )?;
        let duplicate: bool = tx.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM artifact_presets
                WHERE uid = ?1 AND character_guid = ?2 AND name = ?3 AND id <> ?4
            )",
            params![uid, character_guid, name, preset_id],
            |row| row.get(0),
        )?;
        if duplicate {
            return Err("同一角色下已存在同名圣遗物预设".into());
        }
        tx.execute(
            "UPDATE artifact_presets SET name = ?3, updated_at = unixepoch()
             WHERE id = ?1 AND uid = ?2",
            params![preset_id, uid, name],
        )?;
        tx.execute(
            "DELETE FROM artifact_preset_slots WHERE preset_id = ?1",
            [preset_id],
        )?;
        insert_slots(tx, preset_id, slots)?;
        Ok(())
    })
}

/// Replaces every slot binding of one preset owned by `uid`.
pub(crate) fn replace_slots(
    db: &LocalDb,
    uid: &str,
    preset_id: i64,
    slots: &[PresetSlotBinding],
) -> Result<(), String> {
    validate_slots(slots)?;
    db.write(|tx| {
        ensure_preset(tx, uid, preset_id)?;
        tx.execute(
            "DELETE FROM artifact_preset_slots WHERE preset_id = ?1",
            [preset_id],
        )?;
        insert_slots(tx, preset_id, slots)?;
        tx.execute(
            "UPDATE artifact_presets SET updated_at = unixepoch() WHERE id = ?1",
            [preset_id],
        )?;
        Ok(())
    })
}

/// Deletes one preset owned by `uid`; bindings, automation, and results cascade.
pub(crate) fn delete_preset(db: &LocalDb, uid: &str, preset_id: i64) -> Result<(), String> {
    db.write(|tx| {
        let deleted = tx.execute(
            "DELETE FROM artifact_presets WHERE id = ?1 AND uid = ?2",
            params![preset_id, uid],
        )?;
        if deleted == 0 {
            return Err("圣遗物预设不存在".into());
        }
        Ok(())
    })
}

/// Loads one preset owned by `uid`.
pub(crate) fn read_preset(
    db: &LocalDb,
    uid: &str,
    preset_id: i64,
) -> Result<Option<Preset>, String> {
    db.read(|tx| {
        load_presets(tx, uid, None).map(|mut presets| {
            presets.retain(|preset| preset.id == preset_id);
            presets.pop()
        })
    })
}

/// Loads every preset saved for `uid`.
pub(crate) fn list_presets(db: &LocalDb, uid: &str) -> Result<Vec<Preset>, String> {
    db.read(|tx| load_presets(tx, uid, None))
}

/// Loads the presets belonging to one character instance.
pub(crate) fn list_character_presets(
    db: &LocalDb,
    uid: &str,
    character_guid: &str,
) -> Result<Vec<Preset>, String> {
    db.read(|tx| load_presets(tx, uid, Some(character_guid)))
}

/// Upserts the automatic wear configuration of one preset.
pub(crate) fn save_automation(
    db: &LocalDb,
    uid: &str,
    preset_id: i64,
    automation: &Automation,
) -> Result<(), String> {
    let scenes = encode_strings(&automation.scene_ids, "场景条件")?;
    let team = encode_strings(&automation.team_members, "队伍条件")?;
    db.write(|tx| {
        ensure_preset(tx, uid, preset_id)?;
        tx.execute(
            "INSERT INTO artifact_preset_automation (preset_id, enabled, scene_ids, team_members)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(preset_id) DO UPDATE SET
                 enabled = excluded.enabled,
                 scene_ids = excluded.scene_ids,
                 team_members = excluded.team_members",
            params![preset_id, automation.enabled, scenes, team],
        )?;
        Ok(())
    })
}

/// Upserts the last wear result of one preset.
pub(crate) fn save_result(
    db: &LocalDb,
    uid: &str,
    preset_id: i64,
    result: &WearResult,
) -> Result<(), String> {
    let slots = serde_json::to_string(&result.slots)
        .map_err(|error| format!("无法保存圣遗物穿戴结果：{error}"))?;
    let affected = serde_json::to_string(&result.affected_characters)
        .map_err(|error| format!("无法保存圣遗物穿戴结果：{error}"))?;
    let conflicts = serde_json::to_string(&result.conflicts)
        .map_err(|error| format!("无法保存圣遗物穿戴结果：{error}"))?;
    let outcome = result.outcome.key();
    db.write(|tx| {
        ensure_preset(tx, uid, preset_id)?;
        tx.execute(
            "INSERT INTO artifact_preset_results
                 (preset_id, outcome, slots_json, affected_json, conflicts_json, recorded_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(preset_id) DO UPDATE SET
                 outcome = excluded.outcome,
                 slots_json = excluded.slots_json,
                 affected_json = excluded.affected_json,
                 conflicts_json = excluded.conflicts_json,
                 recorded_at = excluded.recorded_at",
            params![
                preset_id,
                outcome,
                slots,
                affected,
                conflicts,
                result.recorded_at
            ],
        )?;
        Ok(())
    })
}

/// Loads the automatic wear switch and risk confirmation for `uid`.
pub(crate) fn auto_wear(db: &LocalDb, uid: &str) -> Result<AutoWear, String> {
    db.read(|tx| {
        Ok(tx
            .query_optional(
                "SELECT enabled, risk_confirmed FROM artifact_auto_wear WHERE uid = ?1",
                [uid],
                |row| {
                    Ok(AutoWear {
                        enabled: row.get(0)?,
                        risk_confirmed: row.get(1)?,
                    })
                },
            )?
            .unwrap_or_default())
    })
}

/// Saves the automatic wear switch and risk confirmation for `uid`.
pub(crate) fn save_auto_wear(db: &LocalDb, uid: &str, settings: AutoWear) -> Result<(), String> {
    db.write(|tx| {
        tx.ensure_uid_space(uid)?;
        tx.execute(
            "INSERT INTO artifact_auto_wear (uid, enabled, risk_confirmed)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(uid) DO UPDATE SET
                 enabled = excluded.enabled,
                 risk_confirmed = excluded.risk_confirmed",
            params![uid, settings.enabled, settings.risk_confirmed],
        )?;
        Ok(())
    })
}

/// Loads the machine-wide automatic wear switch, risk confirmation, and latest summary.
pub(crate) fn global_auto_wear(db: &LocalDb) -> Result<GlobalAutoWear, String> {
    db.read(|tx| {
        let row = tx.query_optional(
            "SELECT enabled, risk_confirmed, last_result_json
             FROM artifact_auto_wear_global
             WHERE singleton = 1",
            [],
            |row| {
                Ok((
                    row.get::<_, bool>(0)?,
                    row.get::<_, bool>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )?;
        let Some((enabled, risk_confirmed, last_json)) = row else {
            return Ok(GlobalAutoWear::default());
        };
        let last_summary = if last_json.trim().is_empty() {
            None
        } else {
            Some(
                serde_json::from_str::<AutoWearSummary>(&last_json)
                    .map_err(|_| DbError::from("本机自动换装结果记录无效"))?,
            )
        };
        Ok(GlobalAutoWear {
            enabled,
            risk_confirmed,
            last_summary,
        })
    })
}

/// Saves the machine-wide automatic wear switch and risk confirmation without overwriting the last summary.
pub(crate) fn save_global_auto_wear(db: &LocalDb, settings: AutoWear) -> Result<(), String> {
    db.write(|tx| {
        tx.execute(
            "INSERT INTO artifact_auto_wear_global (singleton, enabled, risk_confirmed, last_result_json)
             VALUES (1, ?1, ?2, '')
             ON CONFLICT(singleton) DO UPDATE SET
                 enabled = excluded.enabled,
                 risk_confirmed = excluded.risk_confirmed",
            params![settings.enabled, settings.risk_confirmed],
        )?;
        Ok(())
    })
}

/// Persists the latest machine-wide automatic wear summary for display on the home card.
pub(crate) fn save_global_auto_wear_summary(
    db: &LocalDb,
    summary: Option<&AutoWearSummary>,
) -> Result<(), String> {
    let encoded = match summary {
        Some(summary) => serde_json::to_string(summary)
            .map_err(|error| format!("无法保存自动换装结果：{error}"))?,
        None => String::new(),
    };
    db.write(|tx| {
        tx.execute(
            "INSERT INTO artifact_auto_wear_global (singleton, enabled, risk_confirmed, last_result_json)
             VALUES (1, 0, 0, ?1)
             ON CONFLICT(singleton) DO UPDATE SET
                 last_result_json = excluded.last_result_json",
            [encoded],
        )?;
        Ok(())
    })
}

/// Deletes every stored preset and automatic wear setting belonging to `uid`.
///
/// Deleting the UID history already cascades these rows through SQLite foreign keys; this entry
/// is for callers that need to reset one UID's presets without touching its other history.
pub(crate) fn clear_uid(db: &LocalDb, uid: &str) -> Result<(), String> {
    db.write(|tx| {
        tx.execute("DELETE FROM artifact_presets WHERE uid = ?1", [uid])?;
        tx.execute("DELETE FROM artifact_auto_wear WHERE uid = ?1", [uid])?;
        Ok(())
    })
}

fn validate_slots(slots: &[PresetSlotBinding]) -> Result<(), String> {
    if slots.is_empty() {
        return Err("圣遗物预设至少需要绑定一件圣遗物".into());
    }
    let mut positions = HashSet::new();
    let mut instances = HashSet::new();
    for binding in slots {
        if binding.instance_guid.trim().is_empty()
            || binding.set_key.trim().is_empty()
            || binding.main_stat_key.trim().is_empty()
            || !(1..=5).contains(&binding.rarity)
            || binding.level > 20
        {
            return Err("圣遗物绑定记录无效".into());
        }
        if !positions.insert(binding.slot) {
            return Err("同一部位不能绑定多件圣遗物".into());
        }
        if !instances.insert(binding.instance_guid.as_str()) {
            return Err("同一件圣遗物不能绑定到同一个预设的两个部位".into());
        }
    }
    Ok(())
}

fn insert_slots(
    tx: &WriteTx<'_>,
    preset_id: i64,
    slots: &[PresetSlotBinding],
) -> Result<(), DbError> {
    for slot in Slot::ALL {
        let Some(binding) = slots.iter().find(|binding| binding.slot == slot) else {
            continue;
        };
        tx.execute(
            "INSERT INTO artifact_preset_slots
                 (preset_id, slot, instance_guid, fingerprint, set_key, rarity, level, main_stat_key)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                preset_id,
                slot.key(),
                binding.instance_guid.trim(),
                binding.fingerprint.trim(),
                binding.set_key.trim(),
                binding.rarity,
                binding.level,
                binding.main_stat_key.trim(),
            ],
        )?;
    }
    Ok(())
}

fn ensure_preset(tx: &WriteTx<'_>, uid: &str, preset_id: i64) -> Result<(), DbError> {
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM artifact_presets WHERE id = ?1 AND uid = ?2)",
        params![preset_id, uid],
        |row| row.get(0),
    )?;
    if exists {
        Ok(())
    } else {
        Err("圣遗物预设不存在".into())
    }
}

fn encode_strings(values: &[String], label: &str) -> Result<String, String> {
    serde_json::to_string(values).map_err(|error| format!("无法保存{label}：{error}"))
}

fn load_presets(
    tx: &ReadTx<'_>,
    uid: &str,
    character_guid: Option<&str>,
) -> Result<Vec<Preset>, DbError> {
    let rows: Vec<PresetRow> = if let Some(character_guid) = character_guid {
        tx.query_vec(
            "SELECT id, uid, character_guid, config_id, character_name, name
             FROM artifact_presets
             WHERE uid = ?1 AND character_guid = ?2
             ORDER BY created_at, id",
            params![uid, character_guid],
            preset_row,
        )?
    } else {
        tx.query_vec(
            "SELECT id, uid, character_guid, config_id, character_name, name
             FROM artifact_presets
             WHERE uid = ?1
             ORDER BY created_at, id",
            [uid],
            preset_row,
        )?
    };
    rows.into_iter().map(|row| hydrate(tx, row)).collect()
}

fn preset_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PresetRow> {
    Ok(PresetRow {
        id: row.get(0)?,
        uid: row.get(1)?,
        character_guid: row.get(2)?,
        config_id: row.get(3)?,
        character_name: row.get(4)?,
        name: row.get(5)?,
    })
}

fn hydrate(tx: &ReadTx<'_>, row: PresetRow) -> Result<Preset, DbError> {
    let slots = load_slots(tx, row.id)?;
    let automation = tx
        .query_optional(
            "SELECT enabled, scene_ids, team_members FROM artifact_preset_automation
             WHERE preset_id = ?1",
            [row.id],
            |row| {
                Ok((
                    row.get::<_, bool>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )?
        .map(|(enabled, scenes, team)| {
            Ok::<_, DbError>(Automation {
                enabled,
                scene_ids: serde_json::from_str(&scenes)
                    .map_err(|_| DbError::from("本机圣遗物预设场景条件无效"))?,
                team_members: serde_json::from_str(&team)
                    .map_err(|_| DbError::from("本机圣遗物预设队伍条件无效"))?,
            })
        })
        .transpose()?
        .unwrap_or_default();
    let result = tx
        .query_optional(
            "SELECT outcome, slots_json, affected_json, conflicts_json, recorded_at
             FROM artifact_preset_results
             WHERE preset_id = ?1",
            [row.id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            },
        )?
        .map(|(outcome, slots, affected, conflicts, recorded_at)| {
            Ok::<_, DbError>(WearResult {
                outcome: WearOutcome::from_key(&outcome)
                    .ok_or_else(|| DbError::from("本机圣遗物穿戴结果无效"))?,
                slots: serde_json::from_str(&slots)
                    .map_err(|_| DbError::from("本机圣遗物穿戴结果无效"))?,
                affected_characters: serde_json::from_str(&affected)
                    .map_err(|_| DbError::from("本机圣遗物穿戴结果无效"))?,
                conflicts: serde_json::from_str(&conflicts)
                    .map_err(|_| DbError::from("本机圣遗物穿戴结果无效"))?,
                recorded_at,
            })
        })
        .transpose()?;
    Ok(Preset {
        id: row.id,
        uid: row.uid,
        character_guid: row.character_guid,
        config_id: row.config_id,
        character_name: row.character_name,
        name: row.name,
        slots,
        automation,
        result,
    })
}

fn load_slots(tx: &ReadTx<'_>, preset_id: i64) -> Result<Vec<PresetSlotBinding>, DbError> {
    let mut bindings: Vec<PresetSlotBinding> = tx.query_try_collect(
        "SELECT slot, instance_guid, fingerprint, set_key, rarity, level, main_stat_key
         FROM artifact_preset_slots WHERE preset_id = ?1",
        [preset_id],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, u8>(4)?,
                row.get::<_, u8>(5)?,
                row.get::<_, String>(6)?,
            ))
        },
        |(slot, instance_guid, fingerprint, set_key, rarity, level, main_stat_key)| {
            let slot =
                Slot::from_key(&slot).ok_or_else(|| DbError::from("本机圣遗物预设部位无效"))?;
            Ok(PresetSlotBinding {
                slot,
                instance_guid,
                fingerprint,
                set_key,
                rarity,
                level,
                main_stat_key,
            })
        },
    )?;
    bindings.sort_by_key(|binding| binding.slot);
    Ok(bindings)
}
