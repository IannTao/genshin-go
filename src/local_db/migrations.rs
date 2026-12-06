use super::files::{AppDataDir, random_uuid};
use rusqlite::{Connection, TransactionBehavior};
use std::{fs, path::Path, time::Duration};

pub(super) const SCHEMA_VERSION: u32 = 23;

pub(super) fn database_error(error: &rusqlite::Error) -> String {
    if let rusqlite::Error::SqliteFailure(code, _) = error
        && code.code == rusqlite::ErrorCode::ReadOnly
    {
        return "本机 SQLite 操作失败：数据库为只读。请确认数据目录可写，并用当前 Windows 用户重新启动启动器"
            .into();
    }
    format!("本机 SQLite 操作失败：{error}")
}

pub(super) fn configure_connection(db: &Connection, read_only: bool) -> Result<(), String> {
    db.busy_timeout(Duration::from_secs(5))
        .map_err(|error| database_error(&error))?;
    db.pragma_update(None, "foreign_keys", true)
        .map_err(|error| database_error(&error))?;
    if read_only {
        db.pragma_update(None, "query_only", true)
            .map_err(|error| database_error(&error))?;
    } else {
        db.pragma_update(None, "secure_delete", true)
            .map_err(|error| database_error(&error))?;
    }
    Ok(())
}

pub(super) fn ensure_initialized(app_data: &AppDataDir) -> Result<(), String> {
    fs::create_dir_all(app_data.root())
        .map_err(|error| format!("无法创建本机数据目录：{error}"))?;
    let database_path = app_data.database_path();
    remove_legacy_multi_account_dpapi_files(&database_path)?;
    let mut db = Connection::open(&database_path).map_err(|error| database_error(&error))?;
    configure_connection(&db, false)?;
    if schema_version(&db)? < SCHEMA_VERSION {
        migrate(&mut db)?;
    }
    Ok(())
}

fn schema_version(db: &Connection) -> Result<u32, String> {
    let version = db
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|error| database_error(&error))?;
    if version > SCHEMA_VERSION {
        return Err("此版本启动器无法读取较新的本机数据库".into());
    }
    Ok(version)
}

