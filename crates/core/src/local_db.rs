#[cfg(target_os = "windows")]
#[doc(hidden)]
pub mod cipher;
#[doc(hidden)]
pub mod files;
#[cfg(target_os = "windows")]
#[doc(hidden)]
pub mod migrations;
#[cfg(all(test, target_os = "windows"))]
mod tests;
#[cfg(target_os = "windows")]
#[doc(hidden)]
pub mod tx;

#[cfg(all(any(test, feature = "test-support"), target_os = "windows"))]
pub use cipher::ToggleFailingCipher;
pub use files::AppDataDir;
#[cfg(all(any(test, feature = "test-support"), target_os = "windows"))]
pub use files::random_uuid;
pub use files::{ArchiveBucket, atomic_write, data_dir_is_isolated, write_unique_in};
#[doc(hidden)]
pub use migrations::SCHEMA_VERSION;
#[cfg(target_os = "windows")]
pub use tx::{DbError, ReadTx, WriteTx};

use crate::model::{Authorization, VerifiedAccount};
use std::fmt;
use std::sync::Arc;
#[cfg(target_os = "windows")]
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

/// One machine-wide playtime session loaded from [`LocalDb`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaytimeSessionRecord {
    pub id: i64,
    pub started_at: u64,
    pub ended_at: u64,
    pub active_seconds: u64,
    pub last_heartbeat_at: u64,
}

/// Lightweight UID space header for the account management list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UidSpaceSummary {
    /// Game UID owning the space.
    pub uid: String,
    /// Cached nickname, when available.
    pub nickname: Option<String>,
    /// Cached server region, when available.
    pub region_name: Option<String>,
    /// Number of saved inventory snapshots for this UID.
    pub snapshot_count: usize,
}

#[cfg(any(test, feature = "test-support"))]
pub(crate) mod read_counters {
    use std::cell::Cell;

    thread_local! {
        static OVERVIEW_METRICS_READS: Cell<usize> = const { Cell::new(0) };
        static SPACE_SUMMARY_READS: Cell<usize> = const { Cell::new(0) };
    }

    pub fn overview_metrics_read_count() -> usize {
        OVERVIEW_METRICS_READS.with(Cell::get)
    }

    pub fn reset_overview_metrics_read_count() {
        OVERVIEW_METRICS_READS.with(|counter| counter.set(0));
    }

    pub fn space_summary_read_count() -> usize {
        SPACE_SUMMARY_READS.with(Cell::get)
    }

    pub fn reset_space_summary_read_count() {
        SPACE_SUMMARY_READS.with(|counter| counter.set(0));
    }

    pub(crate) fn record_overview_metrics_read() {
        OVERVIEW_METRICS_READS.with(|counter| counter.set(counter.get() + 1));
    }

    pub(crate) fn record_space_summary_read() {
        SPACE_SUMMARY_READS.with(|counter| counter.set(counter.get() + 1));
    }
}

#[cfg(any(test, feature = "test-support"))]
pub use read_counters::{
    overview_metrics_read_count, reset_overview_metrics_read_count, reset_space_summary_read_count,
    space_summary_read_count,
};

/// Decrypted credentials and device identifier loaded from [`LocalDb`] for remote `MiYouShe` calls.
#[derive(Clone)]
pub struct CommunityGrant {
    /// Web Cookie header (`account_id`, `cookie_token`, `ltuid`, `ltoken`).
    pub web_cookie: String,
    /// Optional community Cookie (`stuid`, `stoken`, `mid`) used when submitting sign-in.
    pub community_cookie: Option<String>,
    /// Stable local device identifier paired with the authorization.
    pub device_id: String,
}

impl fmt::Debug for CommunityGrant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommunityGrant")
            .field("web_cookie", &"[REDACTED]")
            .field(
                "community_cookie",
                &self.community_cookie.as_ref().map(|_| "[REDACTED]"),
            )
            .field("device_id", &self.device_id)
            .finish()
    }
}

/// Specifies the minimal credential scope needed from [`LocalDb`].
#[derive(Clone, Copy)]
pub enum GrantScope<'a> {
    DeviceOnly,
    WebAccountById(&'a str),
    VerifiedWeb(&'a VerifiedAccount),
    VerifiedCommunity(&'a VerifiedAccount),
}

/// Local `device_id` together with the requested credentials, if present.
pub struct DeviceGrant {
    pub device_id: String,
    pub authorization: Option<Authorization>,
}

impl fmt::Debug for DeviceGrant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceGrant")
            .field("device_id", &self.device_id)
            .field("authorization", &self.authorization)
            .finish()
    }
}

#[cfg(target_os = "windows")]
struct LocalDbInner {
    app_data: AppDataDir,
    cipher: Arc<dyn cipher::CredentialCipher>,
    ready: AtomicBool,
    init_lock: Mutex<()>,
}

#[cfg(not(target_os = "windows"))]
struct LocalDbInner {
    app_data: AppDataDir,
}

/// Thread-safe, cheaply cloneable handle to the local `SQLite` store.
///
/// Constructing via [`LocalDb::open`] guarantees that the data directory, legacy `.dpapi` cleanup,
/// and versioned `SQLite` migrations up to [`SCHEMA_VERSION`] have completed before any operation runs.
#[derive(Clone)]
pub struct LocalDb {
    inner: Arc<LocalDbInner>,
}

