use super::files::{AppDataDir, random_uuid};
use rusqlite::{Connection, TransactionBehavior};
use std::{fs, path::Path, time::Duration};

pub const SCHEMA_VERSION: u32 = 29;

pub fn database_error(error: &rusqlite::Error) -> String {
    if let rusqlite::Error::SqliteFailure(code, _) = error {
        match code.code {
            rusqlite::ErrorCode::ReadOnly => {
                return "本机数据目录不可写入。请确认目录权限，并用当前 Windows 用户重新启动启动器"
                    .into();
            }
            rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked => {
                return "本机数据正被其他程序占用，请关闭其他启动器窗口后重试".into();
            }
            rusqlite::ErrorCode::DiskFull | rusqlite::ErrorCode::SystemIoFailure => {
                return "本机磁盘空间不足或读写失败，请清理空间后重试".into();
            }
            rusqlite::ErrorCode::DatabaseCorrupt
            | rusqlite::ErrorCode::NotADatabase
            | rusqlite::ErrorCode::CannotOpen => {
                return "本机数据文件损坏或无法打开，可在设置中导出诊断包后重试".into();
            }
            rusqlite::ErrorCode::PermissionDenied => {
                return "没有权限访问本机数据，请检查系统权限后重试".into();
            }
            _ => {}
        }
    }
    log::warn!("本机数据库操作失败：{error}");
    "本机数据读写失败，请稍后重试；若持续失败，可在设置中导出诊断包".into()
}

pub fn configure_connection(db: &Connection, read_only: bool) -> Result<(), String> {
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

pub fn ensure_initialized(app_data: &AppDataDir) -> Result<(), String> {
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
            .execute_batch(crate::schema::WISHES)
            .map_err(|error| database_error(&error))?;
    }
    if version < 7 {
        ensure_authorization_revision(&migration).map_err(|error| database_error(&error))?;
    }
    for (introduced, schema) in [
        (8, crate::schema::ACHIEVEMENTS),
        (9, crate::schema::ROSTER),
        (10, crate::schema::INVENTORY),
        (11, crate::schema::GROWTH),
        (12, crate::schema::GROWTH_WEAPON),
        (13, crate::schema::INVENTORY_COVERAGE),
        (14, crate::schema::PLUGINS_STATE),
        (15, crate::schema::ROSTER_SOURCE),
        (16, crate::schema::GAME_SIGN_IN),
        (17, "DROP TABLE IF EXISTS growth_material_stock;"),
        (18, crate::schema::PLAYTIME),
        (
            19,
            "DROP TABLE IF EXISTS scanner_settings; DROP TABLE IF EXISTS sync_source;",
        ),
        (20, crate::schema::PRESETS),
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
            .execute_batch(crate::schema::PRESETS_GLOBAL_AUTO_WEAR)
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
    if version < 24 {
        migration
            .execute_batch(crate::schema::ACCOUNT_PROFILE_CACHE)
            .map_err(|error| database_error(&error))?;
    }
    if version < 25 {
        migration
            .execute_batch(
                "CREATE TABLE account_authorization_v25 (
                     singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
                     account_id TEXT NOT NULL,
                     uid TEXT NOT NULL,
                     protected_cookie BLOB NOT NULL,
                     protected_community_cookie BLOB,
                     revision TEXT NOT NULL DEFAULT ''
                 );
                 INSERT INTO account_authorization_v25
                     (singleton, account_id, uid, protected_cookie,
                      protected_community_cookie, revision)
                 SELECT singleton, account_id, uid, protected_cookie,
                        protected_community_cookie, revision
                 FROM account_authorization;
                 DROP TABLE account_authorization;
                 ALTER TABLE account_authorization_v25
                     RENAME TO account_authorization;",
            )
            .map_err(|error| database_error(&error))?;
    }
    if version < 26 {
        migration
            .execute_batch(crate::schema::ARTIFACT_ENGINE_CONFIG)
            .map_err(|error| database_error(&error))?;
    }
    if version < 27 {
        ensure_community_sign_in_column(&migration)?;
    }
    if version < 28 {
        migration
            .execute_batch(crate::schema::PLUGIN_SOURCES)
            .map_err(|error| database_error(&error))?;
        migration
            .execute_batch(crate::schema::PLUGIN_LOAD_LOG)
            .map_err(|error| database_error(&error))?;
    }
    if version < 29 {
        migration
            .execute_batch(crate::schema::DAILY_NOTE_CACHE)
            .map_err(|error| database_error(&error))?;
    }
    migration
        .pragma_update(None, "user_version", SCHEMA_VERSION)
        .map_err(|error| database_error(&error))?;
    migration.commit().map_err(|error| database_error(&error))
}

fn ensure_community_sign_in_column(db: &Connection) -> Result<(), String> {
    let has_table = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'game_sign_in_settings')",
            [],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|error| database_error(&error))?;
    if !has_table {
        db.execute_batch(crate::schema::GAME_SIGN_IN)
            .map_err(|error| database_error(&error))?;
    }
    let has_column = db
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM pragma_table_info('game_sign_in_settings')
                WHERE name = 'community_sign_in_enabled'
            )",
            [],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|error| database_error(&error))?;
    if !has_column {
        db.execute_batch(crate::schema::COMMUNITY_SIGN_IN_SETTINGS)
            .map_err(|error| database_error(&error))?;
    }
    Ok(())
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
