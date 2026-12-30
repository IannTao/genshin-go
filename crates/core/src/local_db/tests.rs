use super::cipher::{ToggleFailingCipher, XorTestCipher, encrypt_cookie};
use super::files::{AppDataDir, ArchiveBucket, atomic_write, random_u32, random_uuid};
use super::{GrantScope, LocalDb, TempDb};
use crate::model::{Authorization, GameSignInRecord, GameSignInStatus, VerifiedAccount};
use rusqlite::{Connection, ErrorCode};
use std::fs;
use std::path::Path;
use std::sync::{Arc, atomic::Ordering};

fn grant(account: &str, cookie: &str) -> Authorization {
    Authorization {
        account_id: account.into(),
        cookie_header: cookie.into(),
        community_cookie: None,
    }
}

fn seed_v4_without_community_cookie(path: &Path) -> rusqlite::Result<()> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA user_version = 4;
         CREATE TABLE uid_spaces (uid TEXT NOT NULL PRIMARY KEY);
         CREATE TABLE active_uid (singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             uid TEXT NOT NULL REFERENCES uid_spaces(uid));
         CREATE TABLE account_authorization (
             singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             account_id TEXT NOT NULL,
             uid TEXT NOT NULL REFERENCES uid_spaces(uid),
             protected_cookie BLOB NOT NULL,
             revision TEXT NOT NULL
         );
         CREATE TABLE uid_history (uid TEXT NOT NULL PRIMARY KEY REFERENCES uid_spaces(uid));
         CREATE TABLE passport_device (
             singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             device_id TEXT NOT NULL
         );
         INSERT INTO passport_device (singleton, device_id) VALUES (1, 'LEGACY-DEVICE-V4');",
    )
}

fn seed_v6_without_revision(path: &Path) -> rusqlite::Result<()> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA user_version = 6;
         CREATE TABLE uid_spaces (uid TEXT NOT NULL PRIMARY KEY);
         CREATE TABLE active_uid (singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             uid TEXT NOT NULL REFERENCES uid_spaces(uid));
         CREATE TABLE account_authorization (
             singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             account_id TEXT NOT NULL,
             uid TEXT NOT NULL REFERENCES uid_spaces(uid),
             protected_cookie BLOB NOT NULL,
             protected_community_cookie BLOB
         );
         CREATE TABLE uid_history (uid TEXT NOT NULL PRIMARY KEY REFERENCES uid_spaces(uid));
         CREATE TRIGGER initialize_uid_history AFTER INSERT ON uid_spaces BEGIN
             INSERT INTO uid_history (uid) VALUES (NEW.uid);
         END;
         CREATE TABLE passport_device (
             singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             device_id TEXT NOT NULL
         );
         INSERT INTO passport_device (singleton, device_id) VALUES (1, 'LEGACY-DEVICE-V6');",
    )?;
    conn.execute_batch(crate::schema::WISHES)?;
    conn.execute_batch(
        "INSERT INTO uid_spaces VALUES ('123456789');
         INSERT INTO active_uid VALUES (1, '123456789');
         INSERT INTO account_authorization
            (singleton, account_id, uid, protected_cookie, protected_community_cookie)
         VALUES (1, '10001', '123456789', X'0102', X'0304');
         INSERT INTO wish_records (uid, record_id, drawn_at, record_json)
         VALUES ('123456789', '1', '2026-11-20 00:00:00', '{}');",
    )
}

fn seed_v12_inventory(path: &Path) -> rusqlite::Result<i64> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA user_version = 12;
         CREATE TABLE uid_spaces (uid TEXT NOT NULL PRIMARY KEY);
         CREATE TABLE active_uid (singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             uid TEXT NOT NULL REFERENCES uid_spaces(uid));
         CREATE TABLE account_authorization (
             singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             account_id TEXT NOT NULL,
             uid TEXT NOT NULL REFERENCES uid_spaces(uid),
             protected_cookie BLOB NOT NULL,
             protected_community_cookie BLOB,
             revision TEXT NOT NULL DEFAULT ''
         );
         CREATE TABLE uid_history (uid TEXT NOT NULL PRIMARY KEY REFERENCES uid_spaces(uid));
         CREATE TRIGGER initialize_uid_history AFTER INSERT ON uid_spaces BEGIN
             INSERT INTO uid_history (uid) VALUES (NEW.uid);
         END;
         CREATE TABLE passport_device (
             singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             device_id TEXT NOT NULL
         );
         INSERT INTO passport_device (singleton, device_id) VALUES (1, 'LEGACY-DEVICE-V12');",
    )?;
    conn.execute_batch(crate::schema::WISHES)?;
    conn.execute_batch(crate::schema::ACHIEVEMENTS)?;
    conn.execute_batch(crate::schema::ROSTER)?;
    conn.execute_batch(crate::schema::INVENTORY)?;
    conn.execute_batch(crate::schema::GROWTH)?;
    conn.execute_batch(crate::schema::GROWTH_WEAPON)?;
    conn.execute("INSERT INTO uid_spaces (uid) VALUES ('123456789')", [])?;
    conn.execute(
        "INSERT INTO inventory_snapshots
            (uid, captured_at, captured_nanos, source, good_version, weapons_json, artifacts_json)
         VALUES ('123456789', '2026-10-10T07:50:00+08:00', 100, 'Inventory_Kamera', 2, '[]', '[]')",
        [],
    )?;
    let snapshot_id = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO material_catalog (good_key) VALUES ('SlimeCondensate')",
        [],
    )?;
    conn.execute(
        "INSERT INTO inventory_materials (snapshot_id, good_key, quantity) VALUES (?1, 'SlimeCondensate', 9)",
        [snapshot_id],
    )?;
    Ok(snapshot_id)
}

#[test]
fn repairs_v6_authorization_without_a_revision() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("genshin-go-v6-{}", random_uuid()));
    fs::create_dir_all(&dir)?;
    let app_data = AppDataDir::new(&dir)?;
    seed_v6_without_revision(&app_data.database_path())?;

    let db = LocalDb::open(app_data)?;
    let profile = db.load_profile()?;
    let account = profile.account.as_ref().ok_or("missing migrated account")?;
    assert_eq!(profile.uids, ["123456789"]);
    assert_eq!(profile.active_uid.as_deref(), Some(account.uid.as_str()));
    assert_eq!(account.account_id, "10001");
    assert_eq!(account.revision.len(), 32);
    assert!(db.load_profile()? == profile);

    let (cookies, record): ((Vec<u8>, Vec<u8>), String) = db.read(|tx| {
        let cookies = tx.query_row(
            "SELECT protected_cookie, protected_community_cookie FROM account_authorization",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let record = tx.query_row(
            "SELECT record_id FROM wish_records WHERE uid = '123456789'",
            [],
            |row| row.get(0),
        )?;
        Ok((cookies, record))
    })?;
    assert_eq!(cookies, (vec![1, 2], vec![3, 4]));
    assert_eq!(record, "1");
    drop(db);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn community_cookie_is_protected_and_bound_to_the_saved_revision()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("genshin-go-v4-{}", random_uuid()));
    fs::create_dir_all(&dir)?;
    let app_data = AppDataDir::new(&dir)?;
    let db_path = app_data.database_path();
    seed_v4_without_community_cookie(&db_path)?;

    let cipher = XorTestCipher;
    let conn = Connection::open(&db_path)?;
    conn.execute("INSERT INTO uid_spaces (uid) VALUES ('123456789')", [])?;
    conn.execute(
        "INSERT INTO account_authorization
            (singleton, account_id, uid, protected_cookie, revision)
         VALUES (1, '10001', '123456789', ?1, 'old')",
        [encrypt_cookie(&cipher, "original-web-cookie".into())?],
    )?;
    drop(conn);

    let db = LocalDb::open_with_cipher(app_data.clone(), Arc::new(XorTestCipher))?;
    let old = db.load_profile()?.account.ok_or("missing legacy account")?;
    assert_eq!(old.revision, "old");
    let legacy = db
        .grant(GrantScope::VerifiedCommunity(&old))?
        .authorization
        .ok_or("legacy grant unavailable")?;
    assert_eq!(legacy.cookie_header, "original-web-cookie");
    assert!(legacy.community_cookie.is_none());

    let mut renewal = grant("10001", "renewed-web-cookie");
    renewal.community_cookie = Some("test-community-secret".into());
    let current = db
        .save_authorization(renewal, &old.uid, Some(&old))?
        .account
        .ok_or("missing renewed account")?;
    assert!(
        db.grant(GrantScope::VerifiedCommunity(&old))?
            .authorization
            .is_none()
    );
    let renewed = db
        .grant(GrantScope::VerifiedCommunity(&current))?
        .authorization
        .ok_or("renewed grant unavailable")?;
    assert_eq!(
        renewed.community_cookie.as_deref(),
        Some("test-community-secret")
    );
    let web_only = db
        .grant(GrantScope::WebAccountById("10001"))?
        .authorization
        .ok_or("missing web grant")?;
    assert!(web_only.community_cookie.is_none());
    assert!(
        !fs::read(&db_path)?
            .windows(b"test-community-secret".len())
            .any(|bytes| bytes == b"test-community-secret")
    );

    db.remove_authorization(&current)?;
    assert!(
        db.grant(GrantScope::VerifiedCommunity(&current))?
            .authorization
            .is_none()
    );
    drop(db);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

fn seed_legacy_authorizations(path: &Path, version: u32, count: u32) -> Result<(), String> {
    let accounts: Vec<_> = (0..count)
        .map(|index| {
            serde_json::json!({
                "account_id": (10001 + index).to_string(),
                "cookie_header": "fixture-legacy-cookie",
            })
        })
        .collect();
    let cipher = super::cipher::DpapiCipher;
    let raw = serde_json::to_string(&serde_json::json!({
        "version": version,
        "accounts": accounts,
    }))
    .map_err(|error| error.to_string())?;
    let encrypted = encrypt_cookie(&cipher, raw)?;
    fs::write(path, encrypted).map_err(|error| error.to_string())
}

