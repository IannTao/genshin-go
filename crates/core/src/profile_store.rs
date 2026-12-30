//! Cached profile, daily-note, and per-UID overview reads over the generic LocalDb.

use crate::local_db::{DbError, LocalDb, ReadTx, UidSpaceSummary};
use crate::model::{AccountProfileCache, DailyNoteSnapshot, UidOverviewMetrics};

/// Saved growth-plan and artifact-preset counts shown on the owned-character page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProfileCounts {
    /// Character plus weapon growth plans for one UID.
    pub growth: usize,
    /// Artifact presets for one UID.
    pub presets: usize,
}

impl LocalDb {
    /// Reads the growth-plan and artifact-preset badge counts for `uid`.
    pub fn load_profile_counts(&self, uid: &str) -> Result<ProfileCounts, String> {
        #[cfg(target_os = "windows")]
        {
            crate::model::validate_uid(uid)?;
            self.read(|tx| read_profile_counts(tx, uid))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = uid;
            Ok(ProfileCounts::default())
        }
    }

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
            crate::local_db::read_counters::record_space_summary_read();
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
            crate::local_db::read_counters::record_overview_metrics_read();
            self.read(|tx| read_uid_overview_metrics(tx, uid))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = uid;
            Ok(UidOverviewMetrics::default())
        }
    }
}

/// Reads growth-plan and artifact-preset counts for one UID over a read transaction.
#[cfg(target_os = "windows")]
pub(crate) fn read_profile_counts(tx: &ReadTx<'_>, uid: &str) -> Result<ProfileCounts, DbError> {
    let (growth, presets) = tx.query_row(
        "SELECT
            (SELECT COUNT(*) FROM character_growth_plans WHERE uid = ?1) +
            (SELECT COUNT(*) FROM weapon_growth_plans WHERE uid = ?1),
            (SELECT COUNT(*) FROM artifact_presets WHERE uid = ?1)",
        [uid],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
    )?;
    Ok(ProfileCounts {
        growth: usize::try_from(growth.max(0)).unwrap_or(0),
        presets: usize::try_from(presets.max(0)).unwrap_or(0),
    })
}

#[cfg(target_os = "windows")]
pub(crate) fn read_account_profile_cache(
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

/// Reads lightweight nickname, region and snapshot count summaries for every UID space.
#[cfg(target_os = "windows")]
pub(crate) fn read_uid_space_summaries(tx: &ReadTx<'_>) -> Result<Vec<UidSpaceSummary>, DbError> {
    let snapshot_counts = crate::inventory::store::snapshot_counts_by_uid(tx)?;
    let rows: Vec<(String, Option<String>, Option<String>)> = tx.query_vec(
        "SELECT s.uid, c.nickname, c.region_name
         FROM uid_spaces s
         LEFT JOIN account_profile_cache c ON c.uid = s.uid
         ORDER BY s.uid",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    Ok(rows
        .into_iter()
        .map(|(uid, nickname, region_name)| UidSpaceSummary {
            snapshot_count: snapshot_counts.get(&uid).copied().unwrap_or(0),
            uid,
            nickname,
            region_name,
        })
        .collect())
}

#[cfg(target_os = "windows")]
pub(crate) fn read_uid_overview_metrics(
    tx: &ReadTx<'_>,
    uid: &str,
) -> Result<UidOverviewMetrics, DbError> {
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
        .map(|header| crate::inventory::store::snapshot_weapon_count(tx, uid, header.id))
        .transpose()?;
    let previous_weapon_count = weapon_headers
        .next()
        .map(|header| crate::inventory::store::snapshot_weapon_count(tx, uid, header.id))
        .transpose()?;

    let mut artifact_headers = headers
        .iter()
        .filter(|header| (header.coverage & crate::inventory::ARTIFACTS) != 0);
    let latest_artifacts = artifact_headers
        .next()
        .map(|header| crate::inventory::store::snapshot_artifact_counts(tx, uid, header.id))
        .transpose()?;
    let previous_artifacts = artifact_headers
        .next()
        .map(|header| crate::inventory::store::snapshot_artifact_counts(tx, uid, header.id))
        .transpose()?;

    let mut material_headers = headers
        .iter()
        .filter(|header| (header.coverage & crate::inventory::MATERIALS) != 0);
    let latest_material_id = material_headers.next().map(|header| header.id);
    let previous_material_id = material_headers.next().map(|header| header.id);
    let latest_primogem = latest_material_id
        .map(|id| crate::inventory::store::snapshot_material(tx, id, "Primogem"))
        .transpose()?
        .flatten();
    let previous_primogem = previous_material_id
        .map(|id| crate::inventory::store::snapshot_material(tx, id, "Primogem"))
        .transpose()?
        .flatten();
    let latest_mora = latest_material_id
        .map(|id| crate::inventory::store::snapshot_material(tx, id, "Mora"))
        .transpose()?
        .flatten();
    let previous_mora = previous_material_id
        .map(|id| crate::inventory::store::snapshot_material(tx, id, "Mora"))
        .transpose()?
        .flatten();

    let local_character_count = crate::roster::character_count(tx, uid)?;

    let wish_count = crate::wishes::store::count_records(tx, uid)?;

    let local_achievement_count = crate::achievements::store::completed_count(tx, uid)?;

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
fn count_delta(latest: Option<usize>, previous: Option<usize>) -> Option<i64> {
    let latest = i64::try_from(latest?).ok()?;
    let previous = i64::try_from(previous?).ok()?;
    Some(latest - previous)
}

#[cfg(all(test, target_os = "windows"))]
#[expect(
    clippy::expect_used,
    reason = "profile store ReadTx tests fail fast with explicit fixtures"
)]
mod tests {
    use super::*;
    use crate::inventory::{archive::Inventory, save_captured_inventory};
    use crate::local_db::TempDb;

    const UID: &str = "123456789";

    #[test]
    fn profile_read_tx_functions_serve_cache_summaries_and_overview()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = TempDb::with_uids("genshin-go-profile-store-read-tx", &[UID])?;
        assert_eq!(db.read(|tx| read_account_profile_cache(tx, UID))?, None);
        let cache = AccountProfileCache {
            uid: UID.to_owned(),
            nickname: Some("旅行者".into()),
            region_name: Some("天空岛".into()),
            adventure_rank: Some(60),
            updated_at: 42,
            ..AccountProfileCache::default()
        };
        db.save_account_profile_cache(&cache)?;
        let loaded = db
            .read(|tx| read_account_profile_cache(tx, UID))?
            .expect("cached profile");
        assert_eq!(loaded.nickname.as_deref(), Some("旅行者"));
        assert_eq!(loaded.region_name.as_deref(), Some("天空岛"));

        save_captured_inventory(
            &db,
            UID,
            &Inventory {
                weapons: Vec::new(),
                artifacts: Vec::new(),
                materials: std::collections::BTreeMap::from([("Primogem".into(), 160)]),
            },
            1_760_000_000_000,
        )?;
        let summaries = db.read(read_uid_space_summaries)?;
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].uid, UID);
        assert_eq!(summaries[0].snapshot_count, 1);
        assert_eq!(summaries[0].nickname.as_deref(), Some("旅行者"));
        let metrics = db.read(|tx| read_uid_overview_metrics(tx, UID))?;
        assert_eq!(metrics.snapshot_count, 1);
        assert_eq!(metrics.primogem, Some(160));
        Ok(())
    }
}
