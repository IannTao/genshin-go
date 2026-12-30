//! Account, UID-space, and credential persistence over the generic LocalDb.
//!
//! LocalDb owns connections, transactions, and migrations; this store owns the
//! account/UID durable tables and credential grant projections.

use crate::local_db::{DbError, DeviceGrant, GrantScope, LocalDb, ReadTx};
use crate::model::{Authorization, Profile, VerifiedAccount};

impl LocalDb {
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
                crate::game_sign_in_store::delete_uid_records(tx, uid)?;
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
            let encrypted = self.encrypt_cookie(authorization.cookie_header)?;
            let community = authorization
                .community_cookie
                .map(|cookie| self.encrypt_cookie(cookie))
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
}

#[cfg(target_os = "windows")]
impl LocalDb {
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
            cookie_header: self.decrypt_cookie(encrypted)?,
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
            cookie_header: self.decrypt_cookie(web)?,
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
            cookie_header: self.decrypt_cookie(web)?,
            community_cookie: community
                .map(|bytes| self.decrypt_cookie(bytes))
                .transpose()?,
        };
        Ok(DeviceGrant {
            device_id,
            authorization: Some(auth),
        })
    }
}