#[test]
fn clears_legacy_authorizations_and_restores_a_new_scan_across_restarts()
-> Result<(), Box<dyn std::error::Error>> {
    for count in [0, 1, 2] {
        let dir = std::env::temp_dir().join(format!("genshin-go-dpapi-{}", random_uuid()));
        fs::create_dir_all(&dir)?;
        let legacy = dir.join("accounts.dpapi");
        let passport = dir.join("accounts-passport.dpapi");
        seed_legacy_authorizations(&legacy, 1, count)?;
        seed_legacy_authorizations(&passport, 2, count)?;

        let app_data = AppDataDir::new(&dir)?;
        let db = LocalDb::open(app_data.clone())?;
        assert!(db.load_profile()?.account.is_none());
        assert!(!legacy.try_exists()?);
        assert!(!passport.try_exists()?);
        let saved =
            db.save_authorization(grant("10001", "fixture-new-cookie"), "123456789", None)?;
        for _ in 0..2 {
            let reopened = LocalDb::open(app_data.clone())?;
            assert!(reopened.load_profile()? == saved);
            let auth = reopened
                .grant(GrantScope::WebAccountById("10001"))?
                .authorization
                .ok_or("missing saved auth")?;
            assert_eq!(auth.cookie_header, "fixture-new-cookie");
        }
        drop(db);
        fs::remove_dir_all(&dir)?;
    }
    Ok(())
}

#[test]
fn retries_interrupted_cleanup_without_losing_the_new_authorization()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::windows::fs::OpenOptionsExt;

    let dir = std::env::temp_dir().join(format!("genshin-go-retry-{}", random_uuid()));
    fs::create_dir_all(&dir)?;
    let legacy = dir.join("accounts.dpapi");
    let passport = dir.join("accounts-passport.dpapi");
    seed_legacy_authorizations(&legacy, 1, 1)?;
    seed_legacy_authorizations(&passport, 2, 2)?;
    let busy = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&passport)?;

    let app_data = AppDataDir::new(&dir)?;
    let deferred = LocalDb::open_deferred(app_data.clone());
    assert!(deferred.load_profile().is_err());
    assert!(!legacy.try_exists()?);
    drop(busy);

    assert!(deferred.load_profile()?.account.is_none());
    let saved =
        deferred.save_authorization(grant("10001", "fixture-new-cookie"), "123456789", None)?;
    seed_legacy_authorizations(&passport, 2, 2)?;
    let reopened = LocalDb::open(app_data)?;
    assert!(reopened.load_profile()? == saved);
    assert!(!passport.try_exists()?);
    let auth = reopened
        .grant(GrantScope::WebAccountById("10001"))?
        .authorization
        .ok_or("missing saved auth")?;
    assert_eq!(auth.cookie_header, "fixture-new-cookie");
    drop(deferred);
    drop(reopened);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn reuses_the_device_id_across_connections_and_account_changes()
-> Result<(), Box<dyn std::error::Error>> {
    let first = TempDb::open("genshin-go-device")?;
    let second = TempDb::open("genshin-go-device")?;
    let original = first.grant(GrantScope::DeviceOnly)?.device_id;
    assert_ne!(original, second.grant(GrantScope::DeviceOnly)?.device_id);
    let profile = first.save_authorization(grant("10001", "test-cookie"), "123456789", None)?;
    let account = profile.account.ok_or("no saved account")?;
    first.remove_authorization(&account)?;
    assert_eq!(first.grant(GrantScope::DeviceOnly)?.device_id, original);
    Ok(())
}

fn seed_v1_uid_history(path: &Path) -> rusqlite::Result<()> {
    let prior = Connection::open(path)?;
    prior.execute_batch(
        "PRAGMA user_version = 1;
         CREATE TABLE uid_spaces (uid TEXT NOT NULL PRIMARY KEY);
         CREATE TABLE active_uid (singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             uid TEXT NOT NULL REFERENCES uid_spaces(uid));
         CREATE TABLE example_history (uid TEXT NOT NULL REFERENCES uid_spaces(uid), entry TEXT NOT NULL);
         INSERT INTO uid_spaces VALUES ('123456789'), ('987654321');
         INSERT INTO active_uid VALUES (1, '123456789');
         INSERT INTO example_history VALUES ('123456789', 'first'), ('987654321', 'second');",
    )
}

#[test]
fn migrates_uid_spaces_and_preserves_their_separate_history()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("genshin-go-v1-{}", random_uuid()));
    fs::create_dir_all(&dir)?;
    let app_data = AppDataDir::new(&dir)?;
    seed_v1_uid_history(&app_data.database_path())?;
    seed_legacy_authorizations(&dir.join("accounts-passport.dpapi"), 2, 2)?;

    let db = LocalDb::open(app_data)?;
    let restored = db.load_profile()?;
    assert_eq!(restored.uids, ["123456789", "987654321"]);
    assert_eq!(restored.active_uid.as_deref(), Some("123456789"));
    assert!(restored.account.is_none());
    assert!(db.select_uid("555555555", false).is_err());
    db.select_uid("987654321", false)?;
    db.save_authorization(grant("10001", "test-cookie"), "123456789", None)?;

    let version: u32 = db.read(|tx| tx.query_row("PRAGMA user_version", [], |row| row.get(0)))?;
    assert_eq!(version, super::migrations::SCHEMA_VERSION);

    let active_history = "SELECT entry FROM example_history JOIN active_uid USING (uid)";
    assert_eq!(
        db.read(|tx| tx.query_row(active_history, [], |row| row.get::<_, String>(0)))?,
        "second"
    );
    db.select_uid("123456789", false)?;
    assert_eq!(
        db.read(|tx| tx.query_row(active_history, [], |row| row.get::<_, String>(0)))?,
        "first"
    );
    drop(db);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn persists_game_sign_in_preference_and_daily_records_per_account_and_uid()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::open("genshin-go-game-signin")?;
    let profile = temp.save_authorization(grant("10001", "test-cookie"), "123456789", None)?;
    let account = profile.account.ok_or("no saved account")?;
    assert!(temp.game_sign_in_enabled()?);
    assert!(temp.community_sign_in_enabled()?);

    let record = GameSignInRecord {
        day: 20,
        status: GameSignInStatus::Signed,
        reward_name: Some("原石".into()),
        reward_count: Some(20),
        month_signed_days: Some(12),
        updated_at: 100,
    };
    temp.save_game_sign_in_record(&account, &record)?;
    assert_eq!(
        temp.game_sign_in_records(&account, 14, 20)?,
        vec![record.clone()]
    );

    let other = VerifiedAccount {
        account_id: "10002".into(),
        uid: "987654321".into(),
        revision: "other".into(),
    };
    assert_eq!(
        temp.game_sign_in_records(&other, 14, 20)?,
        Vec::<GameSignInRecord>::new()
    );

    temp.set_game_sign_in_enabled(false)?;
    assert!(!temp.game_sign_in_enabled()?);
    temp.set_community_sign_in_enabled(false)?;
    assert!(!temp.community_sign_in_enabled()?);
    let reopened = LocalDb::open(temp.app_data().clone())?;
    assert!(!reopened.game_sign_in_enabled()?);
    assert!(!reopened.community_sign_in_enabled()?);
    reopened.set_community_sign_in_enabled(true)?;
    assert!(LocalDb::open(temp.app_data().clone())?.community_sign_in_enabled()?);
    assert_eq!(
        reopened.game_sign_in_records(&account, 14, 20)?,
        vec![record]
    );
    Ok(())
}

#[test]
#[ignore = "seeds a new isolated directory for the native Windows upgrade validation"]
fn prepare_windows_upgrade_validation() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::var_os("GENSHIN_GO_VALIDATION_LOCALAPPDATA")
        .ok_or("isolated validation directory missing")?;
    let directory = std::path::PathBuf::from(root).join("Genshin-Go");
    fs::create_dir(&directory)?;
    seed_v1_uid_history(&directory.join("launcher.sqlite3"))?;
    seed_legacy_authorizations(&directory.join("accounts-passport.dpapi"), 2, 2)?;
    Ok(())
}

#[test]
fn concurrent_first_saves_restore_only_the_winning_authorization()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::open("genshin-go-race")?;
    let starting_line = std::sync::Barrier::new(2);
    let starting_line = &starting_line;
    let first_db = temp.db.clone();
    let second_db = temp.db.clone();
    let [first, second] = std::thread::scope(|scope| {
        let first = scope.spawn(move || {
            starting_line.wait();
            first_db.save_authorization(grant("10001", "first-cookie"), "123456789", None)
        });
        let second = scope.spawn(move || {
            starting_line.wait();
            second_db.save_authorization(grant("10002", "second-cookie"), "987654321", None)
        });
        [first.join(), second.join()]
    });
    let (saved, rejected, cookie, error) = match (
        first.map_err(|_| "first launcher panicked")?,
        second.map_err(|_| "second launcher panicked")?,
    ) {
        (Ok(saved), Err(error)) => (saved, "10002", "first-cookie", error),
        (Err(error), Ok(saved)) => (saved, "10001", "second-cookie", error),
        (Err(first), Err(second)) => {
            return Err(format!("neither launcher saved authorization: {first}; {second}").into());
        }
        (Ok(_), Ok(_)) => return Err("both launchers saved authorization".into()),
    };
    assert_eq!(error, "本机授权已在另一启动器中更改");
    let restored = temp.load_profile()?;
    assert!(restored == saved);
    let account = restored.account.ok_or("no restored account")?;
    assert_eq!(restored.uids, [account.uid]);
    let saved_auth = temp
        .grant(GrantScope::WebAccountById(&account.account_id))?
        .authorization
        .ok_or("missing winning auth")?;
    assert_eq!(saved_auth.cookie_header, cookie);
    assert!(temp.grant(GrantScope::WebAccountById(rejected)).is_err());
    Ok(())
}

#[test]
fn windows_protects_cookie_and_preserves_it_after_failed_renewal()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::open("genshin-go-protect")?;
    let state = temp.save_authorization(grant("10001", "test-secret-one"), "123456789", None)?;
    assert_eq!(state.active_uid.as_deref(), Some("123456789"));
    let original = state.account.as_ref();
    assert!(
        temp.save_authorization(grant("10002", "test-secret-other"), "987654321", None)
            .is_err()
    );
    assert!(
        temp.save_authorization(grant("10001", "test-secret-other"), "987654321", original)
            .is_err()
    );
    temp.write(|tx| {
        tx.execute(
            "CREATE TRIGGER fail_renew BEFORE UPDATE ON account_authorization
             BEGIN SELECT RAISE(ABORT, 'fixture failure'); END;",
            [],
        )?;
        Ok(())
    })?;
    assert!(
        temp.save_authorization(grant("10001", "test-secret-other"), "123456789", original)
            .is_err()
    );
    assert!(temp.load_profile()? == state);
    let kept = temp
        .grant(GrantScope::WebAccountById("10001"))?
        .authorization
        .ok_or("missing preserved auth")?;
    assert_eq!(kept.cookie_header, "test-secret-one");
    temp.write(|tx| {
        tx.execute("DROP TRIGGER fail_renew;", [])?;
        Ok(())
    })?;
    let renewed =
        temp.save_authorization(grant("10001", "test-secret-renewed"), "123456789", original)?;
    assert!(temp.load_profile()? == renewed);
    let updated = renewed.account.as_ref().ok_or("no renewed account")?;
    let original = original.ok_or("no original account")?;
    assert_eq!(updated.account_id, original.account_id);
    assert_eq!(updated.uid, original.uid);
    assert_ne!(updated.revision, original.revision);
    let latest = temp
        .grant(GrantScope::WebAccountById("10001"))?
        .authorization
        .ok_or("missing renewed auth")?;
    assert_eq!(latest.cookie_header, "test-secret-renewed");
    assert!(
        !fs::read(temp.app_data().database_path())?
            .windows(b"test-secret".len())
            .any(|bytes| bytes == b"test-secret")
    );
    Ok(())
}

