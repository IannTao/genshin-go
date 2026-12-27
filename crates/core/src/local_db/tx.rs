use super::files::{AppDataDir, ArchiveBucket};
use super::migrations::database_error;
use crate::model::{Profile, VerifiedAccount};
use rusqlite::{Connection, OptionalExtension, Params, Row, Statement};
use std::{ops::Deref, path::PathBuf};

/// Unified error type inside `LocalDb::read` and `LocalDb::write` closures.
pub enum DbError {
    Sqlite(rusqlite::Error),
    Message(String),
}

impl DbError {
    pub fn into_message(self) -> String {
        match self {
            Self::Sqlite(error) => database_error(&error),
            Self::Message(message) => message,
        }
    }
}

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(error) => f.write_str(&database_error(error)),
            Self::Message(message) => f.write_str(message),
        }
    }
}

impl From<rusqlite::Error> for DbError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl From<String> for DbError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<&str> for DbError {
    fn from(message: &str) -> Self {
        Self::Message(message.to_owned())
    }
}

/// Read-only SQLite transaction handle. Does not expose write operations.
pub struct ReadTx<'a> {
    conn: &'a Connection,
    app_data: &'a AppDataDir,
}

impl<'a> ReadTx<'a> {
    pub const fn new(conn: &'a Connection, app_data: &'a AppDataDir) -> Self {
        Self { conn, app_data }
    }

    pub fn uid_exists(&self, uid: &str) -> Result<bool, DbError> {
        self.conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM uid_history WHERE uid = ?1)",
                [uid],
                |row| row.get(0),
            )
            .map_err(DbError::from)
    }

    pub fn list_uids(&self) -> Result<Vec<String>, DbError> {
        let mut query = self
            .conn
            .prepare("SELECT uid FROM uid_spaces ORDER BY uid")?;
        let uids = query
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(uids)
    }

    pub fn is_current_authorization(&self, account: &VerifiedAccount) -> Result<bool, DbError> {
        Ok(current_account(self.conn)?.as_ref() == Some(account))
    }

    pub fn snapshot(&self) -> Result<Profile, DbError> {
        let uids = self.list_uids()?;
        let active_uid = self
            .conn
            .query_row(
                "SELECT uid FROM active_uid WHERE singleton = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(Profile {
            uids,
            active_uid,
            account: current_account(self.conn)?,
        })
    }

    pub fn query_row<T, P: Params>(
        &self,
        sql: &str,
        params: P,
        map: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<T, DbError> {
        let row = self
            .conn
            .query_row(sql, params, map)
            .map_err(DbError::from)?;
        crate::test_metrics::record_query(1);
        Ok(row)
    }

    pub fn query_optional<T, P: Params>(
        &self,
        sql: &str,
        params: P,
        map: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Option<T>, DbError> {
        let row = self
            .conn
            .query_row(sql, params, map)
            .optional()
            .map_err(DbError::from)?;
        crate::test_metrics::record_query(usize::from(row.is_some()));
        Ok(row)
    }

    pub fn query_vec<T, P: Params>(
        &self,
        sql: &str,
        params: P,
        mut map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>, DbError> {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params, |row| map(row))?;
        let rows = rows.collect::<Result<Vec<_>, _>>().map_err(DbError::from)?;
        crate::test_metrics::record_query(rows.len());
        Ok(rows)
    }

    pub fn query_collect<C, T, P>(
        &self,
        sql: &str,
        params: P,
        mut map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<C, DbError>
    where
        C: FromIterator<T>,
        P: Params,
    {
        let mut stmt = self.conn.prepare(sql)?;
        let mut count = 0_usize;
        let rows = stmt.query_map(params, |row| {
            let value = map(row)?;
            count += 1;
            Ok(value)
        })?;
        let rows = rows.collect::<Result<C, _>>().map_err(DbError::from)?;
        crate::test_metrics::record_query(count);
        Ok(rows)
    }

    pub fn query_try_collect<C, T, P, R>(
        &self,
        sql: &str,
        params: P,
        mut extract: impl FnMut(&Row<'_>) -> rusqlite::Result<R>,
        mut decode: impl FnMut(R) -> Result<T, DbError>,
    ) -> Result<C, DbError>
    where
        C: FromIterator<T>,
        P: Params,
    {
        let mut stmt = self.conn.prepare(sql)?;
        let mut count = 0_usize;
        let rows = stmt.query_map(params, |row| {
            let value = extract(row)?;
            count += 1;
            Ok(value)
        })?;
        let collected = rows.map(|row| decode(row?)).collect();
        crate::test_metrics::record_query(count);
        collected
    }
}

pub fn current_account(db: &Connection) -> rusqlite::Result<Option<VerifiedAccount>> {
    db.query_row(
        "SELECT account_id, uid, revision FROM account_authorization WHERE singleton = 1",
        [],
        |row| {
            Ok(VerifiedAccount {
                account_id: row.get(0)?,
                uid: row.get(1)?,
                revision: row.get(2)?,
            })
        },
    )
    .optional()
}

/// Exclusive `IMMEDIATE` SQLite write transaction handle.
pub struct WriteTx<'a> {
    read: ReadTx<'a>,
}

impl<'a> WriteTx<'a> {
    pub const fn new(conn: &'a Connection, app_data: &'a AppDataDir) -> Self {
        Self {
            read: ReadTx::new(conn, app_data),
        }
    }

    pub fn ensure_uid_space(&self, uid: &str) -> Result<(), DbError> {
        self.read.conn.execute(
            "INSERT INTO uid_spaces (uid) VALUES (?1) ON CONFLICT(uid) DO NOTHING",
            [uid],
        )?;
        Ok(())
    }

    pub fn ensure_active_uid(&self, uid: &str) -> Result<(), DbError> {
        self.read.conn.execute(
            "INSERT INTO active_uid (singleton, uid) VALUES (1, ?1) ON CONFLICT(singleton) DO NOTHING",
            [uid],
        )?;
        Ok(())
    }

    pub fn execute<P: Params>(&self, sql: &str, params: P) -> Result<usize, DbError> {
        self.read.conn.execute(sql, params).map_err(DbError::from)
    }

    pub fn prepare(&self, sql: &str) -> Result<PreparedWrite<'_>, DbError> {
        Ok(PreparedWrite(self.read.conn.prepare(sql)?))
    }

    pub fn last_insert_rowid(&self) -> i64 {
        self.read.conn.last_insert_rowid()
    }

    pub fn write_backup(
        &self,
        bucket: ArchiveBucket,
        prefix: &str,
        extension: &str,
        bytes: &[u8],
    ) -> Result<PathBuf, DbError> {
        self.read
            .app_data
            .write_bucket_archive(bucket, prefix, extension, bytes)
            .map_err(DbError::from)
    }

    pub fn write_backup_series(
        &self,
        bucket: ArchiveBucket,
        prefix: &str,
        extension: &str,
        payloads: &[Vec<u8>],
    ) -> Result<Vec<PathBuf>, DbError> {
        self.read
            .app_data
            .write_bucket_series(bucket, prefix, extension, payloads)
            .map_err(DbError::from)
    }
}

impl<'a> Deref for WriteTx<'a> {
    type Target = ReadTx<'a>;

    fn deref(&self) -> &Self::Target {
        &self.read
    }
}

/// Prepared SQL write statement with automatic [`DbError`] conversion.
pub struct PreparedWrite<'a>(Statement<'a>);

impl PreparedWrite<'_> {
    pub fn execute<P: Params>(&mut self, params: P) -> Result<usize, DbError> {
        self.0.execute(params).map_err(DbError::from)
    }
}
