use super::{Kind, MaterialCounts, Plan};
use crate::local_db::{DbError, LocalDb, ReadTx, WriteTx};
use rusqlite::params;
use std::collections::BTreeMap;

pub(super) const SCHEMA: &str = "
    CREATE TABLE character_growth_plans (
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        character_key TEXT NOT NULL,
        plan_json TEXT NOT NULL,
        PRIMARY KEY (uid, character_key)
    );
    CREATE TABLE growth_material_stock (
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        material_id INTEGER NOT NULL,
        quantity INTEGER NOT NULL CHECK (quantity >= 0),
        PRIMARY KEY (uid, material_id)
    );";

pub(super) const WEAPON_SCHEMA: &str = "
    CREATE TABLE weapon_growth_plans (
        uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
        weapon_key TEXT NOT NULL,
        plan_json TEXT NOT NULL,
        PRIMARY KEY (uid, weapon_key)
    );";

pub(super) struct Saved {
    pub(super) plans: BTreeMap<String, Plan>,
    pub(super) stock: MaterialCounts,
}

pub(super) fn load(db: &LocalDb, uid: &str, kind: Kind) -> Result<Saved, String> {
    db.read(|tx| {
        Ok(Saved {
            plans: plans(tx, uid, kind)?,
            stock: stock(tx, uid)?,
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

pub(super) fn stock(tx: &ReadTx<'_>, uid: &str) -> Result<MaterialCounts, DbError> {
    tx.query_collect(
        "SELECT material_id, quantity FROM growth_material_stock WHERE uid = ?1",
        [uid],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
}

pub(super) fn save(
    db: &LocalDb,
    uid: &str,
    kind: Kind,
    key: &str,
    plan: Plan,
    stock: &MaterialCounts,
) -> Result<(), String> {
    db.write(|tx| {
        save_plan(tx, uid, kind, key, plan)?;
        save_stock(tx, uid, stock.iter().map(|(&id, &amount)| (id, amount)))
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

pub(super) fn save_stock(
    tx: &WriteTx<'_>,
    uid: &str,
    stock: impl IntoIterator<Item = (i32, u32)>,
) -> Result<(), DbError> {
    let mut upsert = tx.prepare(
        "INSERT INTO growth_material_stock VALUES (?1, ?2, ?3)
         ON CONFLICT(uid, material_id) DO UPDATE SET quantity = excluded.quantity",
    )?;
    for (id, amount) in stock {
        upsert.execute(params![uid, id, amount])?;
    }
    Ok(())
}