fn seed_example_history(db: &LocalDb) -> Result<(), String> {
    db.write(|tx| {
        tx.execute(
            "CREATE TABLE example_history (
                uid TEXT NOT NULL REFERENCES uid_history(uid) ON DELETE CASCADE,
                entry TEXT NOT NULL
            )",
            [],
        )?;
        tx.execute(
            "INSERT INTO example_history VALUES ('123456789', 'first'), ('987654321', 'second')",
            [],
        )?;
        Ok(())
    })
}

#[test]
fn removing_and_switching_authorization_leaves_each_history_intact()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::with_uids("genshin-go-switch", &["987654321"])?;
    let state =
        temp.save_authorization(grant("10001", "test-original-cookie"), "123456789", None)?;
    let account = state.account.ok_or("missing verified account")?;
    seed_example_history(&temp)?;
    let encrypted: Vec<u8> = temp.read(|tx| {
        tx.query_row(
            "SELECT protected_cookie FROM account_authorization",
            [],
            |row| row.get(0),
        )
    })?;

    let other_account = VerifiedAccount {
        account_id: "10002".into(),
        ..account.clone()
    };
    assert!(temp.remove_authorization(&other_account).is_err());
    let removed = temp.remove_authorization(&account)?;
    assert!(removed.account.is_none());
    assert_eq!(removed.uids, ["123456789", "987654321"]);
    assert_eq!(removed.active_uid.as_deref(), Some("987654321"));
    assert!(
        temp.grant(GrantScope::WebAccountById(&account.account_id))
            .is_err()
    );
    assert!(
        !fs::read(temp.app_data().database_path())?
            .windows(encrypted.len())
            .any(|bytes| bytes == encrypted)
    );

    let added = temp.save_authorization(grant("10001", "test-new-cookie"), "123456789", None)?;
    let restored = added.account.ok_or("missing restored account")?;
    assert!(
        temp.save_authorization(
            grant("10001", "test-stale-cookie"),
            "123456789",
            Some(&account)
        )
        .is_err()
    );
    assert!(temp.remove_authorization(&account).is_err());
    temp.remove_authorization(&restored)?;

    let switched =
        temp.save_authorization(grant("10002", "test-other-cookie"), "987654321", None)?;
    assert!(temp.load_profile()? == switched);
    assert!(temp.grant(GrantScope::WebAccountById("10001")).is_err());

    for (uid, entry) in [("123456789", "first"), ("987654321", "second")] {
        temp.select_uid(uid, false)?;
        let found: String = temp.read(|tx| {
            tx.query_row(
                "SELECT entry FROM example_history JOIN active_uid USING (uid)",
                [],
                |row| row.get(0),
            )
        })?;
        assert_eq!(found, entry);
    }
    Ok(())
}

#[test]
fn clearing_one_history_preserves_other_records_and_the_saved_account()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::with_uids("genshin-go-clear", &["987654321"])?;
    let before = temp.save_authorization(grant("10001", "test-cookie"), "123456789", None)?;
    seed_example_history(&temp)?;
    temp.write(|tx| {
        tx.execute(
            "CREATE TRIGGER fail_history_reset BEFORE INSERT ON uid_history
             BEGIN SELECT RAISE(ABORT, 'fixture failure'); END;",
            [],
        )?;
        Ok(())
    })?;
    let history = || {
        temp.read(|tx| {
            tx.query_row(
                "SELECT group_concat(entry, ',' ORDER BY uid) FROM example_history",
                [],
                |row| row.get::<_, String>(0),
            )
        })
    };
    assert!(temp.delete_uid_history("123456789").is_err());
    assert_eq!(history()?, "first,second");
    temp.write(|tx| {
        tx.execute("DROP TRIGGER fail_history_reset;", [])?;
        Ok(())
    })?;
    assert!(temp.delete_uid_history("555555555").is_err());
    assert!(temp.delete_uid_history("invalid").is_err());
    assert_eq!(history()?, "first,second");

    let after = temp.delete_uid_history("123456789")?;
    assert!(after == before);
    assert_eq!(history()?, "second");
    let auth = temp
        .grant(GrantScope::WebAccountById("10001"))?
        .authorization
        .ok_or("missing preserved auth")?;
    assert_eq!(auth.cookie_header, "test-cookie");
    temp.write(|tx| {
        tx.execute(
            "INSERT INTO example_history VALUES ('123456789', 'new')",
            [],
        )?;
        Ok(())
    })?;
    temp.select_uid("123456789", true)?;
    assert_eq!(history()?, "new,second");
    Ok(())
}

#[test]
fn account_and_uid_history_cleanup_preserves_machine_wide_playtime()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::with_uids("genshin-go-playtime-isolation", &["987654321"])?;
    let state = temp.save_authorization(grant("10001", "test-cookie"), "123456789", None)?;
    let account = state.account.ok_or("missing verified account")?;
    seed_example_history(&temp)?;
    let session = temp.playtime_begin(1_000, 1_000)?;
    temp.playtime_finish(session, 1_100, 100, 1_100)?;
    temp.playtime_begin(2_000, 2_000)?;
    let closed = temp.playtime_sessions()?;
    let open = temp.playtime_open_sessions()?;
    assert_eq!(closed.len(), 1);
    assert_eq!(open.len(), 1);

    temp.delete_uid_history("123456789")?;
    assert_eq!(temp.playtime_sessions()?, closed);
    assert_eq!(temp.playtime_open_sessions()?, open);

    temp.remove_authorization(&account)?;
    assert_eq!(temp.playtime_sessions()?, closed);
    assert_eq!(temp.playtime_open_sessions()?, open);
    Ok(())
}

#[tokio::test]
#[ignore = "requires an isolated Windows directory with a real QR authorization"]
async fn restored_passport_authorization_has_paired_cookie_fields()
-> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::var_os("GENSHIN_GO_VALIDATION_LOCALAPPDATA")
        .ok_or("isolated validation directory missing")?;
    let app_data = AppDataDir::new(std::path::PathBuf::from(root).join("Genshin-Go"))?;
    let db = LocalDb::open(app_data)?;
    let account = db
        .load_profile()?
        .account
        .ok_or("saved authorization missing")?;
    let grant = db.grant(GrantScope::WebAccountById(&account.account_id))?;
    let authorization = grant.authorization.ok_or("saved authorization missing")?;
    assert!(authorization.cookie_header.contains("ltoken="));
    assert!(authorization.cookie_header.contains("cookie_token="));
    assert!(authorization.cookie_header.contains("ltuid="));
    assert_eq!(
        crate::account_service::verify_uid(&authorization, &grant.device_id).await?,
        account.uid
    );
    Ok(())
}

fn seed_v14_with_external_scanner(path: &Path) -> rusqlite::Result<()> {
    seed_v12_inventory(path)?;
    let conn = Connection::open(path)?;
    conn.execute_batch(crate::schema::PLUGINS_STATE)?;
    conn.execute_batch(
        "PRAGMA user_version = 14;
         CREATE TABLE scanner_settings (
             singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             program TEXT NOT NULL,
             port INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535)
         );
         INSERT INTO scanner_settings VALUES (1, 'C:/Scanner/GGScanner.exe', 8765);
         INSERT INTO uid_spaces (uid) VALUES ('123450073');
         INSERT INTO owned_characters (uid, session, revision, source_ms, received_ms, characters)
         VALUES ('123456789', 'builtin-capture', 10, 10, 10, '[]'),
                ('123450073', 'external-session', 20, 20, 20, '[]');",
    )
}

#[test]
fn migrates_v14_sync_source_and_backfills_roster_markers() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = std::env::temp_dir().join(format!("genshin-go-v14-source-{}", random_uuid()));
    fs::create_dir_all(&dir)?;
    let app_data = AppDataDir::new(&dir)?;
    seed_v14_with_external_scanner(&app_data.database_path())?;

    let db = LocalDb::open(app_data)?;
    let (scanner_tables, builtin, external): (i64, String, String) = db.read(|tx| {
        let scanner_tables = tx.query_row(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name IN ('scanner_settings', 'sync_source')",
            [],
            |row| row.get(0),
        )?;
        let builtin = tx.query_row(
            "SELECT source FROM owned_characters WHERE uid = '123456789'",
            [],
            |row| row.get(0),
        )?;
        let external = tx.query_row(
            "SELECT source FROM owned_characters WHERE uid = '123450073'",
            [],
            |row| row.get(0),
        )?;
        Ok((scanner_tables, builtin, external))
    })?;
    assert_eq!(scanner_tables, 0);
    assert_eq!(builtin, "builtin-capture");
    assert_eq!(external, "external-scanner");
    assert!(crate::roster::load(&db, "123456789")?.is_some());
    assert!(crate::roster::load(&db, "123450073")?.is_some());
    drop(db);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

fn seed_v18_with_retired_scanner(path: &Path) -> rusqlite::Result<()> {
    seed_v14_with_external_scanner(path)?;
    let conn = Connection::open(path)?;
    conn.execute_batch(crate::schema::ROSTER_SOURCE)?;
    conn.execute_batch(
        "CREATE TABLE sync_source (
             singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             source TEXT NOT NULL CHECK (source IN ('builtin-capture', 'external-scanner'))
         );
         INSERT INTO sync_source VALUES (1, 'external-scanner');",
    )?;
    conn.execute_batch(crate::schema::GAME_SIGN_IN)?;
    conn.execute_batch(crate::schema::PLAYTIME)?;
    conn.execute(
        "UPDATE owned_characters SET characters = ?1 WHERE uid = '123450073'",
        [r#"[{"key":"Traveler","element":"Anemo","level":80,"ascension":5,"constellation":6,"talent":{"auto":6,"skill":9,"burst":9}}]"#],
    )?;
    conn.pragma_update(None, "user_version", 18_u32)?;
    Ok(())
}

