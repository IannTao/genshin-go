//! Game sign-in persistence and preference reads over the generic LocalDb.

use crate::local_db::{DbError, LocalDb, WriteTx};
use crate::model::{GameSignInRecord, GameSignInStatus, VerifiedAccount};

#[cfg(target_os = "windows")]
struct GameSignInRow {
    day: i64,
    status: String,
    reward_name: Option<String>,
    reward_count: Option<i64>,
    month_signed_days: Option<i64>,
    updated_at: i64,
}

impl LocalDb {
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
}

/// Removes every game sign-in record for one UID within the caller transaction.
#[cfg(target_os = "windows")]
pub(crate) fn delete_uid_records(tx: &WriteTx<'_>, uid: &str) -> Result<(), DbError> {
    tx.execute("DELETE FROM game_sign_in_records WHERE uid = ?1", [uid])?;
    Ok(())
}