fn remove_legacy_multi_account_dpapi_files(database_path: &Path) -> Result<(), String> {
    for filename in ["accounts.dpapi", "accounts-passport.dpapi"] {
        match fs::remove_file(database_path.with_file_name(filename)) {
            Ok(()) => (),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(error) => return Err(format!("无法清除旧版米游社授权（{filename}）：{error}")),
        }
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "one chronological migration block per schema version"
)]
fn migrate(db: &mut Connection) -> Result<(), String> {
    let migration = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| database_error(&error))?;
    let version = schema_version(&migration)?;
    if version < 1 {
        migration
            .execute_batch(
                "
            CREATE TABLE IF NOT EXISTS uid_spaces (uid TEXT NOT NULL PRIMARY KEY);
            CREATE TABLE IF NOT EXISTS active_uid (
                singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
                uid TEXT NOT NULL REFERENCES uid_spaces(uid)
            );
        ",
            )
            .map_err(|error| database_error(&error))?;
    }
    if version < 2 {
        migration
            .execute_batch(
                "
            CREATE TABLE account_authorization (
                singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
                account_id TEXT NOT NULL,
                uid TEXT NOT NULL REFERENCES uid_spaces(uid),
                protected_cookie BLOB NOT NULL
            );
        ",
            )
            .map_err(|error| database_error(&error))?;
    }
    if version < 3 {
        migration
            .execute_batch(
                "
            CREATE TABLE uid_history (
                uid TEXT NOT NULL PRIMARY KEY REFERENCES uid_spaces(uid)
            );
            INSERT INTO uid_history (uid) SELECT uid FROM uid_spaces;
            CREATE TRIGGER initialize_uid_history AFTER INSERT ON uid_spaces BEGIN
                INSERT INTO uid_history (uid) VALUES (NEW.uid);
            END;
        ",
            )
            .map_err(|error| database_error(&error))?;
    }
    if version < 4 {
        let device = random_uuid();
        migration
            .execute_batch(
                "CREATE TABLE passport_device (
                    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
                    device_id TEXT NOT NULL
                );",
            )
            .map_err(|error| database_error(&error))?;
        migration
            .execute(
                "INSERT INTO passport_device (singleton, device_id) VALUES (1, ?1)",
                [device],
            )
            .map_err(|error| database_error(&error))?;
    }
    if version < 5 {
        migration
            .execute_batch(
                "ALTER TABLE account_authorization ADD COLUMN protected_community_cookie BLOB;",
            )
            .map_err(|error| database_error(&error))?;
    }
    if version < 6 {
        migration
            .execute_batch(crate::wishes::SCHEMA)
            .map_err(|error| database_error(&error))?;
    }
    if version < 7 {
        ensure_authorization_revision(&migration).map_err(|error| database_error(&error))?;
    }
    for (introduced, schema) in [
        (8, crate::achievements::SCHEMA),
        (9, crate::roster::SCHEMA),
        (10, crate::inventory::SCHEMA),
        (11, crate::growth::SCHEMA),
        (12, crate::growth::WEAPON_SCHEMA),
        (13, crate::inventory::COVERAGE_SCHEMA),
        (14, crate::plugins::state::SCHEMA),
        (15, crate::roster::SOURCE_SCHEMA),
        (16, crate::game_sign_in::SCHEMA),
        (17, "DROP TABLE IF EXISTS growth_material_stock;"),
        (18, crate::playtime::SCHEMA),
        (
            19,
            "DROP TABLE IF EXISTS scanner_settings; DROP TABLE IF EXISTS sync_source;",
        ),
        (20, crate::presets::SCHEMA),
    ] {
        if version < introduced {
            migration
                .execute_batch(schema)
                .map_err(|error| database_error(&error))?;
        }
    }
    if version < 21 {
        migration
            .execute_batch(
                "ALTER TABLE artifact_preset_slots
                     ADD COLUMN fingerprint TEXT NOT NULL DEFAULT '';
                 ALTER TABLE artifact_preset_results
                     ADD COLUMN affected_json TEXT NOT NULL DEFAULT '[]';",
            )
            .map_err(|error| database_error(&error))?;
    }
    if version < 22 {
        migration
            .execute_batch(crate::presets::GLOBAL_AUTO_WEAR_SCHEMA)
            .map_err(|error| database_error(&error))?;
    }
    if version < 23 {
        migration
            .execute_batch(
                "CREATE TABLE artifact_preset_results_v23 (
                     preset_id INTEGER PRIMARY KEY
                         REFERENCES artifact_presets(id) ON DELETE CASCADE,
                     outcome TEXT NOT NULL
                         CHECK(outcome IN ('complete', 'partial', 'failed', 'conflict')),
                     slots_json TEXT NOT NULL,
                     affected_json TEXT NOT NULL DEFAULT '[]',
                     conflicts_json TEXT NOT NULL DEFAULT '[]',
                     recorded_at INTEGER NOT NULL
                 );
                 INSERT INTO artifact_preset_results_v23
                     (preset_id, outcome, slots_json, affected_json, conflicts_json, recorded_at)
                 SELECT preset_id, outcome, slots_json, affected_json, '[]', recorded_at
                 FROM artifact_preset_results;
                 DROP TABLE artifact_preset_results;
                 ALTER TABLE artifact_preset_results_v23
                     RENAME TO artifact_preset_results;",
            )
            .map_err(|error| database_error(&error))?;
    }
    migration
        .pragma_update(None, "user_version", SCHEMA_VERSION)
        .map_err(|error| database_error(&error))?;
    migration.commit().map_err(|error| database_error(&error))
}

fn ensure_authorization_revision(db: &Connection) -> rusqlite::Result<()> {
    let has_revision = db.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM pragma_table_info('account_authorization')
            WHERE name = 'revision'
        )",
        [],
        |row| row.get::<_, bool>(0),
    )?;
    if !has_revision {
        db.execute_batch(
            "ALTER TABLE account_authorization ADD COLUMN revision TEXT NOT NULL DEFAULT '';
             UPDATE account_authorization SET revision = lower(hex(randomblob(16)));",
        )?;
    }
    Ok(())
}