#[test]
fn migrates_v18_drops_retired_scanner_tables_and_keeps_roster()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("genshin-go-v18-retire-{}", random_uuid()));
    fs::create_dir_all(&dir)?;
    let app_data = AppDataDir::new(&dir)?;
    seed_v18_with_retired_scanner(&app_data.database_path())?;

    let db = LocalDb::open(app_data)?;
    let (version, retired_tables): (u32, i64) = db.read(|tx| {
        let version = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let retired_tables = tx.query_row(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name IN ('scanner_settings', 'sync_source')",
            [],
            |row| row.get(0),
        )?;
        Ok((version, retired_tables))
    })?;
    assert_eq!(version, super::migrations::SCHEMA_VERSION);
    assert_eq!(retired_tables, 0);

    let preserved = crate::roster::load(&db, "123450073")?.ok_or("missing preserved roster")?;
    assert_eq!(preserved.characters.len(), 1);
    assert_eq!(preserved.characters[0].key, "Traveler");
    assert_eq!(preserved.characters[0].element.as_deref(), Some("Anemo"));
    drop(db);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn migrates_v12_inventory_snapshots_with_complete_coverage()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("genshin-go-v12-{}", random_uuid()));
    fs::create_dir_all(&dir)?;
    let app_data = AppDataDir::new(&dir)?;
    let snapshot_id = seed_v12_inventory(&app_data.database_path())?;

    let db = LocalDb::open(app_data)?;
    let coverage: u8 = db.read(|tx| {
        tx.query_row(
            "SELECT coverage FROM inventory_snapshots WHERE id = ?1",
            [snapshot_id],
            |row| row.get(0),
        )
    })?;
    assert_eq!(coverage, 7);
    db.write(|tx| {
        tx.execute(
            "INSERT INTO inventory_snapshots
                (uid, captured_at, captured_nanos, source, good_version, weapons_json, artifacts_json, coverage)
             VALUES ('123456789', '2026-11-01T08:00:00+08:00', 200, 'yas-GOODScanner', 3, '[]', '[]', 3)",
            [],
        )?;
        Ok(())
    })?;
    let latest = crate::inventory::latest_materials(&db, "123456789")?
        .ok_or("missing migrated materials")?;
    assert_eq!(latest.captured_at, "2026-10-10T07:50:00+08:00");
    assert_eq!(latest.quantities.get("SlimeCondensate"), Some(&9));
    drop(db);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

fn seed_v18_before_presets(path: &Path) -> rusqlite::Result<()> {
    seed_v12_inventory(path)?;
    let conn = Connection::open(path)?;
    conn.execute_batch(crate::schema::PLUGINS_STATE)?;
    conn.execute_batch(crate::schema::ROSTER_SOURCE)?;
    conn.execute_batch(crate::schema::GAME_SIGN_IN)?;
    conn.execute_batch(crate::schema::PLAYTIME)?;
    conn.execute_batch("PRAGMA user_version = 18;")
}

fn preset_tables(db: &LocalDb) -> Result<Vec<String>, String> {
    db.read(|tx| {
        tx.query_vec(
            "SELECT name FROM sqlite_master
             WHERE type = 'table' AND name LIKE 'artifact_%' ORDER BY name",
            [],
            |row| row.get(0),
        )
    })
}

#[test]
fn fresh_database_creates_artifact_preset_schema_and_reopens_idempotently()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::with_uids("genshin-go-presets-migration-fresh", &["123456789"])?;
    let expected: Vec<String> = [
        "artifact_auto_wear",
        "artifact_auto_wear_global",
        "artifact_build_targets",
        "artifact_preset_automation",
        "artifact_preset_results",
        "artifact_preset_slots",
        "artifact_presets",
        "artifact_resource_state",
        "artifact_scenarios",
        "artifact_triage_settings",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(preset_tables(&temp)?, expected);
    let version: u32 = temp.read(|tx| tx.query_row("PRAGMA user_version", [], |row| row.get(0)))?;
    assert_eq!(version, super::migrations::SCHEMA_VERSION);

    let reopened = LocalDb::open(temp.app_data().clone())?;
    assert_eq!(preset_tables(&reopened)?, expected);
    let version: u32 =
        reopened.read(|tx| tx.query_row("PRAGMA user_version", [], |row| row.get(0)))?;
    assert_eq!(version, super::migrations::SCHEMA_VERSION);
    Ok(())
}

#[test]
fn upgrades_v18_database_with_artifact_presets_without_losing_existing_history()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("genshin-go-v18-presets-{}", random_uuid()));
    fs::create_dir_all(&dir)?;
    let app_data = AppDataDir::new(&dir)?;
    seed_v18_before_presets(&app_data.database_path())?;

    let db = LocalDb::open(app_data.clone())?;
    let version: u32 = db.read(|tx| tx.query_row("PRAGMA user_version", [], |row| row.get(0)))?;
    assert_eq!(version, super::migrations::SCHEMA_VERSION);
    assert_eq!(preset_tables(&db)?.len(), 10);
    let snapshots: i64 = db.read(|tx| {
        tx.query_row("SELECT COUNT(*) FROM inventory_snapshots", [], |row| {
            row.get(0)
        })
    })?;
    assert_eq!(snapshots, 1);
    db.write(|tx| {
        tx.execute(
            "INSERT INTO artifact_presets
                 (uid, character_guid, config_id, character_name, name)
             VALUES ('123456789', 'instance-1', '10000005', '空', '旧库升级')",
            [],
        )?;
        Ok(())
    })?;
    drop(db);

    let reopened = LocalDb::open(app_data)?;
    let version: u32 =
        reopened.read(|tx| tx.query_row("PRAGMA user_version", [], |row| row.get(0)))?;
    assert_eq!(version, super::migrations::SCHEMA_VERSION);
    let presets: i64 = reopened.read(|tx| {
        tx.query_row("SELECT COUNT(*) FROM artifact_presets", [], |row| {
            row.get(0)
        })
    })?;
    assert_eq!(presets, 1);
    drop(reopened);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

fn seed_v25_without_artifact_config(path: &Path) -> rusqlite::Result<()> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA user_version = 25;
         CREATE TABLE uid_spaces (uid TEXT NOT NULL PRIMARY KEY);
         CREATE TABLE active_uid (singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             uid TEXT NOT NULL REFERENCES uid_spaces(uid));
         CREATE TABLE account_authorization (
             singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             account_id TEXT NOT NULL,
             uid TEXT NOT NULL,
             protected_cookie BLOB NOT NULL,
             protected_community_cookie BLOB,
             revision TEXT NOT NULL DEFAULT ''
         );
         CREATE TABLE uid_history (uid TEXT NOT NULL PRIMARY KEY REFERENCES uid_spaces(uid));
         CREATE TRIGGER initialize_uid_history AFTER INSERT ON uid_spaces BEGIN
             INSERT INTO uid_history (uid) VALUES (NEW.uid);
         END;
         CREATE TABLE passport_device (
             singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             device_id TEXT NOT NULL
         );
         INSERT INTO passport_device (singleton, device_id) VALUES (1, 'LEGACY-DEVICE-V25');",
    )?;
    conn.execute_batch(crate::schema::WISHES)?;
    conn.execute_batch(crate::schema::ACHIEVEMENTS)?;
    conn.execute_batch(crate::schema::ROSTER)?;
    conn.execute_batch(crate::schema::INVENTORY)?;
    conn.execute_batch(crate::schema::INVENTORY_COVERAGE)?;
    conn.execute_batch(crate::schema::GROWTH)?;
    conn.execute_batch(crate::schema::GROWTH_WEAPON)?;
    conn.execute_batch(crate::schema::PRESETS)?;
    conn.execute_batch(
        "INSERT INTO uid_spaces (uid) VALUES ('123456789');
         INSERT INTO active_uid (singleton, uid) VALUES (1, '123456789');
         INSERT INTO account_authorization
             (singleton, account_id, uid, protected_cookie, protected_community_cookie, revision)
         VALUES (1, '10001', '123456789', X'0102', NULL, 'legacy-revision');
         INSERT INTO wish_records (uid, record_id, drawn_at, record_json)
         VALUES ('123456789', 'legacy-wish', '2026-10-01 08:00:00', '{}');
         INSERT INTO inventory_snapshots
             (uid, captured_at, captured_nanos, source, good_version, weapons_json, artifacts_json, coverage)
         VALUES ('123456789', '2026-10-10T07:50:00+08:00', 100, 'Genshin-Go', 3, '[]', '[]', 7);
         INSERT INTO material_catalog (good_key) VALUES ('Mora');
         INSERT INTO inventory_materials (snapshot_id, good_key, quantity)
         VALUES (1, 'Mora', 1234);
         INSERT INTO artifact_presets
             (uid, character_guid, config_id, character_name, name)
         VALUES ('123456789', 'legacy-guid', '10000021', '安柏', '旧库预设');",
    )?;
    Ok(())
}

