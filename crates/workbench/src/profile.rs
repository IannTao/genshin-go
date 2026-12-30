//! Profile model re-exports, shared snapshot cache, pure projections and UTC+8
//! timestamp formatting. Domain boundaries and revision ownership follow
//! `docs/architecture/profile-domain.md`.

use chrono::{DateTime, FixedOffset, Utc};

pub use genshin_go_core::model::{Profile, VerifiedAccount, validate_uid};

pub(crate) mod cache;
pub(crate) mod contracts;
pub(crate) mod projection;
pub(crate) mod view;

#[cfg(all(test, target_os = "windows"))]
mod architecture_tests;

#[cfg(test)]
mod tests;

/// Profile-page snapshots older than this carry the stale badge.
pub(crate) const STALE_AFTER_MS: i64 = 24 * 60 * 60 * 1000;
const DISPLAY_OFFSET_SECONDS: i32 = 8 * 3600;

/// Player-facing snapshot timestamp shared by the roster and growth panels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SnapshotTime {
    /// Time rendered in the documented display timezone: `YYYY-MM-DD HH:mm（UTC+8）`.
    pub(crate) display: String,
    /// Relative age such as `3 小时前` or `1 年前`.
    pub(crate) relative: String,
    /// Whether the snapshot exceeds [`STALE_AFTER_MS`].
    pub(crate) stale: bool,
}

/// Formats one profile-page snapshot timestamp in UTC+8 with relative age and staleness.
pub(crate) fn snapshot_time(ms: i64) -> Option<SnapshotTime> {
    snapshot_time_at(ms, Utc::now().timestamp_millis())
}

/// Parses an RFC3339 capture timestamp and formats it with the profile snapshot rule.
pub(crate) fn snapshot_time_from_raw(raw: &str) -> Option<SnapshotTime> {
    let ms = DateTime::parse_from_rfc3339(raw.trim())
        .ok()?
        .timestamp_millis();
    snapshot_time(ms)
}

pub(crate) fn snapshot_time_at(ms: i64, now_ms: i64) -> Option<SnapshotTime> {
    let offset = FixedOffset::east_opt(DISPLAY_OFFSET_SECONDS)?;
    let time = DateTime::from_timestamp_millis(ms)?.with_timezone(&offset);
    let age_ms = now_ms.saturating_sub(ms);
    Some(SnapshotTime {
        display: format!("{}（UTC+8）", time.format("%Y-%m-%d %H:%M")),
        relative: relative_age(age_ms),
        stale: age_ms >= STALE_AFTER_MS,
    })
}

fn relative_age(age_ms: i64) -> String {
    let seconds = age_ms.max(0) / 1000;
    if seconds < 60 {
        "刚刚".to_owned()
    } else if seconds < 3_600 {
        format!("{} 分钟前", seconds / 60)
    } else if seconds < 86_400 {
        format!("{} 小时前", seconds / 3_600)
    } else {
        let days = seconds / 86_400;
        if days < 30 {
            format!("{days} 天前")
        } else if days < 365 {
            format!("{} 个月前", days / 30)
        } else {
            format!("{} 年前", days / 365)
        }
    }
}
