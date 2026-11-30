use super::protocol::{Character, Snapshot};
use crate::{local_db::LocalDb, profile::Profile};
use rusqlite::params;
use std::path::PathBuf;

/// Which launch-time sync route the player selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourceRoute {
    BuiltInCapture,
    ExternalScanner,
}

impl SourceRoute {
    const fn metadata(self) -> (&'static str, &'static str) {
        match self {
            Self::BuiltInCapture => ("builtin-capture", "内置抓包"),
            Self::ExternalScanner => ("external-scanner", "GGScanner 启动同步"),
        }
    }

    pub(crate) const fn key(self) -> &'static str {
        self.metadata().0
    }

    pub(crate) const fn label(self) -> &'static str {
        self.metadata().1
    }

    fn from_key(value: &str) -> Option<Self> {
        [Self::BuiltInCapture, Self::ExternalScanner]
            .into_iter()
            .find(|route| route.key() == value)
    }

    pub(crate) fn load(db: &LocalDb) -> Result<Self, String> {
        let source = db.read(|tx| {
            tx.query_optional(
                "SELECT source FROM sync_source WHERE singleton=1",
                [],
                |row| row.get::<_, String>(0),
            )
        })?;
        // A fresh or unreadable selection keeps the built-in default.
        Ok(source
            .as_deref()
            .and_then(Self::from_key)
            .unwrap_or(Self::BuiltInCapture))
    }

    pub(crate) fn save(self, db: &LocalDb) -> Result<(), String> {
        db.write(|tx| self.store(tx))
    }
}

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

    /// Saves the external program settings without changing the selected route.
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

    /// Clears the external settings and returns the route to the built-in default.
    pub(super) fn disable(db: &LocalDb) -> Result<(), String> {
        db.write(|tx| {
            tx.execute("DELETE FROM scanner_settings WHERE singleton=1", [])?;
            SourceRoute::BuiltInCapture.store(tx)?;
            Ok(())
        })
    }
}

impl SourceRoute {
    fn store(self, tx: &crate::local_db::WriteTx<'_>) -> Result<(), crate::local_db::DbError> {
        tx.execute(
            "INSERT INTO sync_source (singleton, source) VALUES (1, ?1)
             ON CONFLICT(singleton) DO UPDATE SET source=excluded.source",
            params![self.key()],
        )?;
        Ok(())
    }
}

pub(super) fn save_roster(
    db: &LocalDb,
    snapshot: &Snapshot,
    characters: &[Character],
    received: i64,
) -> Result<Option<Profile>, String> {
    save_roster_row(
        db,
        &RosterWrite {
            uid: snapshot.uid(),
            session: &snapshot.session_id,
            revision: snapshot.revision,
            source_ms: snapshot.updated_at,
            received_ms: received,
            characters,
            route: SourceRoute::ExternalScanner,
        },
    )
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
    save_roster_row(
        db,
        &RosterWrite {
            uid,
            session: "builtin-capture",
            revision: received_ms,
            source_ms,
            received_ms,
            characters,
            route: SourceRoute::BuiltInCapture,
        },
    )
}

#[derive(Clone, Copy)]
struct RosterWrite<'a> {
    uid: &'a str,
    session: &'a str,
    revision: i64,
    source_ms: i64,
    received_ms: i64,
    characters: &'a [Character],
    route: SourceRoute,
}

fn save_roster_row(db: &LocalDb, write: &RosterWrite<'_>) -> Result<Option<Profile>, String> {
    let RosterWrite {
        uid,
        session,
        revision,
        source_ms,
        received_ms,
        characters,
        route,
    } = *write;
    let json = serde_json::to_string(characters).map_err(|e| e.to_string())?;
    let source = route.key();
    db.write(|tx| {
        tx.ensure_uid_space(uid)?;
        let changed = tx.execute(
            "INSERT INTO owned_characters (uid, session, revision, source_ms, received_ms, characters, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(uid) DO UPDATE SET session=excluded.session, revision=excluded.revision,
             source_ms=excluded.source_ms, received_ms=excluded.received_ms, characters=excluded.characters,
             source=excluded.source
             WHERE (session=excluded.session AND revision<excluded.revision AND source_ms<=excluded.source_ms)
                OR (session<>excluded.session AND source_ms<excluded.source_ms)",
            params![
                uid,
                session,
                revision,
                source_ms,
                received_ms,
                json,
                source
            ],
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
    pub route: SourceRoute,
    pub characters: Vec<Character>,
}

pub(super) fn roster(db: &LocalDb, uid: &str) -> Result<Option<Roster>, String> {
    let row = db.read(|tx| {
        tx.query_optional(
            "SELECT source_ms, received_ms, characters, source FROM owned_characters WHERE uid=?1",
            [uid],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
    })?;
    row.map(|(source, received, json, route)| {
        let characters = serde_json::from_str(&json).map_err(|_| "本机角色记录无效".to_owned())?;
        Ok(Roster {
            source,
            received,
            route: SourceRoute::from_key(&route).unwrap_or(SourceRoute::BuiltInCapture),
            characters,
        })
    })
    .transpose()
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    use crate::local_db::TempDb;
    use serde_json::json;

    const UID: &str = "123450073";

    fn external_snapshot(session: &str, updated_at: i64) -> Snapshot {
        let Ok(snapshot) = serde_json::from_value(json!({
            "sessionId": session,
            "revision": 1,
            "updatedAt": updated_at,
            "data": {
                "format": "GOOD",
                "version": 3,
                "source": "GGScanner",
                "metadata": { "uid": UID },
                "characters": []
            }
        })) else {
            panic!("fixture snapshot must stay valid");
        };
        snapshot
    }

    #[test]
    fn source_route_defaults_to_builtin_capture_and_persists_selection()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::open("genshin-go-sync-source")?;
        assert_eq!(SourceRoute::load(&db)?, SourceRoute::BuiltInCapture);

        SourceRoute::ExternalScanner.save(&db)?;
        assert_eq!(SourceRoute::load(&db)?, SourceRoute::ExternalScanner);

        SourceRoute::BuiltInCapture.save(&db)?;
        assert_eq!(SourceRoute::load(&db)?, SourceRoute::BuiltInCapture);
        Ok(())
    }

    #[test]
    fn roster_records_keep_the_route_that_wrote_them() -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::open("genshin-go-sync-source-marker")?;
        save_captured_roster(&db, UID, &[], 100, 200)?;
        assert_eq!(
            roster(&db, UID)?.ok_or("missing built-in roster")?.route,
            SourceRoute::BuiltInCapture
        );

        let snapshot = external_snapshot("scanner-session", 300);
        save_roster(&db, &snapshot, &[], 400)?;
        assert_eq!(
            roster(&db, UID)?.ok_or("missing external roster")?.route,
            SourceRoute::ExternalScanner
        );
        Ok(())
    }
}