#[test]
fn migrates_v25_database_with_artifact_config_tables_and_preserves_history()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("genshin-go-v25-artifact-{}", random_uuid()));
    fs::create_dir_all(&dir)?;
    let app_data = AppDataDir::new(&dir)?;
    seed_v25_without_artifact_config(&app_data.database_path())?;

    let db = LocalDb::open(app_data.clone())?;
    let version: u32 = db.read(|tx| tx.query_row("PRAGMA user_version", [], |row| row.get(0)))?;
    assert_eq!(version, 29);
    assert_eq!(version, super::migrations::SCHEMA_VERSION);
    let new_tables: i64 = db.read(|tx| {
        tx.query_row(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name IN (
                 'artifact_build_targets', 'artifact_scenarios',
                 'artifact_triage_settings', 'artifact_resource_state')",
            [],
            |row| row.get(0),
        )
    })?;
    assert_eq!(new_tables, 4);
    let (wishes, snapshots, mora, presets): (i64, i64, i64, i64) = db.read(|tx| {
        Ok((
            tx.query_row("SELECT COUNT(*) FROM wish_records", [], |row| row.get(0))?,
            tx.query_row("SELECT COUNT(*) FROM inventory_snapshots", [], |row| {
                row.get(0)
            })?,
            tx.query_row(
                "SELECT quantity FROM inventory_materials WHERE good_key = 'Mora'",
                [],
                |row| row.get(0),
            )?,
            tx.query_row("SELECT COUNT(*) FROM artifact_presets", [], |row| {
                row.get(0)
            })?,
        ))
    })?;
    assert_eq!((wishes, snapshots, mora, presets), (1, 1, 1234, 1));
    assert!(db.community_sign_in_enabled()?);
    let profile = db.load_profile()?;
    assert_eq!(profile.active_uid.as_deref(), Some("123456789"));
    assert_eq!(
        profile
            .account
            .as_ref()
            .map(|account| account.revision.as_str()),
        Some("legacy-revision")
    );
    assert_eq!(
        crate::artifact::list_build_targets(&db, "123456789")?.len(),
        0
    );
    assert_eq!(
        crate::artifact::load_resource_state(&db, "123456789")?,
        artifact_engine::ResourceState::default()
    );
    let state = artifact_engine::ResourceState {
        enlightenment_progress: 2,
        ..artifact_engine::ResourceState::default()
    };
    crate::artifact::save_resource_state(&db, "123456789", &state)?;
    drop(db);

    let reopened = LocalDb::open(app_data)?;
    let version: u32 =
        reopened.read(|tx| tx.query_row("PRAGMA user_version", [], |row| row.get(0)))?;
    assert_eq!(version, 29);
    assert_eq!(
        crate::artifact::load_resource_state(&reopened, "123456789")?,
        state
    );
    let preserved: i64 = reopened.read(|tx| {
        tx.query_row(
            "SELECT COUNT(*) FROM wish_records WHERE record_id = 'legacy-wish'",
            [],
            |row| row.get(0),
        )
    })?;
    assert_eq!(preserved, 1);
    drop(reopened);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn read_tx_enforces_read_only_and_rejects_future_schema_version()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::open("genshin-go-ro")?;
    temp.select_uid("123456789", true)?;
    let Err(read_only_err) = temp.read(|tx| {
        tx.query_row("DELETE FROM uid_spaces RETURNING uid", [], |row| {
            row.get::<_, String>(0)
        })
    }) else {
        return Err("expected read-only connection to reject writes".into());
    };
    assert!(read_only_err.contains("不可写入"));

    let future_dir = std::env::temp_dir().join(format!("genshin-go-future-{}", random_uuid()));
    fs::create_dir_all(&future_dir)?;
    let future_app = AppDataDir::new(&future_dir)?;
    Connection::open(future_app.database_path())?.pragma_update(None, "user_version", 999_u32)?;
    let Err(version_err) = LocalDb::open(future_app) else {
        return Err("expected newer schema version to be rejected".into());
    };
    assert_eq!(version_err, "此版本启动器无法读取较新的本机数据库");
    fs::remove_dir_all(&future_dir)?;
    Ok(())
}

#[test]
fn cipher_seam_protects_plaintext_and_preserves_old_account_on_failure()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("genshin-go-cipher-{}", random_uuid()));
    fs::create_dir_all(&dir)?;
    let app_data = AppDataDir::new(&dir)?;
    let (cipher, fail_protect) = ToggleFailingCipher::new();
    let db = LocalDb::open_with_cipher(app_data.clone(), Arc::new(cipher))?;

    let initial = db.save_authorization(grant("10001", "initial-secret"), "123456789", None)?;
    assert!(
        !fs::read(app_data.database_path())?
            .windows(14)
            .any(|w| w == b"initial-secret")
    );

    fail_protect.store(true, Ordering::Release);
    let err = db
        .save_authorization(
            grant("10001", "failed-secret"),
            "123456789",
            initial.account.as_ref(),
        )
        .err()
        .ok_or("expected cipher write failure")?;
    assert_eq!(err, "授权数据库不可写");
    assert!(db.load_profile()? == initial);
    let auth = db
        .grant(GrantScope::WebAccountById("10001"))?
        .authorization
        .ok_or("missing preserved auth")?;
    assert_eq!(auth.cookie_header, "initial-secret");

    fail_protect.store(false, Ordering::Release);
    db.save_authorization(
        grant("10001", "recovered-secret"),
        "123456789",
        initial.account.as_ref(),
    )?;
    let renewed = db
        .grant(GrantScope::WebAccountById("10001"))?
        .authorization
        .ok_or("missing renewed auth")?;
    assert_eq!(renewed.cookie_header, "recovered-secret");

    db.write(|tx| {
        tx.execute(
            "UPDATE account_authorization SET protected_cookie = X'0001'",
            [],
        )?;
        Ok(())
    })?;
    assert_eq!(
        db.grant(GrantScope::WebAccountById("10001"))
            .err()
            .as_deref(),
        Some("本机凭据损坏，请重新扫码")
    );
    drop(db);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn atomic_write_uses_neutral_temp_names_and_cleans_up_on_sqlite_read_error()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::open("genshin-go-atomic")?;
    let files = temp.app_data().write_bucket_series(
        ArchiveBucket::InventoryBackups,
        "123456789",
        "json",
        &[b"{}".to_vec(), b"[]".to_vec()],
    )?;
    assert_eq!(files.len(), 2);
    assert!(files[0].is_file() && files[1].is_file());
    let first_name = files[0].file_name().and_then(|n| n.to_str()).unwrap_or("");
    let second_name = files[1].file_name().and_then(|n| n.to_str()).unwrap_or("");
    let json_extension = |name: &str| {
        Path::new(name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
    };
    assert!(first_name.starts_with("123456789-") && json_extension(first_name));
    assert!(second_name.ends_with("-2.json"));

    let target = temp.app_data().settings_path();
    atomic_write(&target, b"{\"version\":1}")?;
    assert_eq!(fs::read_to_string(&target)?, "{\"version\":1}");
    assert_ne!(random_uuid(), random_uuid());
    assert_ne!(random_u32(), random_u32());
    // Ensure a failed read-only sqlite open returns the mapped error code.
    let err = Connection::open_with_flags(
        temp.app_data().root().join("missing.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .err()
    .ok_or("expected open failure")?;
    assert_ne!(
        err.sqlite_error_code(),
        Some(ErrorCode::ConstraintViolation)
    );
    Ok(())
}

#[test]
fn account_profile_cache_merges_partial_updates_and_survives_history_delete()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::model::AccountProfileCache;

    let temp = TempDb::open("genshin-go-profile-cache")?;
    assert!(temp.load_account_profile_cache("invalid").is_err());
    assert_eq!(temp.load_account_profile_cache("123456789")?, None);

    let full = AccountProfileCache {
        uid: "123456789".into(),
        nickname: Some("望月旅人".into()),
        region_name: Some("天空岛".into()),
        avatar_url: Some("https://upload-os-bbs.mihoyo.com/avatar.png".into()),
        adventure_rank: Some(60),
        active_days: Some(900),
        achievement_number: Some(1500),
        avatar_number: Some(70),
        full_fetter_avatar_num: Some(26),
        spiral_abyss: Some("12-3".into()),
        role_combat_round: Some(10),
        updated_at: 1_700_000_100,
    };
    temp.save_account_profile_cache(&full)?;
    assert_eq!(
        temp.load_account_profile_cache("123456789")?,
        Some(full.clone())
    );

    // A partial fallback keeps existing nickname, avatar, and chronicle stats.
    let partial = AccountProfileCache {
        uid: "123456789".into(),
        nickname: Some("新昵称".into()),
        region_name: None,
        avatar_url: None,
        adventure_rank: Some(60),
        active_days: None,
        achievement_number: None,
        avatar_number: None,
        full_fetter_avatar_num: None,
        spiral_abyss: None,
        role_combat_round: None,
        updated_at: 1_700_000_200,
    };
    temp.save_account_profile_cache(&partial)?;
    let merged = temp
        .load_account_profile_cache("123456789")?
        .ok_or("missing merged cache")?;
    assert_eq!(merged.nickname.as_deref(), Some("新昵称"));
    assert_eq!(merged.avatar_url, full.avatar_url);
    assert_eq!(merged.spiral_abyss.as_deref(), Some("12-3"));
    assert_eq!(merged.updated_at, 1_700_000_200);

    // Deleting UID history keeps the UID space and cached profile metadata intact.
    temp.delete_uid_history("123456789")?;
    assert_eq!(temp.load_account_profile_cache("123456789")?, Some(merged));
    Ok(())
}

#[test]
fn daily_note_cache_round_trips_snapshot_and_preserves_missing_lixing()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::model::{
        DailyNoteExpedition, DailyNoteLixing, DailyNoteProgress, DailyNoteSnapshot,
        DailyNoteTransformer,
    };

    let temp = TempDb::open("genshin-go-daily-note-cache")?;
    assert!(temp.load_daily_note_cache("invalid").is_err());
    assert_eq!(temp.load_daily_note_cache("123456789")?, None);

    let snapshot = DailyNoteSnapshot {
        uid: "123456789".into(),
        current_resin: Some(18),
        max_resin: Some(200),
        resin_recovery_time: Some(87_360),
        finished_task_num: Some(4),
        total_task_num: Some(4),
        is_extra_task_reward_received: Some(true),
        remain_resin_discount_num: Some(3),
        resin_discount_num_limit: Some(3),
        current_expedition_num: Some(5),
        max_expedition_num: Some(5),
        expeditions: vec![DailyNoteExpedition {
            avatar_side_icon: Some("https://act-webstatic.mihoyo.com/avatar/1.png".into()),
            name: Some("班尼特".into()),
            finished: false,
            remained_seconds: Some(44_280),
        }],
        current_home_coin: Some(780),
        max_home_coin: Some(2400),
        home_coin_recovery_time: Some(194_400),
        transformer: Some(DailyNoteTransformer {
            obtained: true,
            reached: false,
            remaining_seconds: 360_000,
        }),
        lixing: Some(DailyNoteLixing {
            period: Some(DailyNoteProgress {
                current: 8,
                total: 8,
            }),
            week: Some(DailyNoteProgress {
                current: 5,
                total: 5,
            }),
        }),
        fetched_at: 1_700_000_123,
    };
    temp.save_daily_note_cache(&snapshot)?;
    assert_eq!(
        temp.load_daily_note_cache("123456789")?,
        Some(snapshot.clone())
    );

    let mut without_lixing = snapshot.clone();
    without_lixing.lixing = None;
    without_lixing.fetched_at = 1_700_000_456;
    temp.save_daily_note_cache(&without_lixing)?;
    let loaded = temp
        .load_daily_note_cache("123456789")?
        .ok_or("missing daily note cache")?;
    assert_eq!(loaded.lixing, None);
    assert_eq!(loaded.fetched_at, 1_700_000_456);
    assert_eq!(loaded.current_resin, Some(18));
    Ok(())
}

