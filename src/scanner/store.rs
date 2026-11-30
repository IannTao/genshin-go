use super::protocol::{Character, Snapshot};
use crate::{local_db::LocalDb, profile::Profile};
use rusqlite::params;
use std::path::PathBuf;

pub(super) struct Settings {
    pub program: PathBuf,
    pub port: u16,
}

impl Settings {
    pub(super) fn load(db: &LocalDb) -> Result<Option<Self>, String> {
        db.read(|tx| {
            tx.query_optional(
                "SELECT program, port FROM scanner_settings WHERE singleton=1",
                [],
                |row| {
                    Ok(Self {
                        program: PathBuf::from(row.get::<_, String>(0)?),
                        port: row.get(1)?,
                    })
                },
            )
        })
    }

    pub(super) fn validate_program(&self) -> Result<(), String> {
        if !self.program.is_absolute()
            || !self.program.is_file()
            || !self
                .program
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("GGScanner.exe"))
        {
            return Err("找不到选定的 GGScanner.exe，请重新选择抓包版程序".into());
        }
        Ok(())
    }

    pub(super) fn save(&self, db: &LocalDb) -> Result<(), String> {
        self.validate_program()?;
        let program = self.program.to_str().ok_or("程序路径无效")?.to_owned();
        let port = self.port;
        db.write(|tx| {
            tx.execute(
                "INSERT INTO scanner_settings VALUES (1, ?1, ?2)
             ON CONFLICT(singleton) DO UPDATE SET program=excluded.program, port=excluded.port",
                params![program, port],
            )?;
            Ok(())
        })
    }

    pub(super) fn disable(db: &LocalDb) -> Result<(), String> {
        db.write(|tx| {
            tx.execute("DELETE FROM scanner_settings WHERE singleton=1", [])?;
            Ok(())
        })
    }
}

pub(super) fn save_roster(
    db: &LocalDb,
    snapshot: &Snapshot,
    characters: &[Character],
    received: i64,
) -> Result<Option<Profile>, String> {
    let uid = snapshot.uid();
    let json = serde_json::to_string(characters).map_err(|e| e.to_string())?;
    db.write(|tx| {
        tx.ensure_uid_space(uid)?;
        let changed = tx.execute(
            "INSERT INTO owned_characters (uid, session, revision, source_ms, received_ms, characters)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(uid) DO UPDATE SET session=excluded.session, revision=excluded.revision,
             source_ms=excluded.source_ms, received_ms=excluded.received_ms, characters=excluded.characters
             WHERE (session=excluded.session AND revision<excluded.revision AND source_ms<=excluded.source_ms)
                OR (session<>excluded.session AND source_ms<excluded.source_ms)",
            params![
                uid,
                snapshot.session_id,
                snapshot.revision,
                snapshot.updated_at,
                received,
                json
            ],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        tx.ensure_active_uid(uid)?;
        tx.snapshot().map(Some)
    })
}

/// Saves a roster captured from the built-in packet pipeline for one UID.
///
/// The built-in source reports a single complete roster per login, so every
/// save uses the same synthetic session and a receive-time revision. The write
/// guard still rejects replay or a system clock moving backwards, keeping the
/// stored roster and its receive time monotonic.
pub(super) fn save_captured_roster(
    db: &LocalDb,
    uid: &str,
    characters: &[Character],
    source_ms: i64,
    received_ms: i64,
) -> Result<Option<Profile>, String> {
    let json = serde_json::to_string(characters).map_err(|e| e.to_string())?;
    db.write(|tx| {
        tx.ensure_uid_space(uid)?;
        let changed = tx.execute(
            "INSERT INTO owned_characters (uid, session, revision, source_ms, received_ms, characters)
             VALUES (?1, 'builtin-capture', ?2, ?3, ?4, ?5)
             ON CONFLICT(uid) DO UPDATE SET session=excluded.session, revision=excluded.revision,
             source_ms=excluded.source_ms, received_ms=excluded.received_ms, characters=excluded.characters
             WHERE (session=excluded.session AND revision<excluded.revision AND source_ms<=excluded.source_ms)
                OR (session<>excluded.session AND source_ms<excluded.source_ms)",
            params![uid, received_ms, source_ms, received_ms, json],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        tx.ensure_active_uid(uid)?;
        tx.snapshot().map(Some)
    })
}

pub(super) struct Roster {
    pub source: i64,
    pub received: i64,
    pub characters: Vec<Character>,
}

pub(super) fn roster(db: &LocalDb, uid: &str) -> Result<Option<Roster>, String> {
    let row = db.read(|tx| {
        tx.query_optional(
            "SELECT source_ms, received_ms, characters FROM owned_characters WHERE uid=?1",
            [uid],
            |row| Ok((row.get(0)?, row.get(1)?, row.get::<_, String>(2)?)),
        )
    })?;
    row.map(|(source, received, json)| {
        let characters = serde_json::from_str(&json).map_err(|_| "本机角色记录无效".to_owned())?;
        Ok(Roster {
            source,
            received,
            characters,
        })
    })
    .transpose()
}