impl LocalDb {
    /// Opens `app_data` and immediately runs directory creation, legacy `.dpapi` cleanup, and
    /// `SQLite` migrations up to [`SCHEMA_VERSION`].
    pub fn open(app_data: AppDataDir) -> Result<Self, String> {
        #[cfg(target_os = "windows")]
        {
            let db = Self::open_deferred(app_data);
            db.ensure_ready()?;
            Ok(db)
        }
        #[cfg(not(target_os = "windows"))]
        {
            Ok(Self {
                inner: Arc::new(LocalDbInner { app_data }),
            })
        }
    }

    #[cfg(target_os = "windows")]
    pub fn open_deferred(app_data: AppDataDir) -> Self {
        Self::with_cipher(app_data, Arc::new(cipher::DpapiCipher), false)
    }

    #[cfg(not(target_os = "windows"))]
    pub fn open_deferred(app_data: AppDataDir) -> Self {
        Self {
            inner: Arc::new(LocalDbInner { app_data }),
        }
    }

    #[cfg(target_os = "windows")]
    fn with_cipher(
        app_data: AppDataDir,
        cipher: Arc<dyn cipher::CredentialCipher>,
        ready_now: bool,
    ) -> Self {
        Self {
            inner: Arc::new(LocalDbInner {
                app_data,
                cipher,
                ready: AtomicBool::new(ready_now),
                init_lock: Mutex::new(()),
            }),
        }
    }

    #[cfg(all(any(test, feature = "test-support"), target_os = "windows"))]
    pub fn open_with_cipher(
        app_data: AppDataDir,
        cipher: Arc<dyn cipher::CredentialCipher>,
    ) -> Result<Self, String> {
        let db = Self::with_cipher(app_data, cipher, false);
        db.ensure_ready()?;
        Ok(db)
    }

    /// Returns the owning [`AppDataDir`].
    #[must_use]
    pub fn app_data(&self) -> &AppDataDir {
        &self.inner.app_data
    }
}

#[cfg(target_os = "windows")]
impl LocalDb {
    fn ensure_ready(&self) -> Result<(), String> {
        if self.inner.ready.load(Ordering::Acquire) {
            return Ok(());
        }
        let _guard = self
            .inner
            .init_lock
            .lock()
            .map_err(|_| "本机数据库初始化锁异常".to_owned())?;
        if self.inner.ready.load(Ordering::Relaxed) {
            return Ok(());
        }
        migrations::ensure_initialized(&self.inner.app_data)?;
        self.inner.ready.store(true, Ordering::Release);
        Ok(())
    }

    fn open_connection(&self, read_only: bool) -> Result<rusqlite::Connection, String> {
        use rusqlite::{Connection, OpenFlags};

        self.ensure_ready()?;
        let path = self.inner.app_data.database_path();
        let conn = if read_only {
            Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY
                    | OpenFlags::SQLITE_OPEN_URI
                    | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )
        } else {
            Connection::open(path)
        }
        .map_err(|error| migrations::database_error(&error))?;
        migrations::configure_connection(&conn, read_only)?;
        crate::test_metrics::record_connection();
        Ok(conn)
    }

    pub fn read<T>(&self, f: impl FnOnce(&ReadTx<'_>) -> Result<T, DbError>) -> Result<T, String> {
        let mut conn = self.open_connection(true)?;
        crate::test_metrics::record_read_transaction();
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Deferred)
            .map_err(|error| migrations::database_error(&error))?;
        let read_tx = ReadTx::new(&tx, &self.inner.app_data);
        f(&read_tx).map_err(DbError::into_message)
    }

    pub fn write<T>(
        &self,
        f: impl FnOnce(&mut WriteTx<'_>) -> Result<T, DbError>,
    ) -> Result<T, String> {
        let mut conn = self.open_connection(false)?;
        crate::test_metrics::record_write_transaction();
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|error| migrations::database_error(&error))?;
        let result = {
            let mut write_tx = WriteTx::new(&tx, &self.inner.app_data);
            f(&mut write_tx)
        };
        match result {
            Ok(value) => {
                tx.commit()
                    .map_err(|error| migrations::database_error(&error))?;
                Ok(value)
            }
            Err(error) => Err(error.into_message()),
        }
    }
}

#[cfg(target_os = "windows")]
impl LocalDb {
    pub(crate) fn encrypt_cookie(&self, cookie: String) -> Result<Vec<u8>, String> {
        cipher::encrypt_cookie(self.inner.cipher.as_ref(), cookie)
    }

    pub(crate) fn decrypt_cookie(&self, encrypted: Vec<u8>) -> Result<String, String> {
        cipher::decrypt_cookie(self.inner.cipher.as_ref(), encrypted)
    }
}

/// Isolated temporary [`LocalDb`] handle for unit and layout tests.
#[cfg(all(any(test, feature = "test-support"), target_os = "windows"))]
pub struct TempDb {
    root: std::path::PathBuf,
    db: LocalDb,
}

#[cfg(all(any(test, feature = "test-support"), target_os = "windows"))]
impl TempDb {
    pub fn open(prefix: &str) -> Result<Self, String> {
        let root = std::env::temp_dir().join(format!("{prefix}-{}", random_uuid()));
        let app_data = AppDataDir::new(&root)?;
        let db = LocalDb::open(app_data)?;
        Ok(Self { root, db })
    }

    pub fn with_uids(prefix: &str, uids: &[&str]) -> Result<Self, String> {
        let temp = Self::open(prefix)?;
        for uid in uids {
            temp.db.select_uid(uid, true)?;
        }
        Ok(temp)
    }
}

#[cfg(all(any(test, feature = "test-support"), target_os = "windows"))]
impl std::ops::Deref for TempDb {
    type Target = LocalDb;

    fn deref(&self) -> &Self::Target {
        &self.db
    }
}

#[cfg(all(any(test, feature = "test-support"), target_os = "windows"))]
impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