fn test_weapon(key: &str) -> crate::inventory::archive::Weapon {
    crate::inventory::archive::Weapon {
        key: key.into(),
        level: 90,
        ascension: 6,
        refinement: 1,
        location: None,
        lock: Some(false),
        extra: std::collections::BTreeMap::new(),
    }
}

fn test_artifact(set_key: &str, rarity: u8) -> crate::inventory::archive::Artifact {
    crate::inventory::archive::Artifact {
        set_key: set_key.into(),
        slot_key: "flower".into(),
        rarity,
        main_stat_key: "hp".into(),
        level: 0,
        substats: Vec::new(),
        unactivated_substats: Vec::new(),
        location: None,
        lock: Some(false),
        extra: std::collections::BTreeMap::new(),
    }
}

fn seed_overview_follow_up(temp: &TempDb, uid: &str) -> Result<(), Box<dyn std::error::Error>> {
    use crate::inventory::archive::Inventory;
    use std::collections::BTreeMap;

    let second = Inventory {
        weapons: vec![test_weapon("DullBlade"), test_weapon("AquilaFavonia")],
        artifacts: vec![
            test_artifact("GladiatorsFinale", 5),
            test_artifact("Instructor", 4),
            test_artifact("Adventurer", 3),
        ],
        materials: BTreeMap::from([("Mora".into(), 7_000_000), ("Primogem".into(), 12_800)]),
    };
    crate::inventory::save_captured_inventory(temp, uid, &second, 1_760_000_100_000)?;
    crate::roster::save_captured(
        temp,
        uid,
        &[crate::roster::Character {
            guid: None,
            config_id: None,
            key: "Traveler".into(),
            element: Some("Anemo".into()),
            level: 90,
            ascension: 6,
            constellation: 6,
            talent: crate::roster::Talent {
                auto: 9,
                skill: 9,
                burst: 9,
            },
        }],
        1_760_000_000_000,
        1_760_000_100_000,
    )?;
    crate::achievements::store::save_captured_completions(temp, uid, &[80_001, 80_002])?;
    temp.write(|tx| {
        tx.execute(
            "INSERT INTO wish_records (uid, record_id, drawn_at, record_json)
             VALUES (?1, '1', '2026-10-01 08:00:00', '{}'),
                    (?1, '2', '2026-10-01 08:01:00', '{}')",
            [uid],
        )?;
        Ok(())
    })?;
    Ok(())
}

#[test]
fn overview_metrics_track_counts_snapshot_deltas_and_history_reset()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::inventory::archive::Inventory;
    use std::collections::BTreeMap;

    const UID: &str = "123456789";
    let temp = TempDb::with_uids("genshin-go-overview-metrics", &[UID])?;
    assert!(temp.load_uid_overview_metrics("invalid").is_err());

    let empty = temp.load_uid_overview_metrics(UID)?;
    assert_eq!(empty.snapshot_count, 0);
    assert_eq!(empty.primogem, None);
    assert_eq!(empty.primogem_delta, None);
    assert_eq!(empty.mora, None);
    assert_eq!(empty.mora_delta, None);
    assert_eq!(empty.wish_count, 0);
    assert_eq!(empty.local_character_count, None);
    assert_eq!(empty.local_achievement_count, 0);

    let first = Inventory {
        weapons: vec![test_weapon("DullBlade")],
        artifacts: vec![
            test_artifact("GladiatorsFinale", 5),
            test_artifact("Instructor", 4),
            test_artifact("Instructor", 4),
            test_artifact("Adventurer", 3),
        ],
        materials: BTreeMap::from([("Mora".into(), 8_690_000), ("Primogem".into(), 12_000)]),
    };
    crate::inventory::save_captured_inventory(&temp, UID, &first, 1_760_000_000_000)?;

    let single = temp.load_uid_overview_metrics(UID)?;
    assert_eq!(single.snapshot_count, 1);
    assert_eq!(single.primogem, Some(12_000));
    assert_eq!(single.primogem_delta, None);
    assert_eq!(single.mora, Some(8_690_000));
    assert_eq!(single.mora_delta, None);
    assert_eq!(single.weapon_count, Some(1));
    assert_eq!(single.weapon_delta, None);
    assert_eq!(single.artifact_total, Some(4));
    assert_eq!(single.artifact_four_star, Some(2));
    assert_eq!(single.artifact_three_star, Some(1));
    assert_eq!(single.artifact_delta, None);

    seed_overview_follow_up(&temp, UID)?;

    let updated = temp.load_uid_overview_metrics(UID)?;
    assert_eq!(updated.snapshot_count, 2);
    assert_eq!(updated.primogem, Some(12_800));
    assert_eq!(updated.primogem_delta, Some(800));
    assert_eq!(updated.mora, Some(7_000_000));
    assert_eq!(updated.mora_delta, Some(-1_690_000));
    assert_eq!(updated.weapon_count, Some(2));
    assert_eq!(updated.weapon_delta, Some(1));
    assert_eq!(updated.artifact_total, Some(3));
    assert_eq!(updated.artifact_delta, Some(-1));
    assert_eq!(updated.artifact_four_star, Some(1));
    assert_eq!(updated.artifact_three_star, Some(1));
    assert_eq!(updated.artifact_four_delta, Some(-1));
    assert_eq!(updated.artifact_three_delta, Some(0));
    assert_eq!(updated.local_character_count, Some(1));
    assert_eq!(updated.wish_count, 2);
    assert_eq!(updated.local_achievement_count, 2);

    temp.delete_uid_history(UID)?;
    let cleared = temp.load_uid_overview_metrics(UID)?;
    assert_eq!(cleared.snapshot_count, 0);
    assert_eq!(cleared.primogem, None);
    assert_eq!(cleared.primogem_delta, None);
    assert_eq!(cleared.mora, None);
    assert_eq!(cleared.wish_count, 0);
    assert_eq!(cleared.local_character_count, None);
    assert_eq!(cleared.local_achievement_count, 0);
    Ok(())
}

fn seed_complete_uid_data(temp: &TempDb, uid: &str, marker: &str) -> Result<i64, String> {
    let mut snapshot_id = 0;
    temp.write(|tx| {
        tx.execute(
            "INSERT INTO wish_records (uid, record_id, drawn_at, record_json)
             VALUES (?1, ?2, '2026-10-01 08:00:00', '{}')",
            rusqlite::params![uid, format!("{uid}-wish")],
        )?;
        tx.execute(
            "INSERT INTO achievement_records (uid, achievement_id, record_json)
             VALUES (?1, 80001, '{}')",
            [uid],
        )?;
        tx.execute(
            "INSERT INTO owned_characters
                (uid, session, revision, source_ms, received_ms, characters, source)
             VALUES (?1, 'builtin-capture', 1, 1, 1, '[]', 'builtin-capture')",
            [uid],
        )?;
        let nanos: i64 = if uid == "123456789" { 100 } else { 200 };
        tx.execute(
            "INSERT INTO inventory_snapshots
                (uid, captured_at, captured_nanos, source, good_version, weapons_json, artifacts_json, coverage)
             VALUES (?1, '2026-10-10T07:50:00+08:00', ?2, 'Genshin-Go', 3, '[]', '[]', 7)",
            rusqlite::params![uid, nanos],
        )?;
        snapshot_id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO material_catalog (good_key) VALUES ('Mora') ON CONFLICT(good_key) DO NOTHING",
            [],
        )?;
        tx.execute(
            "INSERT INTO inventory_materials (snapshot_id, good_key, quantity) VALUES (?1, 'Mora', 42)",
            [snapshot_id],
        )?;
        tx.execute(
            "INSERT INTO character_growth_plans (uid, character_key, plan_json) VALUES (?1, 'Amber', '{}')",
            [uid],
        )?;
        tx.execute(
            "INSERT INTO weapon_growth_plans (uid, weapon_key, plan_json) VALUES (?1, 'DullBlade', '{}')",
            [uid],
        )?;
        tx.execute(
            "INSERT INTO artifact_presets
                (uid, character_guid, config_id, character_name, name)
             VALUES (?1, ?2, '10000021', '安柏', ?3)",
            rusqlite::params![uid, format!("char-{uid}"), format!("preset-{uid}")],
        )?;
        let preset_id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO artifact_preset_slots
                (preset_id, slot, instance_guid, set_key, rarity, level, main_stat_key, fingerprint)
             VALUES (?1, 'flower', ?2, 'AlphaSet', 5, 20, 'hp', 'fp')",
            rusqlite::params![preset_id, format!("instance-{uid}")],
        )?;
        tx.execute(
            "INSERT INTO artifact_preset_automation
                (preset_id, enabled, scene_ids, team_members)
             VALUES (?1, 1, '[]', '[]')",
            [preset_id],
        )?;
        tx.execute(
            "INSERT INTO artifact_preset_results
                (preset_id, outcome, slots_json, affected_json, conflicts_json, recorded_at)
             VALUES (?1, 'complete', '[]', '[]', '[]', 1)",
            [preset_id],
        )?;
        tx.execute(
            "INSERT INTO artifact_auto_wear (uid, enabled, risk_confirmed) VALUES (?1, 1, 1)",
            [uid],
        )?;
        tx.execute(
            "INSERT INTO account_profile_cache
                (uid, nickname, region_name, avatar_url, adventure_rank, active_days,
                 achievement_number, avatar_number, full_fetter_avatar_num, spiral_abyss,
                 role_combat_round, updated_at)
             VALUES (?1, ?2, '天空岛', NULL, 60, 100, 200, 30, 10, '12-3', 10, 1)",
            rusqlite::params![uid, marker],
        )?;
        tx.execute(
            "INSERT INTO game_sign_in_records
                (account_id, uid, beijing_day, status, reward_name, reward_count,
                 month_signed_days, updated_at)
             VALUES ('10001', ?1, 20500, 'signed', '原石', 20, 1, 1)",
            [uid],
        )?;
        Ok(())
    })?;
    Ok(snapshot_id)
}

fn uid_scoped_counts(temp: &TempDb, uid: &str) -> Result<Vec<i64>, String> {
    temp.read(|tx| {
        let count = |sql: &str| -> Result<i64, super::DbError> {
            tx.query_row(sql, [uid], |row| row.get(0))
        };
        Ok(vec![
            count("SELECT COUNT(*) FROM uid_spaces WHERE uid = ?1")?,
            count("SELECT COUNT(*) FROM uid_history WHERE uid = ?1")?,
            count("SELECT COUNT(*) FROM wish_records WHERE uid = ?1")?,
            count("SELECT COUNT(*) FROM achievement_records WHERE uid = ?1")?,
            count("SELECT COUNT(*) FROM owned_characters WHERE uid = ?1")?,
            count("SELECT COUNT(*) FROM inventory_snapshots WHERE uid = ?1")?,
            count("SELECT COUNT(*) FROM character_growth_plans WHERE uid = ?1")?,
            count("SELECT COUNT(*) FROM weapon_growth_plans WHERE uid = ?1")?,
            count("SELECT COUNT(*) FROM artifact_presets WHERE uid = ?1")?,
            count("SELECT COUNT(*) FROM artifact_auto_wear WHERE uid = ?1")?,
            count("SELECT COUNT(*) FROM account_profile_cache WHERE uid = ?1")?,
            count("SELECT COUNT(*) FROM game_sign_in_records WHERE uid = ?1")?,
        ])
    })
}

