//! Machine-wide playtime session persistence over the generic LocalDb.

use crate::local_db::{LocalDb, PlaytimeSessionRecord};

#[cfg(target_os = "windows")]
impl LocalDb {
    pub fn playtime_sessions(&self) -> Result<Vec<PlaytimeSessionRecord>, String> {
        self.read(|tx| {
            tx.query_vec(
                "SELECT id, started_at, ended_at, active_seconds, last_heartbeat_at
                 FROM playtime_sessions
                 WHERE closed = 1
                 ORDER BY started_at DESC, id DESC",
                [],
                playtime_session_row,
            )
        })
    }

    /// Loads sessions left open by a previous launcher process.
    pub fn playtime_open_sessions(&self) -> Result<Vec<PlaytimeSessionRecord>, String> {
        self.read(|tx| {
            tx.query_vec(
                "SELECT id, started_at, ended_at, active_seconds, last_heartbeat_at
                 FROM playtime_sessions
                 WHERE closed = 0
                 ORDER BY started_at, id",
                [],
                playtime_session_row,
            )
        })
    }

    /// Inserts one open session and returns its row identifier.
    pub fn playtime_begin(&self, started_at: u64, last_heartbeat_at: u64) -> Result<i64, String> {
        let started_at = playtime_value(started_at)?;
        let last_heartbeat_at = playtime_value(last_heartbeat_at)?;
        self.write(|tx| {
            tx.execute(
                "INSERT INTO playtime_sessions (started_at, last_heartbeat_at)
                 VALUES (?1, ?2)",
                rusqlite::params![started_at, last_heartbeat_at],
            )?;
            Ok(tx.last_insert_rowid())
        })
    }

    /// Persists the effective seconds of an open session.
    pub fn playtime_update(
        &self,
        id: i64,
        active_seconds: u64,
        last_heartbeat_at: u64,
    ) -> Result<(), String> {
        let active_seconds = playtime_value(active_seconds)?;
        let last_heartbeat_at = playtime_value(last_heartbeat_at)?;
        self.write(|tx| {
            tx.execute(
                "UPDATE playtime_sessions
                 SET active_seconds = ?2, last_heartbeat_at = ?3
                 WHERE id = ?1 AND closed = 0",
                rusqlite::params![id, active_seconds, last_heartbeat_at],
            )?;
            Ok(())
        })
    }

    /// Marks a session closed with its final effective seconds.
    pub fn playtime_finish(
        &self,
        id: i64,
        ended_at: u64,
        active_seconds: u64,
        last_heartbeat_at: u64,
    ) -> Result<(), String> {
        let ended_at = playtime_value(ended_at)?;
        let active_seconds = playtime_value(active_seconds)?;
        let last_heartbeat_at = playtime_value(last_heartbeat_at)?;
        self.write(|tx| {
            tx.execute(
                "UPDATE playtime_sessions
                 SET ended_at = ?2, active_seconds = ?3, last_heartbeat_at = ?4, closed = 1
                 WHERE id = ?1",
                rusqlite::params![id, ended_at, active_seconds, last_heartbeat_at],
            )?;
            Ok(())
        })
    }

    /// Deletes one too-short or discarded session.
    pub fn playtime_delete(&self, id: i64) -> Result<(), String> {
        self.write(|tx| {
            tx.execute("DELETE FROM playtime_sessions WHERE id = ?1", [id])?;
            Ok(())
        })
    }

    /// Deletes every machine-wide playtime session.
    pub fn playtime_clear(&self) -> Result<(), String> {
        self.write(|tx| {
            tx.execute("DELETE FROM playtime_sessions", [])?;
            Ok(())
        })
    }
}

#[cfg(target_os = "windows")]
fn playtime_value(value: u64) -> Result<i64, String> {
    i64::try_from(value).map_err(|_| "游玩时间超出可存储范围".to_owned())
}

#[cfg(target_os = "windows")]
fn playtime_session_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PlaytimeSessionRecord> {
    let started_at: i64 = row.get(1)?;
    let ended_at: Option<i64> = row.get(2)?;
    let active_seconds: i64 = row.get(3)?;
    let last_heartbeat_at: i64 = row.get(4)?;
    let ended_at = ended_at.unwrap_or(last_heartbeat_at);
    Ok(PlaytimeSessionRecord {
        id: row.get(0)?,
        started_at: u64::try_from(started_at).unwrap_or(0),
        ended_at: u64::try_from(ended_at).unwrap_or(0),
        active_seconds: u64::try_from(active_seconds).unwrap_or(0),
        last_heartbeat_at: u64::try_from(last_heartbeat_at).unwrap_or(0),
    })
}
