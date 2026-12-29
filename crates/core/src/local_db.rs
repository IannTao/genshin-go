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

use crate::model::{
    AccountProfileCache, Authorization, DailyNoteSnapshot, GameSignInRecord, GameSignInStatus,
    Profile, UidOverviewMetrics, VerifiedAccount,
};
use std::fmt;
use std::sync::Arc;
#[cfg(target_os = "windows")]
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

#[cfg(target_os = "windows")]
struct GameSignInRow {
    day: i64,
    status: String,
    reward_name: Option<String>,
    reward_count: Option<i64>,
    month_signed_days: Option<i64>,
    updated_at: i64,
}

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
mod read_counters {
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

    pub(super) fn record_overview_metrics_read() {
        OVERVIEW_METRICS_READS.with(|counter| counter.set(counter.get() + 1));
    }

    pub(super) fn record_space_summary_read() {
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

    /// Loads all locally managed game UID spaces, active UID, and saved `MiHoYo` account.
    pub fn load_profile(&self) -> Result<Profile, String> {
        #[cfg(target_os = "windows")]
        {
            // Clippy's suggested method reference trips higher-ranked lifetime inference here.
            #[expect(
                clippy::redundant_closure_for_method_calls,
                reason = "method reference fails higher-ranked lifetime inference"
            )]
            let profile = self.read(|tx| tx.snapshot());
            profile
        }
        #[cfg(not(target_os = "windows"))]
        {
            Ok(Profile::default())
        }
    }

    /// Selects an existing game UID space or creates it first when `create` is `true`.
    pub fn select_uid(&self, uid: &str, create: bool) -> Result<Profile, String> {
        #[cfg(target_os = "windows")]
        {
            crate::model::validate_uid(uid)?;
            self.write(|tx| {
                if create {
                    tx.ensure_uid_space(uid)?;
                }
                let selected = tx.execute(
                    "
                    INSERT INTO active_uid (singleton, uid) SELECT 1, uid FROM uid_spaces WHERE uid = ?1
                    ON CONFLICT(singleton) DO UPDATE SET uid = excluded.uid
                    ",
                    [uid],
                )?;
                if selected == 0 {
                    return Err("该 UID 数据空间不存在".into());
                }
                tx.snapshot()
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (uid, create);
            Err("本期仅支持在 Windows 保存 UID 数据空间".into())
        }
    }

    /// Deletes all persisted business history for `uid` while preserving its UID space and saved authorization.
    pub fn delete_uid_history(&self, uid: &str) -> Result<Profile, String> {
        #[cfg(target_os = "windows")]
        {
            crate::model::validate_uid(uid)?;
            self.write(|tx| {
                let deleted = tx.execute("DELETE FROM uid_history WHERE uid = ?1", [uid])?;
                if deleted == 0 {
                    return Err("该 UID 数据空间不存在".into());
                }
                tx.execute("INSERT INTO uid_history (uid) VALUES (?1)", [uid])?;
                tx.snapshot()
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = uid;
            Err("本期仅支持在 Windows 删除 UID 历史记录".into())
        }
    }

    /// Atomically deletes one UID data space and every UID-scoped record while preserving
    /// other UID spaces, the saved `MiHoYo` authorization, and machine-wide data.
    ///
    /// When `uid` is the active space, the active pointer switches to the lowest remaining
    /// UID or clears to the empty state. All statements run in one immediate transaction.
    pub fn delete_uid_space(&self, uid: &str) -> Result<Profile, String> {
        #[cfg(target_os = "windows")]
        {
            crate::model::validate_uid(uid)?;
            self.write(|tx| {
                let exists: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM uid_spaces WHERE uid = ?1)",
                    [uid],
                    |row| row.get(0),
                )?;
                if !exists {
                    return Err("该 UID 数据空间不存在".into());
                }
                // Deleting the UID history entry cascades to wishes, achievements, roster,
                // inventory snapshots/materials, growth plans, artifact presets and auto-wear.
                tx.execute("DELETE FROM uid_history WHERE uid = ?1", [uid])?;
                tx.execute("DELETE FROM game_sign_in_records WHERE uid = ?1", [uid])?;
                let active: Option<String> = tx.query_optional(
                    "SELECT uid FROM active_uid WHERE singleton = 1",
                    [],
                    |row| row.get(0),
                )?;
                if active.as_deref() == Some(uid) {
                    let next: Option<String> = tx.query_optional(
                        "SELECT uid FROM uid_spaces WHERE uid <> ?1 ORDER BY uid LIMIT 1",
                        [uid],
                        |row| row.get(0),
                    )?;
                    match next {
                        Some(next) => {
                            tx.execute(
                                "UPDATE active_uid SET uid = ?1 WHERE singleton = 1",
                                [next],
                            )?;
                        }
                        None => {
                            tx.execute("DELETE FROM active_uid WHERE singleton = 1", [])?;
                        }
                    }
                }
                // account_profile_cache references uid_spaces with ON DELETE CASCADE.
                let deleted = tx.execute("DELETE FROM uid_spaces WHERE uid = ?1", [uid])?;
                if deleted == 0 {
                    return Err("该 UID 数据空间不存在".into());
                }
                tx.snapshot()
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = uid;
            Err("本期仅支持在 Windows 移除 UID 数据空间".into())
        }
    }

    /// Saves or renews the sole `MiHoYo` authorization using optimistic concurrency check `expected`.
    pub fn save_authorization(
        &self,
        authorization: Authorization,
        uid: &str,
        expected: Option<&VerifiedAccount>,
    ) -> Result<Profile, String> {
        #[cfg(target_os = "windows")]
        {
            authorization.validate()?;
            crate::model::validate_uid(uid)?;
            if expected.is_some_and(|account| {
                account.account_id != authorization.account_id || account.uid != uid
            }) {
                return Err("新授权与原账号或游戏 UID 不一致，已保留原授权".into());
            }
            let encrypted =
                cipher::encrypt_cookie(self.inner.cipher.as_ref(), authorization.cookie_header)?;
            let community = authorization
                .community_cookie
                .map(|cookie| cipher::encrypt_cookie(self.inner.cipher.as_ref(), cookie))
                .transpose()?;
            let account_id = authorization.account_id;
            self.write(|tx| {
                let current = tx.snapshot()?.account;
                if current.as_ref() != expected {
                    return Err("本机授权已在另一启动器中更改".into());
                }
                tx.ensure_uid_space(uid)?;
                tx.ensure_active_uid(uid)?;
                tx.execute(
                    "
                    INSERT INTO account_authorization
                        (singleton, account_id, uid, protected_cookie, protected_community_cookie, revision)
                    VALUES (1, ?1, ?2, ?3, ?4, lower(hex(randomblob(16))))
                    ON CONFLICT(singleton) DO UPDATE SET
                        protected_cookie = excluded.protected_cookie,
                        protected_community_cookie = excluded.protected_community_cookie,
                        revision = excluded.revision
                    ",
                    rusqlite::params![account_id, uid, encrypted, community],
                )?;
                tx.snapshot()
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (authorization, uid, expected);
            Err("本期仅支持 Windows 凭据保护".into())
        }
    }

    /// Removes the matching saved authorization while preserving all UID spaces and history records.
    pub fn remove_authorization(&self, account: &VerifiedAccount) -> Result<Profile, String> {
        #[cfg(target_os = "windows")]
        {
            let account_id = account.account_id.clone();
            let uid = account.uid.clone();
            let revision = account.revision.clone();
            self.write(|tx| {
                let deleted = tx.execute(
                    "DELETE FROM account_authorization
                     WHERE singleton = 1 AND account_id = ?1 AND uid = ?2 AND revision = ?3",
                    rusqlite::params![account_id, uid, revision],
                )?;
                if deleted == 0 {
                    return Err("本机授权已更改，请重新打开启动器后重试".into());
                }
                tx.snapshot()
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = account;
            Err("本期仅支持在 Windows 移除米游社授权".into())
        }
    }

    pub fn grant(&self, scope: GrantScope<'_>) -> Result<DeviceGrant, String> {
        #[cfg(target_os = "windows")]
        {
            self.grant_windows(&scope)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = scope;
            Err("本期仅支持 Windows 读取本机凭据".into())
        }
    }

    pub fn is_current_authorization(&self, account: &VerifiedAccount) -> Result<bool, String> {
        #[cfg(target_os = "windows")]
        {
            self.read(|tx| tx.is_current_authorization(account))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = account;
            Ok(false)
        }
    }

    /// Reports whether automatic game sign-in is enabled, defaulting to on for a new database.
    pub fn game_sign_in_enabled(&self) -> Result<bool, String> {
        #[cfg(target_os = "windows")]
        {
            self.read(|tx| {
                tx.query_row(
                    "SELECT auto_enabled FROM game_sign_in_settings WHERE singleton = 1",
                    [],
                    |row| row.get(0),
                )
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            Err(crate::model::UNSUPPORTED.into())
        }
    }

    /// Saves whether automatic game sign-in is enabled.
    pub fn set_game_sign_in_enabled(&self, enabled: bool) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            self.write(|tx| {
                tx.execute(
                    "UPDATE game_sign_in_settings SET auto_enabled = ?1 WHERE singleton = 1",
                    [enabled],
                )?;
                Ok(())
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = enabled;
            Err(crate::model::UNSUPPORTED.into())
        }
    }

    /// Reports whether automatic community sign-in is enabled, defaulting to on.
    pub fn community_sign_in_enabled(&self) -> Result<bool, String> {
        #[cfg(target_os = "windows")]
        {
            self.read(|tx| {
                tx.query_row(
                    "SELECT community_sign_in_enabled FROM game_sign_in_settings WHERE singleton = 1",
                    [],
                    |row| row.get(0),
                )
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            Err(crate::model::UNSUPPORTED.into())
        }
    }

    /// Saves whether automatic community sign-in is enabled.
    pub fn set_community_sign_in_enabled(&self, enabled: bool) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            self.write(|tx| {
                tx.execute(
                    "UPDATE game_sign_in_settings SET community_sign_in_enabled = ?1 WHERE singleton = 1",
                    [enabled],
                )?;
                Ok(())
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = enabled;
            Err(crate::model::UNSUPPORTED.into())
        }
    }

    /// Loads game sign-in records for one account and UID within the inclusive Beijing day range.
    pub fn game_sign_in_records(
        &self,
        account: &VerifiedAccount,
        first_day: u64,
        last_day: u64,
    ) -> Result<Vec<GameSignInRecord>, String> {
        #[cfg(target_os = "windows")]
        {
            let first = i64::try_from(first_day).map_err(|_| "游戏签到日期超出范围".to_owned())?;
            let last = i64::try_from(last_day).map_err(|_| "游戏签到日期超出范围".to_owned())?;
            self.read(|tx| {
                let rows: Vec<GameSignInRow> = tx.query_vec(
                    "SELECT beijing_day, status, reward_name, reward_count,
                                month_signed_days, updated_at
                         FROM game_sign_in_records
                         WHERE account_id = ?1 AND uid = ?2 AND beijing_day BETWEEN ?3 AND ?4
                         ORDER BY beijing_day DESC",
                    rusqlite::params![account.account_id, account.uid, first, last],
                    |row| {
                        Ok(GameSignInRow {
                            day: row.get(0)?,
                            status: row.get(1)?,
                            reward_name: row.get(2)?,
                            reward_count: row.get(3)?,
                            month_signed_days: row.get(4)?,
                            updated_at: row.get(5)?,
                        })
                    },
                )?;
                Ok(rows
                    .into_iter()
                    .filter_map(|row| {
                        Some(GameSignInRecord {
                            day: u64::try_from(row.day).ok()?,
                            status: GameSignInStatus::from_db(&row.status)?,
                            reward_name: row.reward_name,
                            reward_count: row
                                .reward_count
                                .and_then(|count| u64::try_from(count).ok()),
                            month_signed_days: row
                                .month_signed_days
                                .and_then(|days| u32::try_from(days).ok()),
                            updated_at: u64::try_from(row.updated_at).ok()?,
                        })
                    })
                    .collect())
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (account, first_day, last_day);
            Err(crate::model::UNSUPPORTED.into())
        }
    }

    /// Inserts or replaces one daily game sign-in record.
    pub fn save_game_sign_in_record(
        &self,
        account: &VerifiedAccount,
        record: &GameSignInRecord,
    ) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            let day = i64::try_from(record.day).map_err(|_| "游戏签到日期超出范围".to_owned())?;
            let reward_count = record
                .reward_count
                .map(i64::try_from)
                .transpose()
                .map_err(|_| "游戏签到奖励数量超出范围".to_owned())?;
            let month = record.month_signed_days.map(i64::from);
            let updated_at = i64::try_from(record.updated_at)
                .map_err(|_| "游戏签到更新时间超出范围".to_owned())?;
            self.write(|tx| {
                tx.execute(
                    "INSERT INTO game_sign_in_records
                        (account_id, uid, beijing_day, status, reward_name, reward_count,
                         month_signed_days, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(account_id, uid, beijing_day) DO UPDATE SET
                        status = excluded.status,
                        reward_name = excluded.reward_name,
                        reward_count = excluded.reward_count,
                        month_signed_days = excluded.month_signed_days,
                        updated_at = excluded.updated_at",
                    rusqlite::params![
                        account.account_id,
                        account.uid,
                        day,
                        record.status.as_db(),
                        record.reward_name,
                        reward_count,
                        month,
                        updated_at
                    ],
                )?;
                Ok(())
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (account, record);
            Err(crate::model::UNSUPPORTED.into())
        }
    }

    /// Loads the cached `MiYouShe` player profile and battle chronicle for `uid`.
    pub fn load_account_profile_cache(
        &self,
        uid: &str,
    ) -> Result<Option<AccountProfileCache>, String> {
        #[cfg(target_os = "windows")]
        {
            crate::model::validate_uid(uid)?;
            self.read(|tx| read_account_profile_cache(tx, uid))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = uid;
            Ok(None)
        }
    }

    /// Saves or merges the cached `MiYouShe` player profile for its UID space.
    pub fn save_account_profile_cache(&self, cache: &AccountProfileCache) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            crate::model::validate_uid(&cache.uid)?;
            let updated_at = i64::try_from(cache.updated_at)
                .map_err(|_| "账号资料缓存更新时间超出范围".to_owned())?;
            self.write(|tx| {
                tx.ensure_uid_space(&cache.uid)?;
                tx.execute(
                    "INSERT INTO account_profile_cache (
                         uid, nickname, region_name, avatar_url, adventure_rank, active_days,
                         achievement_number, avatar_number, full_fetter_avatar_num, spiral_abyss,
                         role_combat_round, updated_at
                     )
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                     ON CONFLICT(uid) DO UPDATE SET
                         nickname = COALESCE(excluded.nickname, account_profile_cache.nickname),
                         region_name = COALESCE(excluded.region_name, account_profile_cache.region_name),
                         avatar_url = COALESCE(excluded.avatar_url, account_profile_cache.avatar_url),
                         adventure_rank = COALESCE(excluded.adventure_rank, account_profile_cache.adventure_rank),
                         active_days = COALESCE(excluded.active_days, account_profile_cache.active_days),
                         achievement_number = COALESCE(excluded.achievement_number, account_profile_cache.achievement_number),
                         avatar_number = COALESCE(excluded.avatar_number, account_profile_cache.avatar_number),
                         full_fetter_avatar_num = COALESCE(excluded.full_fetter_avatar_num, account_profile_cache.full_fetter_avatar_num),
                         spiral_abyss = COALESCE(excluded.spiral_abyss, account_profile_cache.spiral_abyss),
                         role_combat_round = COALESCE(excluded.role_combat_round, account_profile_cache.role_combat_round),
                         updated_at = CASE
                             WHEN excluded.updated_at > 0 THEN excluded.updated_at
                             ELSE account_profile_cache.updated_at
                         END",
                    rusqlite::params![
                        cache.uid,
                        cache.nickname,
                        cache.region_name,
                        cache.avatar_url,
                        cache.adventure_rank.map(i64::from),
                        cache.active_days.map(i64::from),
                        cache.achievement_number.map(i64::from),
                        cache.avatar_number.map(i64::from),
                        cache.full_fetter_avatar_num.map(i64::from),
                        cache.spiral_abyss,
                        cache.role_combat_round.map(i64::from),
                        updated_at,
                    ],
                )?;
                Ok(())
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = cache;
            Err("本期仅支持在 Windows 保存账号资料缓存".into())
        }
    }

    /// Loads the cached `MiYouShe` real-time daily note snapshot for `uid`.
    pub fn load_daily_note_cache(&self, uid: &str) -> Result<Option<DailyNoteSnapshot>, String> {
        #[cfg(target_os = "windows")]
        {
            crate::model::validate_uid(uid)?;
            let row: Option<(String, i64)> = self.read(|tx| {
                tx.query_optional(
                    "SELECT snapshot_json, fetched_at FROM daily_note_cache WHERE uid = ?1",
                    [uid],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
            })?;
            let Some((json, fetched_at)) = row else {
                return Ok(None);
            };
            let mut snapshot: DailyNoteSnapshot = serde_json::from_str(&json)
                .map_err(|_| "实时便签缓存损坏，请刷新后重试".to_owned())?;
            snapshot.fetched_at = u64::try_from(fetched_at).unwrap_or(snapshot.fetched_at);
            Ok(Some(snapshot))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = uid;
            Ok(None)
        }
    }

    /// Saves the latest successful `MiYouShe` real-time daily note snapshot.
    pub fn save_daily_note_cache(&self, snapshot: &DailyNoteSnapshot) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            crate::model::validate_uid(&snapshot.uid)?;
            let json =
                serde_json::to_string(snapshot).map_err(|_| "实时便签缓存序列化失败".to_owned())?;
            let fetched_at = i64::try_from(snapshot.fetched_at)
                .map_err(|_| "实时便签缓存时间超出范围".to_owned())?;
            self.write(|tx| {
                tx.ensure_uid_space(&snapshot.uid)?;
                tx.execute(
                    "INSERT INTO daily_note_cache (uid, snapshot_json, fetched_at)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(uid) DO UPDATE SET
                         snapshot_json = excluded.snapshot_json,
                         fetched_at = excluded.fetched_at",
                    rusqlite::params![snapshot.uid, json, fetched_at],
                )?;
                Ok(())
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = snapshot;
            Err("本期仅支持在 Windows 保存实时便签缓存".into())
        }
    }

    /// Loads lightweight nickname, region and snapshot count summaries for every UID space.
    pub fn load_uid_space_summaries(&self) -> Result<Vec<UidSpaceSummary>, String> {
        #[cfg(target_os = "windows")]
        {
            #[cfg(any(test, feature = "test-support"))]
            read_counters::record_space_summary_read();
            self.read(read_uid_space_summaries)
        }
        #[cfg(not(target_os = "windows"))]
        {
            Ok(Vec::new())
        }
    }

    /// Aggregates local inventory, roster, wish, and achievement counts for `uid`.
    pub fn load_uid_overview_metrics(&self, uid: &str) -> Result<UidOverviewMetrics, String> {
        #[cfg(target_os = "windows")]
        {
            crate::model::validate_uid(uid)?;
            #[cfg(any(test, feature = "test-support"))]
            read_counters::record_overview_metrics_read();
            self.read(|tx| read_uid_overview_metrics(tx, uid))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = uid;
            Ok(UidOverviewMetrics::default())
        }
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

    /// Seeds one built-in-capture weapon snapshot for the isolated fixture.
    ///
    /// Only available with the `fixture` feature; production builds never expose
    /// this test helper.
    #[cfg(feature = "fixture")]
    pub fn seed_weapon_snapshot_for_tests(
        &self,
        uid: &str,
        captured_at: &str,
        captured_nanos: i64,
        weapons_json: &str,
    ) -> Result<(), String> {
        self.write(|tx| {
            tx.ensure_uid_space(uid)?;
            tx.execute(
                "INSERT INTO inventory_snapshots
                     (uid, captured_at, captured_nanos, source, good_version, weapons_json, artifacts_json, coverage)
                     VALUES (?1, ?2, ?3, 'Genshin-Go', 3, ?4, '[]', 1)",
                rusqlite::params![uid, captured_at, captured_nanos, weapons_json],
            )?;
            Ok(())
        })
    }

    /// Seeds one built-in-capture material snapshot for the isolated fixture.
    ///
    /// Only available with the `fixture` feature; production builds never expose
    /// this test helper.
    #[cfg(feature = "fixture")]
    pub fn seed_material_snapshot_for_tests(
        &self,
        uid: &str,
        captured_at: &str,
        captured_nanos: i64,
        materials: &[(&str, u32)],
    ) -> Result<(), String> {
        self.write(|tx| {
            tx.ensure_uid_space(uid)?;
            tx.execute(
                "INSERT INTO inventory_snapshots
                     (uid, captured_at, captured_nanos, source, good_version, weapons_json, artifacts_json, coverage)
                     VALUES (?1, ?2, ?3, 'Genshin-Go', 3, '[]', '[]', 4)",
                rusqlite::params![uid, captured_at, captured_nanos],
            )?;
            let id = tx.last_insert_rowid();
            let mut catalog = tx.prepare(
                "INSERT INTO material_catalog (good_key) VALUES (?1) ON CONFLICT(good_key) DO NOTHING",
            )?;
            let mut amount = tx.prepare(
                "INSERT INTO inventory_materials (snapshot_id, good_key, quantity) VALUES (?1, ?2, ?3)",
            )?;
            for (key, quantity) in materials {
                catalog.execute([key])?;
                amount.execute(rusqlite::params![id, key, quantity])?;
            }
            Ok(())
        })
    }

    /// Seeds the isolated fixture's wish history for one UID.
    ///
    /// Only available with the `fixture` feature; production builds never expose
    /// this test helper.
    #[cfg(feature = "fixture")]
    pub fn seed_wish_history_for_tests(&self, uid: &str, records_json: &str) -> Result<(), String> {
        let wishes: Vec<crate::wishes::archive::Wish> = serde_json::from_str(records_json)
            .map_err(|error| format!("测试祈愿记录无效：{error}"))?;
        self.write(|tx| {
            tx.ensure_uid_space(uid)?;
            let mut insert = tx.prepare(
                "INSERT INTO wish_records (uid, record_id, drawn_at, record_json)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for wish in &wishes {
                let json = serde_json::to_string(wish)
                    .map_err(|error| DbError::from(error.to_string()))?;
                insert.execute(rusqlite::params![uid, wish.id, wish.time, json])?;
            }
            Ok(())
        })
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

    fn grant_windows(&self, scope: &GrantScope<'_>) -> Result<DeviceGrant, String> {
        match scope {
            GrantScope::DeviceOnly => Ok(DeviceGrant {
                device_id: self.device_id()?,
                authorization: None,
            }),
            GrantScope::WebAccountById(account_id) => self.grant_web_account(account_id),
            GrantScope::VerifiedWeb(account) => self.grant_verified_web(account),
            GrantScope::VerifiedCommunity(account) => self.grant_verified_community(account),
        }
    }

    fn read_device_id(tx: &ReadTx<'_>) -> Result<String, DbError> {
        tx.query_row(
            "SELECT device_id FROM passport_device WHERE singleton = 1",
            [],
            |row| row.get(0),
        )
    }

    fn device_id(&self) -> Result<String, String> {
        self.read(|tx| {
            tx.query_row(
                "SELECT device_id FROM passport_device WHERE singleton = 1",
                [],
                |row| row.get(0),
            )
        })
    }

    fn grant_web_account(&self, account_id: &str) -> Result<DeviceGrant, String> {
        let (device_id, encrypted) = self.read(|tx| {
            let device_id = Self::read_device_id(tx)?;
            let encrypted: Vec<u8> = tx
                .query_optional(
                    "SELECT protected_cookie FROM account_authorization
                     WHERE singleton = 1 AND account_id = ?1",
                    [account_id],
                    |row| row.get(0),
                )?
                .ok_or("账号授权不存在，请重新扫码")?;
            Ok((device_id, encrypted))
        })?;
        let auth = Authorization {
            account_id: account_id.into(),
            cookie_header: cipher::decrypt_cookie(self.inner.cipher.as_ref(), encrypted)?,
            community_cookie: None,
        };
        auth.validate()?;
        Ok(DeviceGrant {
            device_id,
            authorization: Some(auth),
        })
    }

    fn grant_verified_web(&self, account: &VerifiedAccount) -> Result<DeviceGrant, String> {
        let (device_id, encrypted) = self.read(|tx| {
            let device_id = Self::read_device_id(tx)?;
            let encrypted = tx.query_optional(
                "SELECT protected_cookie
                 FROM account_authorization
                 WHERE singleton = 1 AND account_id = ?1 AND uid = ?2 AND revision = ?3",
                rusqlite::params![account.account_id, account.uid, account.revision],
                |row| row.get::<_, Vec<u8>>(0),
            )?;
            Ok((device_id, encrypted))
        })?;
        let Some(web) = encrypted else {
            return Ok(DeviceGrant {
                device_id,
                authorization: None,
            });
        };
        let auth = Authorization {
            account_id: account.account_id.clone(),
            cookie_header: cipher::decrypt_cookie(self.inner.cipher.as_ref(), web)?,
            community_cookie: None,
        };
        Ok(DeviceGrant {
            device_id,
            authorization: Some(auth),
        })
    }

    fn grant_verified_community(&self, account: &VerifiedAccount) -> Result<DeviceGrant, String> {
        let (device_id, row) = self.read(|tx| {
            let device_id = Self::read_device_id(tx)?;
            let row = tx.query_optional(
                "SELECT protected_cookie, protected_community_cookie
                 FROM account_authorization
                 WHERE singleton = 1 AND account_id = ?1 AND uid = ?2 AND revision = ?3",
                rusqlite::params![account.account_id, account.uid, account.revision],
                |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Option<Vec<u8>>>(1)?)),
            )?;
            Ok((device_id, row))
        })?;
        let Some((web, community)) = row else {
            return Ok(DeviceGrant {
                device_id,
                authorization: None,
            });
        };
        let auth = Authorization {
            account_id: account.account_id.clone(),
            cookie_header: cipher::decrypt_cookie(self.inner.cipher.as_ref(), web)?,
            community_cookie: community
                .map(|bytes| cipher::decrypt_cookie(self.inner.cipher.as_ref(), bytes))
                .transpose()?,
        };
        Ok(DeviceGrant {
            device_id,
            authorization: Some(auth),
        })
    }

    /// Loads every closed session with at least ten effective seconds, newest first.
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

#[cfg(target_os = "windows")]
fn read_account_profile_cache(
    tx: &ReadTx<'_>,
    uid: &str,
) -> Result<Option<AccountProfileCache>, DbError> {
    tx.query_optional(
        "SELECT uid, nickname, region_name, avatar_url, adventure_rank, active_days,
                achievement_number, avatar_number, full_fetter_avatar_num, spiral_abyss,
                role_combat_round, updated_at
         FROM account_profile_cache
         WHERE uid = ?1",
        [uid],
        |row| {
            let opt_u32 = |idx: usize| -> rusqlite::Result<Option<u32>> {
                Ok(row
                    .get::<_, Option<i64>>(idx)?
                    .and_then(|value| u32::try_from(value).ok()))
            };
            let updated_at = u64::try_from(row.get::<_, i64>(11)?).unwrap_or(0);
            Ok(AccountProfileCache {
                uid: row.get(0)?,
                nickname: row.get(1)?,
                region_name: row.get(2)?,
                avatar_url: row.get(3)?,
                adventure_rank: opt_u32(4)?,
                active_days: opt_u32(5)?,
                achievement_number: opt_u32(6)?,
                avatar_number: opt_u32(7)?,
                full_fetter_avatar_num: opt_u32(8)?,
                spiral_abyss: row.get(9)?,
                role_combat_round: opt_u32(10)?,
                updated_at,
            })
        },
    )
}

#[cfg(target_os = "windows")]
fn read_uid_space_summaries(tx: &ReadTx<'_>) -> Result<Vec<UidSpaceSummary>, DbError> {
    tx.query_vec(
        "SELECT s.uid, c.nickname, c.region_name,
                (SELECT COUNT(*) FROM inventory_snapshots i WHERE i.uid = s.uid)
         FROM uid_spaces s
         LEFT JOIN account_profile_cache c ON c.uid = s.uid
         ORDER BY s.uid",
        [],
        |row| {
            let count: i64 = row.get(3)?;
            Ok(UidSpaceSummary {
                uid: row.get(0)?,
                nickname: row.get(1)?,
                region_name: row.get(2)?,
                snapshot_count: usize::try_from(count).unwrap_or(0),
            })
        },
    )
}

#[cfg(target_os = "windows")]
#[expect(
    clippy::too_many_lines,
    reason = "aggregates all UID overview metrics and previous-snapshot deltas in one database read"
)]
fn read_uid_overview_metrics(tx: &ReadTx<'_>, uid: &str) -> Result<UidOverviewMetrics, DbError> {
    if !tx.uid_exists(uid)? {
        return Ok(UidOverviewMetrics::default());
    }
    let headers = crate::inventory::store::headers(tx, uid)?;
    let snapshot_count = headers.len();
    let latest_snapshot_source = headers.first().map(|header| header.source.clone());
    let latest_snapshot_at = headers.first().map(|header| header.captured_at.clone());

    let mut weapon_headers = headers
        .iter()
        .filter(|header| (header.coverage & crate::inventory::WEAPONS) != 0);
    let latest_weapon_count = weapon_headers
        .next()
        .map(|header| snapshot_weapon_count(tx, uid, header.id))
        .transpose()?;
    let previous_weapon_count = weapon_headers
        .next()
        .map(|header| snapshot_weapon_count(tx, uid, header.id))
        .transpose()?;

    let mut artifact_headers = headers
        .iter()
        .filter(|header| (header.coverage & crate::inventory::ARTIFACTS) != 0);
    let latest_artifacts = artifact_headers
        .next()
        .map(|header| snapshot_artifact_counts(tx, uid, header.id))
        .transpose()?;
    let previous_artifacts = artifact_headers
        .next()
        .map(|header| snapshot_artifact_counts(tx, uid, header.id))
        .transpose()?;

    let mut material_headers = headers
        .iter()
        .filter(|header| (header.coverage & crate::inventory::MATERIALS) != 0);
    let latest_material_id = material_headers.next().map(|header| header.id);
    let previous_material_id = material_headers.next().map(|header| header.id);
    let latest_primogem = latest_material_id
        .map(|id| snapshot_material(tx, id, "Primogem"))
        .transpose()?
        .flatten();
    let previous_primogem = previous_material_id
        .map(|id| snapshot_material(tx, id, "Primogem"))
        .transpose()?
        .flatten();
    let latest_mora = latest_material_id
        .map(|id| snapshot_material(tx, id, "Mora"))
        .transpose()?
        .flatten();
    let previous_mora = previous_material_id
        .map(|id| snapshot_material(tx, id, "Mora"))
        .transpose()?
        .flatten();

    let local_character_count = tx
        .query_optional(
            "SELECT characters FROM owned_characters WHERE uid = ?1",
            [uid],
            |row| row.get::<_, String>(0),
        )?
        .map(|json| {
            serde_json::from_str::<Vec<crate::roster::Character>>(&json)
                .map(|characters| characters.len())
                .map_err(|_| DbError::from("本机角色记录无效"))
        })
        .transpose()?;

    let wish_count = tx
        .query_row(
            "SELECT COUNT(*) FROM wish_records WHERE uid = ?1",
            [uid],
            |row| row.get::<_, i64>(0),
        )
        .map(|count| usize::try_from(count).unwrap_or(0))?;

    let local_achievement_count = crate::achievements::store::load_records(tx, uid)?
        .into_iter()
        .filter(|record| record.completed())
        .count();

    Ok(UidOverviewMetrics {
        snapshot_count,
        latest_snapshot_source,
        latest_snapshot_at,
        primogem: latest_primogem,
        primogem_delta: latest_primogem
            .zip(previous_primogem)
            .map(|(latest, previous)| i64::from(latest) - i64::from(previous)),
        mora: latest_mora,
        mora_delta: latest_mora
            .zip(previous_mora)
            .map(|(latest, previous)| i64::from(latest) - i64::from(previous)),
        wish_count,
        local_character_count,
        weapon_count: latest_weapon_count,
        weapon_delta: count_delta(latest_weapon_count, previous_weapon_count),
        artifact_total: latest_artifacts.map(|counts| counts.0),
        artifact_delta: count_delta(
            latest_artifacts.map(|counts| counts.0),
            previous_artifacts.map(|counts| counts.0),
        ),
        artifact_four_star: latest_artifacts.map(|counts| counts.1),
        artifact_three_star: latest_artifacts.map(|counts| counts.2),
        artifact_four_delta: count_delta(
            latest_artifacts.map(|counts| counts.1),
            previous_artifacts.map(|counts| counts.1),
        ),
        artifact_three_delta: count_delta(
            latest_artifacts.map(|counts| counts.2),
            previous_artifacts.map(|counts| counts.2),
        ),
        local_achievement_count,
    })
}

#[cfg(target_os = "windows")]
fn snapshot_weapon_count(tx: &ReadTx<'_>, uid: &str, id: i64) -> Result<usize, DbError> {
    let count: i64 = tx.query_row(
        "SELECT json_array_length(weapons_json)
         FROM inventory_snapshots
         WHERE uid = ?1 AND id = ?2",
        rusqlite::params![uid, id],
        |row| row.get(0),
    )?;
    Ok(usize::try_from(count).unwrap_or(0))
}

#[cfg(target_os = "windows")]
fn snapshot_artifact_counts(
    tx: &ReadTx<'_>,
    uid: &str,
    id: i64,
) -> Result<(usize, usize, usize), DbError> {
    let (total, four_star, three_star): (i64, i64, i64) = tx.query_row(
        "SELECT COUNT(*),
                COALESCE(SUM(CASE WHEN rarity = 4 THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN rarity = 3 THEN 1 ELSE 0 END), 0)
         FROM (
             SELECT json_extract(value, '$.rarity') AS rarity
             FROM inventory_snapshots, json_each(artifacts_json)
             WHERE inventory_snapshots.uid = ?1 AND inventory_snapshots.id = ?2
         )",
        rusqlite::params![uid, id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    Ok((
        usize::try_from(total).unwrap_or(0),
        usize::try_from(four_star).unwrap_or(0),
        usize::try_from(three_star).unwrap_or(0),
    ))
}

#[cfg(target_os = "windows")]
fn snapshot_material(
    tx: &ReadTx<'_>,
    snapshot_id: i64,
    good_key: &str,
) -> Result<Option<u32>, DbError> {
    let value = tx.query_optional(
        "SELECT quantity FROM inventory_materials WHERE snapshot_id = ?1 AND good_key = ?2",
        rusqlite::params![snapshot_id, good_key],
        |row| row.get::<_, i64>(0),
    )?;
    Ok(value.and_then(|qty| u32::try_from(qty).ok()))
}

#[cfg(target_os = "windows")]
fn count_delta(latest: Option<usize>, previous: Option<usize>) -> Option<i64> {
    let latest = i64::try_from(latest?).ok()?;
    let previous = i64::try_from(previous?).ok()?;
    Some(latest - previous)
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