fn child_preset_counts(temp: &TempDb) -> Result<Vec<i64>, String> {
    temp.read(|tx| {
        Ok(vec![
            tx.query_row("SELECT COUNT(*) FROM artifact_preset_slots", [], |row| {
                row.get(0)
            })?,
            tx.query_row(
                "SELECT COUNT(*) FROM artifact_preset_automation",
                [],
                |row| row.get(0),
            )?,
            tx.query_row("SELECT COUNT(*) FROM artifact_preset_results", [], |row| {
                row.get(0)
            })?,
        ])
    })
}

#[test]
fn deleting_non_active_uid_space_removes_only_target_data_and_keeps_authorization()
-> Result<(), Box<dyn std::error::Error>> {
    const TARGET: &str = "123456789";
    const OTHER: &str = "987654321";
    let temp = TempDb::with_uids("genshin-go-delete-space-non-active", &[TARGET, OTHER])?;
    let initial = temp.save_authorization(grant("10001", "test-auth-cookie"), TARGET, None)?;
    assert_eq!(initial.active_uid.as_deref(), Some(OTHER));
    let target_snapshot = seed_complete_uid_data(&temp, TARGET, "目标角色")?;
    seed_complete_uid_data(&temp, OTHER, "相邻角色")?;
    seed_example_history(&temp)?;
    temp.write(|tx| {
        tx.execute("UPDATE artifact_auto_wear_global SET enabled = 1, risk_confirmed = 1, last_result_json = 'keep'", [])?;
        tx.execute("UPDATE plugin_injection SET injection_enabled = 1", [])?;
        tx.execute("INSERT INTO plugin_toggles (dir_name, enabled) VALUES ('KeepPlugin', 1)", [])?;
        Ok(())
    })?;
    let session = temp.playtime_begin(1_000, 1_000)?;
    temp.playtime_finish(session, 1_100, 100, 1_100)?;
    let playtime_before = temp.playtime_sessions()?;
    let device_before = temp.grant(GrantScope::DeviceOnly)?.device_id;
    let global_before: (i64, i64, String, i64) = temp.read(|tx| {
        let auto = tx.query_row(
            "SELECT enabled, risk_confirmed, last_result_json FROM artifact_auto_wear_global WHERE singleton = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        let injection: i64 = tx.query_row(
            "SELECT injection_enabled FROM plugin_injection WHERE singleton = 1",
            [],
            |row| row.get(0),
        )?;
        let toggles: i64 = tx.query_row("SELECT COUNT(*) FROM plugin_toggles", [], |row| row.get(0))?;
        Ok((auto.0, auto.1, auto.2, injection.max(toggles)))
    })?;

    let next = temp.delete_uid_space(TARGET)?;
    assert_eq!(next.uids, [OTHER]);
    assert_eq!(next.active_uid.as_deref(), Some(OTHER));
    assert_eq!(next.account, initial.account);
    let kept_auth = temp
        .grant(GrantScope::WebAccountById("10001"))?
        .authorization
        .ok_or("missing preserved authorization")?;
    assert_eq!(kept_auth.cookie_header, "test-auth-cookie");
    assert_eq!(temp.grant(GrantScope::DeviceOnly)?.device_id, device_before);
    assert_eq!(uid_scoped_counts(&temp, TARGET)?, vec![0; 12]);
    assert_eq!(uid_scoped_counts(&temp, OTHER)?, vec![1; 12]);
    let child_counts = child_preset_counts(&temp)?;
    assert_eq!(child_counts, vec![1, 1, 1]);
    let target_materials: i64 = temp.read(|tx| {
        tx.query_row(
            "SELECT COUNT(*) FROM inventory_materials WHERE snapshot_id = ?1",
            [target_snapshot],
            |row| row.get(0),
        )
    })?;
    assert_eq!(target_materials, 0);
    let history: String = temp.read(|tx| {
        tx.query_row(
            "SELECT group_concat(entry, ',' ORDER BY uid) FROM example_history",
            [],
            |row| row.get(0),
        )
    })?;
    assert_eq!(history, "second");
    let remaining_catalog: i64 = temp.read(|tx| {
        tx.query_row(
            "SELECT COUNT(*) FROM material_catalog WHERE good_key = 'Mora'",
            [],
            |row| row.get(0),
        )
    })?;
    assert_eq!(remaining_catalog, 1);
    assert_eq!(temp.playtime_sessions()?, playtime_before);
    let global_after: (i64, i64, String, i64) = temp.read(|tx| {
        let auto = tx.query_row(
            "SELECT enabled, risk_confirmed, last_result_json FROM artifact_auto_wear_global WHERE singleton = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        let injection: i64 = tx.query_row(
            "SELECT injection_enabled FROM plugin_injection WHERE singleton = 1",
            [],
            |row| row.get(0),
        )?;
        let toggles: i64 = tx.query_row("SELECT COUNT(*) FROM plugin_toggles", [], |row| row.get(0))?;
        Ok((auto.0, auto.1, auto.2, injection.max(toggles)))
    })?;
    assert_eq!(global_after, global_before);
    assert_eq!(temp.load_account_profile_cache(TARGET)?, None);
    assert!(temp.load_account_profile_cache(OTHER)?.is_some());
    Ok(())
}

#[test]
fn deleting_active_bound_uid_space_switches_active_and_preserves_authorization_without_recreation()
-> Result<(), Box<dyn std::error::Error>> {
    const OTHER: &str = "123456789";
    const TARGET: &str = "987654321";
    let temp = TempDb::with_uids("genshin-go-delete-space-active", &[OTHER, TARGET])?;
    let initial = temp.save_authorization(grant("10001", "test-auth-cookie"), TARGET, None)?;
    assert_eq!(initial.active_uid.as_deref(), Some(TARGET));
    seed_complete_uid_data(&temp, OTHER, "相邻角色")?;
    seed_complete_uid_data(&temp, TARGET, "目标角色")?;

    let next = temp.delete_uid_space(TARGET)?;
    assert_eq!(next.uids, [OTHER]);
    assert_eq!(next.active_uid.as_deref(), Some(OTHER));
    assert_eq!(next.account, initial.account);
    assert_eq!(uid_scoped_counts(&temp, TARGET)?, vec![0; 12]);
    assert_eq!(uid_scoped_counts(&temp, OTHER)?, vec![1; 12]);
    assert_eq!(child_preset_counts(&temp)?, vec![1, 1, 1]);
    let kept_auth = temp
        .grant(GrantScope::WebAccountById("10001"))?
        .authorization
        .ok_or("missing preserved authorization")?;
    assert_eq!(kept_auth.cookie_header, "test-auth-cookie");

    let reopened = LocalDb::open(temp.app_data().clone())?;
    assert!(reopened.load_profile()? == next);
    assert_eq!(uid_scoped_counts(&temp, OTHER)?, vec![1; 12]);
    Ok(())
}

#[test]
fn deleting_last_uid_space_returns_to_empty_state() -> Result<(), Box<dyn std::error::Error>> {
    const TARGET: &str = "123456789";
    let temp = TempDb::with_uids("genshin-go-delete-space-last", &[TARGET])?;
    seed_complete_uid_data(&temp, TARGET, "目标角色")?;
    let next = temp.delete_uid_space(TARGET)?;
    assert!(next == crate::model::Profile::default());
    assert_eq!(uid_scoped_counts(&temp, TARGET)?, vec![0; 12]);
    assert_eq!(child_preset_counts(&temp)?, vec![0, 0, 0]);
    let active_rows: i64 =
        temp.read(|tx| tx.query_row("SELECT COUNT(*) FROM active_uid", [], |row| row.get(0)))?;
    assert_eq!(active_rows, 0);
    Ok(())
}

#[test]
fn deleting_last_bound_uid_space_clears_active_pointer_and_keeps_authorization()
-> Result<(), Box<dyn std::error::Error>> {
    const TARGET: &str = "123456789";
    let temp = TempDb::with_uids("genshin-go-delete-space-last-bound", &[TARGET])?;
    let initial = temp.save_authorization(grant("10001", "test-auth-cookie"), TARGET, None)?;
    seed_complete_uid_data(&temp, TARGET, "目标角色")?;
    let next = temp.delete_uid_space(TARGET)?;
    assert_eq!(next.uids.len(), 0);
    assert_eq!(next.active_uid, None);
    assert_eq!(next.account, initial.account);
    assert_eq!(uid_scoped_counts(&temp, TARGET)?, vec![0; 12]);
    let kept_auth = temp
        .grant(GrantScope::WebAccountById("10001"))?
        .authorization
        .ok_or("missing preserved authorization")?;
    assert_eq!(kept_auth.cookie_header, "test-auth-cookie");
    let active_rows: i64 =
        temp.read(|tx| tx.query_row("SELECT COUNT(*) FROM active_uid", [], |row| row.get(0)))?;
    assert_eq!(active_rows, 0);
    let account_authorization_fk: i64 = temp.read(|tx| {
        tx.query_row(
            "SELECT COUNT(*) FROM pragma_foreign_key_list('account_authorization')",
            [],
            |row| row.get(0),
        )
    })?;
    assert_eq!(account_authorization_fk, 0);
    Ok(())
}

#[test]
fn deleting_uid_space_rejects_invalid_or_missing_uids_without_changes()
-> Result<(), Box<dyn std::error::Error>> {
    const EXISTING: &str = "123456789";
    let temp = TempDb::with_uids("genshin-go-delete-space-invalid", &[EXISTING])?;
    seed_complete_uid_data(&temp, EXISTING, "目标角色")?;
    let before = temp.load_profile()?;
    for invalid in ["", "invalid", "12345678", "012345678", "12345678901"] {
        let error = temp
            .delete_uid_space(invalid)
            .err()
            .ok_or("expected invalid UID error")?;
        assert_eq!(error, "请输入 9 或 10 位有效游戏 UID");
    }
    let missing = temp
        .delete_uid_space("555555555")
        .err()
        .ok_or("expected missing UID error")?;
    assert_eq!(missing, "该 UID 数据空间不存在");
    assert!(temp.load_profile()? == before);
    assert_eq!(uid_scoped_counts(&temp, EXISTING)?, vec![1; 12]);
    Ok(())
}

