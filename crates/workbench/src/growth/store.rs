use super::{Kind, Plan};
use genshin_go_core::local_db::{DbError, LocalDb, ReadTx, WriteTx};
use rusqlite::params;
use std::collections::BTreeMap;

pub(super) struct Saved {
    pub(super) plans: BTreeMap<String, Plan>,
}

pub(super) fn load(db: &LocalDb, uid: &str, kind: Kind) -> Result<Saved, String> {
    db.read(|tx| {
        Ok(Saved {
            plans: plans(tx, uid, kind)?,
        })
    })
}

pub(super) fn plans(
    tx: &ReadTx<'_>,
    uid: &str,
    kind: Kind,
) -> Result<BTreeMap<String, Plan>, DbError> {
    let sql = match kind {
        Kind::Character => {
            "SELECT character_key, plan_json FROM character_growth_plans WHERE uid = ?1"
        }
        Kind::Weapon => "SELECT weapon_key, plan_json FROM weapon_growth_plans WHERE uid = ?1",
    };
    tx.query_try_collect(
        sql,
        [uid],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        |(key, json)| {
            let plan = serde_json::from_str(&json)
                .map_err(|error| format!("无法读取养成计划：{error}"))?;
            Ok((key, plan))
        },
    )
}

pub(super) fn save(
    db: &LocalDb,
    uid: &str,
    kind: Kind,
    key: &str,
    plan: Plan,
) -> Result<(), String> {
    db.write(|tx| save_plan(tx, uid, kind, key, plan))
}

/// Deletes one saved growth plan for the given UID, kind and item key.
pub(super) fn delete(db: &LocalDb, uid: &str, kind: Kind, key: &str) -> Result<(), String> {
    db.write(|tx| {
        let sql = match kind {
            Kind::Character => {
                "DELETE FROM character_growth_plans WHERE uid = ?1 AND character_key = ?2"
            }
            Kind::Weapon => "DELETE FROM weapon_growth_plans WHERE uid = ?1 AND weapon_key = ?2",
        };
        tx.execute(sql, params![uid, key])?;
        Ok(())
    })
}

pub(super) fn save_plan(
    tx: &WriteTx<'_>,
    uid: &str,
    kind: Kind,
    key: &str,
    plan: Plan,
) -> Result<(), DbError> {
    let json =
        serde_json::to_string(&plan).map_err(|error| format!("无法编码养成计划：{error}"))?;
    let sql = match kind {
        Kind::Character => {
            "INSERT INTO character_growth_plans VALUES (?1, ?2, ?3)
            ON CONFLICT(uid, character_key) DO UPDATE SET plan_json = excluded.plan_json"
        }
        Kind::Weapon => {
            "INSERT INTO weapon_growth_plans VALUES (?1, ?2, ?3)
            ON CONFLICT(uid, weapon_key) DO UPDATE SET plan_json = excluded.plan_json"
        }
    };
    tx.execute(sql, params![uid, key, json])?;
    Ok(())
}