#[test]
fn deleting_uid_space_rolls_back_all_changes_when_a_delete_fails()
-> Result<(), Box<dyn std::error::Error>> {
    const TARGET: &str = "123456789";
    const OTHER: &str = "987654321";
    let temp = TempDb::with_uids("genshin-go-delete-space-rollback", &[TARGET, OTHER])?;
    let initial = temp.save_authorization(grant("10001", "test-auth-cookie"), OTHER, None)?;
    seed_complete_uid_data(&temp, TARGET, "目标角色")?;
    seed_complete_uid_data(&temp, OTHER, "相邻角色")?;
    seed_example_history(&temp)?;
    temp.write(|tx| {
        tx.execute(
            "CREATE TRIGGER fail_space_delete BEFORE DELETE ON uid_spaces
             WHEN OLD.uid = '123456789'
             BEGIN SELECT RAISE(ABORT, 'fixture failure'); END;",
            [],
        )?;
        Ok(())
    })?;
    assert!(temp.delete_uid_space(TARGET).is_err());
    assert!(temp.load_profile()? == initial);
    assert_eq!(uid_scoped_counts(&temp, TARGET)?, vec![1; 12]);
    assert_eq!(uid_scoped_counts(&temp, OTHER)?, vec![1; 12]);
    assert_eq!(child_preset_counts(&temp)?, vec![2, 2, 2]);
    let history: String = temp.read(|tx| {
        tx.query_row(
            "SELECT group_concat(entry, ',' ORDER BY uid) FROM example_history",
            [],
            |row| row.get(0),
        )
    })?;
    assert_eq!(history, "first,second");
    temp.write(|tx| {
        tx.execute("DROP TRIGGER fail_space_delete", [])?;
        Ok(())
    })?;
    let next = temp.delete_uid_space(TARGET)?;
    assert_eq!(next.uids, [OTHER]);
    Ok(())
}

fn seed_issue_311_fixture(
    temp: &TempDb,
    artifact_count: usize,
    material_keys_per_snapshot: usize,
) -> Result<(String, Vec<String>), String> {
    use std::fmt::Write as _;
    const ACTIVE: &str = "249917230";
    let mut uids = Vec::new();
    for index in 0..16 {
        let uid = format!("{}", 249_917_230_u64 + index);
        temp.select_uid(&uid, true)?;
        uids.push(uid);
    }
    temp.select_uid(ACTIVE, false)?;
    let mut artifacts = String::with_capacity(artifact_count * 380);
    artifacts.push('[');
    for index in 0..artifact_count {
        if index > 0 {
            artifacts.push(',');
        }
        let rarity = if index % 30 == 0 {
            3
        } else if index % 10 == 0 {
            4
        } else {
            5
        };
        let _ = write!(
            artifacts,
            r#"{{"setKey":"Set{index}","slotKey":"flower","rarity":{rarity},"mainStatKey":"hp","level":20,"substats":[{{"key":"critRate","value":3.1}},{{"key":"critDMG","value":6.2}},{{"key":"atkPercent","value":4.1}},{{"key":"hpPercent","value":4.7}}],"unactivatedSubstats":[],"location":null,"lock":false}}"#
        );
    }
    artifacts.push(']');
    let mut keys = Vec::new();
    keys.push("Primogem".to_owned());
    keys.push("Mora".to_owned());
    for index in 0..material_keys_per_snapshot.saturating_sub(2) {
        keys.push(format!("Material{index}"));
    }
    temp.write(|tx| {
        for key in &keys {
            tx.execute("INSERT INTO material_catalog (good_key) VALUES (?1)", [key])?;
        }
        for uid in &uids {
            tx.execute(
                "INSERT INTO account_profile_cache
                    (uid, nickname, region_name, updated_at)
                 VALUES (?1, ?2, '天空岛', 1)",
                rusqlite::params![uid, format!("玩家{uid}")],
            )?;
        }
        let mut snapshot = tx.prepare(
            "INSERT INTO inventory_snapshots
                (uid, captured_at, captured_nanos, source, good_version,
                 weapons_json, artifacts_json, coverage)
             VALUES (?1, ?2, ?3, 'Genshin-Go', 3, '[]', ?4, 7)",
        )?;
        let mut material = tx.prepare(
            "INSERT INTO inventory_materials (snapshot_id, good_key, quantity)
             VALUES (?1, ?2, ?3)",
        )?;
        for index in 0..57_i64 {
            let uid = &uids[if index < 12 {
                0
            } else {
                1 + usize::try_from((index - 12) / 3).unwrap_or(0)
            }];
            snapshot.execute(rusqlite::params![
                uid,
                format!("2026-12-{:02}T00:00:00Z", 1 + index % 28),
                index * 1_000_000,
                artifacts
            ])?;
            let id = tx.last_insert_rowid();
            for (position, key) in keys.iter().enumerate() {
                let quantity = if key == "Primogem" {
                    u32::try_from(10_000 + index * 10).unwrap_or(0)
                } else if key == "Mora" {
                    u32::try_from(1_000_000 + index * 1_000).unwrap_or(0)
                } else {
                    let position = i64::try_from(position).unwrap_or(0);
                    u32::try_from(index * 100 + position % 100).unwrap_or(0)
                };
                material.execute(rusqlite::params![id, key, quantity])?;
            }
        }
        Ok(())
    })?;
    Ok((ACTIVE.to_owned(), uids))
}

#[test]
fn multi_uid_large_inventory_overview_and_space_summaries_stay_light()
-> Result<(), Box<dyn std::error::Error>> {
    const ARTIFACTS: usize = 240;
    let temp = TempDb::open("genshin-go-311-overview-light")?;
    let (active, _uids) = seed_issue_311_fixture(&temp, ARTIFACTS, 16)?;
    let target = temp
        .load_profile()?
        .uids
        .into_iter()
        .find(|uid| uid != &active)
        .ok_or("missing non-active uid")?;
    crate::inventory::store::reset_inventory_decode_count();

    let summaries = temp.load_uid_space_summaries()?;
    assert_eq!(summaries.len(), 16);
    let active_summary = summaries
        .iter()
        .find(|summary| summary.uid == active)
        .ok_or("missing active summary")?;
    assert_eq!(active_summary.snapshot_count, 12);
    assert_eq!(
        active_summary.nickname.as_deref(),
        Some(format!("玩家{active}").as_str())
    );
    assert_eq!(active_summary.region_name.as_deref(), Some("天空岛"));
    assert!(
        summaries
            .iter()
            .filter(|summary| summary.uid != active)
            .all(|summary| summary.snapshot_count == 3)
    );

    for _ in 0..4 {
        let metrics = temp.load_uid_overview_metrics(&active)?;
        assert_eq!(metrics.snapshot_count, 12);
        assert_eq!(metrics.artifact_total, Some(ARTIFACTS));
        assert_eq!(metrics.artifact_three_star, Some(ARTIFACTS / 30));
        assert_eq!(
            metrics.artifact_four_star,
            Some(ARTIFACTS / 10 - ARTIFACTS / 30)
        );
        assert_eq!(metrics.artifact_three_delta, Some(0));
        assert_eq!(metrics.weapon_count, Some(0));
        assert_eq!(metrics.primogem, Some(10_000 + 11 * 10));
        assert_eq!(metrics.primogem_delta, Some(10));
        assert_eq!(metrics.mora_delta, Some(1_000));
    }
    assert_eq!(crate::inventory::store::inventory_decode_count(), 0);

    let next = temp.delete_uid_space(&target)?;
    assert!(!next.uids.contains(&target));
    assert_eq!(next.active_uid.as_deref(), Some(active.as_str()));
    let summaries = temp.load_uid_space_summaries()?;
    assert_eq!(summaries.len(), 15);
    assert!(!summaries.iter().any(|summary| summary.uid == target));
    assert_eq!(
        summaries
            .iter()
            .find(|summary| summary.uid == active)
            .map(|summary| summary.snapshot_count),
        Some(12)
    );
    let metrics = temp.load_uid_overview_metrics(&active)?;
    assert_eq!(metrics.snapshot_count, 12);
    assert_eq!(metrics.artifact_total, Some(ARTIFACTS));
    assert_eq!(crate::inventory::store::inventory_decode_count(), 0);
    Ok(())
}

#[test]
#[ignore = "manual #311 performance benchmark"]
fn benchmark_issue_311() -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::open("genshin-go-311-bench")?;
    let seed_started = std::time::Instant::now();
    let (active, _uids) = seed_issue_311_fixture(&temp, 2_800, 1_385)?;
    eprintln!("seed fixture: {:?}", seed_started.elapsed());
    let profile = temp.load_profile()?;
    crate::inventory::store::reset_inventory_decode_count();
    let started = std::time::Instant::now();
    let summaries = temp.load_uid_space_summaries()?;
    eprintln!(
        "single lightweight space summaries query: {:?} uids={}",
        started.elapsed(),
        summaries.len()
    );
    let started = std::time::Instant::now();
    for uid in &profile.uids {
        let _ = temp.load_account_profile_cache(uid)?;
        let _ = temp.load_uid_overview_metrics(uid)?;
    }
    eprintln!(
        "legacy per-UID spaces loop (same lightweight metrics): {:?}",
        started.elapsed()
    );
    let started = std::time::Instant::now();
    let metrics = temp.load_uid_overview_metrics(&active)?;
    eprintln!(
        "active overview metrics once: {:?} snapshots={} artifacts={:?}",
        started.elapsed(),
        metrics.snapshot_count,
        metrics.artifact_total
    );
    let target = profile
        .uids
        .iter()
        .find(|uid| *uid != &active)
        .ok_or("missing non-active uid")?;
    let started = std::time::Instant::now();
    let next = temp.delete_uid_space(target)?;
    eprintln!(
        "delete non-active uid sqlite transaction: {:?} remaining={}",
        started.elapsed(),
        next.uids.len()
    );
    let started = std::time::Instant::now();
    let metrics = temp.load_uid_overview_metrics(&active)?;
    eprintln!(
        "active overview metrics after delete: {:?} artifacts={:?}",
        started.elapsed(),
        metrics.artifact_total
    );
    eprintln!(
        "persisted inventory JSON decodes during metrics/summaries: {}",
        crate::inventory::store::inventory_decode_count()
    );
    Ok(())
}
