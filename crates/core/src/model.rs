//! Domain values shared by the storage, service, and UI layers.
//!
//! These types are intentionally free of any UI dependency so that other
//! platform entry points can reuse them.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Identifies the saved `MiHoYo` account and its verified game UID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedAccount {
    /// Identifies the `MiHoYo` account.
    pub account_id: String,
    /// Identifies the game character verified for that account.
    pub uid: String,
    /// Identifies the saved authorization used for concurrent changes.
    pub revision: String,
}

/// Describes the locally available UID spaces and current authorization.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Profile {
    /// Contains the UIDs of the local data spaces.
    pub uids: Vec<String>,
    /// Contains the UID selected for browsing local data.
    pub active_uid: Option<String>,
    /// Contains the sole locally saved account, when authorized.
    pub account: Option<VerifiedAccount>,
}

/// Validates one 9- or 10-digit game UID.
pub fn validate_uid(uid: &str) -> Result<(), String> {
    if matches!(uid.len(), 9 | 10)
        && !uid.starts_with('0')
        && uid.bytes().all(|byte| byte.is_ascii_digit())
    {
        Ok(())
    } else {
        Err("请输入 9 或 10 位有效游戏 UID".into())
    }
}

/// Holds an active passport QR login session.
#[derive(Clone, PartialEq)]
pub struct QrSession {
    /// Contains the URL encoded into the QR image.
    pub url: String,
    /// Identifies the QR login attempt to the passport service.
    pub ticket: String,
    /// Identifies the device used for both creation and polling.
    pub device: String,
}

/// Contains a `MiHoYo` account identifier and its in-memory session cookies.
#[derive(Clone)]
pub struct Authorization {
    /// Identifies a `MiHoYo` account rather than a game character.
    pub account_id: String,
    /// Contains the Cookie request header and must never be logged.
    pub cookie_header: String,
    /// Contains the optional session Cookie used for community sign-in submissions.
    pub community_cookie: Option<String>,
}

impl fmt::Debug for Authorization {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Authorization")
            .field("account_id", &self.account_id)
            .field("cookie_header", &"[REDACTED]")
            .field(
                "community_cookie",
                &self.community_cookie.as_ref().map(|_| "[REDACTED]"),
            )
            .finish()
    }
}

impl Authorization {
    /// Validates the account identifier and bounded Cookie payload.
    pub fn validate(&self) -> Result<(), String> {
        if self.account_id.is_empty()
            || self.account_id.len() > 20
            || !self.account_id.bytes().all(|c| c.is_ascii_digit())
            || self.cookie_header.is_empty()
            || self.cookie_header.len() > 8192
            || self
                .community_cookie
                .as_ref()
                .is_some_and(|cookie| cookie.is_empty() || cookie.len() > 8192)
        {
            return Err("账号授权数据无效".into());
        }
        Ok(())
    }
}

/// Describes the passport QR state visible to the launcher.
pub enum QrStatus {
    /// Indicates that the QR code has not been scanned.
    Waiting,
    /// Indicates that a phone has scanned the QR code.
    Scanned,
    /// Contains a confirmed account authorization.
    Confirmed(Authorization),
    /// Indicates that the QR code is no longer usable.
    Expired,
    /// Indicates that the scan was cancelled.
    Cancelled,
}

/// Message used by adapters that do not implement game sign-in.
pub const UNSUPPORTED: &str = "本期仅支持 Windows 游戏签到";

/// Persisted outcome for one Beijing date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameSignInStatus {
    /// The launcher submitted today's game sign-in.
    Signed,
    /// The service reported that today was already signed in.
    AlreadySigned,
    /// The check or submission failed for a retryable reason.
    Failed,
    /// The service requires manual verification for this day.
    Verification,
    /// The shared authorization is no longer accepted.
    Authorization,
}

impl GameSignInStatus {
    /// Encodes the outcome for persistence.
    pub const fn as_db(self) -> &'static str {
        match self {
            Self::Signed => "signed",
            Self::AlreadySigned => "already_signed",
            Self::Failed => "failed",
            Self::Verification => "verification",
            Self::Authorization => "authorization",
        }
    }

    /// Decodes a persisted outcome.
    pub fn from_db(text: &str) -> Option<Self> {
        match text {
            "signed" => Some(Self::Signed),
            "already_signed" => Some(Self::AlreadySigned),
            "failed" => Some(Self::Failed),
            "verification" => Some(Self::Verification),
            "authorization" => Some(Self::Authorization),
            _ => None,
        }
    }

    /// Reports whether the day counts as a completed sign-in.
    pub const fn is_complete(self) -> bool {
        matches!(self, Self::Signed | Self::AlreadySigned)
    }

    /// Short and long labels for the status.
    pub const fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Signed => ("今日签到成功", "签到成功"),
            Self::AlreadySigned => ("今日已签到", "已签到"),
            Self::Failed => ("今日签到失败", "签到失败"),
            Self::Verification => ("今日签到失败（需要人工验证）", "需要安全验证"),
            Self::Authorization => ("今日签到失败（授权不可用）", "授权不可用"),
        }
    }
}

/// One persisted game sign-in record keyed by account, UID, and Beijing date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameSignInRecord {
    /// Beijing calendar day as days since the Unix epoch.
    pub day: u64,
    /// Persisted outcome for the day.
    pub status: GameSignInStatus,
    /// Reward name when the activity definition was available.
    pub reward_name: Option<String>,
    /// Reward amount when the activity definition was available.
    pub reward_count: Option<u64>,
    /// Signed days in the month reported for the day.
    pub month_signed_days: Option<u32>,
    /// Unix seconds of the last update.
    pub updated_at: u64,
}

/// Verified official game role metadata returned by the Passport binding endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedRoleInfo {
    /// Verified 9- or 10-digit official game UID.
    pub uid: String,
    /// In-game nickname, when returned by the binding service.
    pub nickname: Option<String>,
    /// Region display name, when returned by the binding service.
    pub region_name: Option<String>,
    /// Adventure rank (1–60), when returned by the binding service.
    pub adventure_rank: Option<u32>,
}

/// Cached player profile and battle chronicle overview for one game UID.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountProfileCache {
    /// Game UID owning this cached profile.
    pub uid: String,
    /// In-game nickname, when fetched.
    pub nickname: Option<String>,
    /// Server region display name (for example `天空岛`), when known.
    pub region_name: Option<String>,
    /// Remote character/head avatar URL, when fetched.
    pub avatar_url: Option<String>,
    /// Player adventure rank (1–60), when fetched.
    pub adventure_rank: Option<u32>,
    /// Active days recorded by the chronicle, when fetched.
    pub active_days: Option<u32>,
    /// Total achievements reported by the chronicle, when fetched.
    pub achievement_number: Option<u32>,
    /// Owned character count reported by the chronicle, when fetched.
    pub avatar_number: Option<u32>,
    /// Count of characters at max friendship level, when fetched.
    pub full_fetter_avatar_num: Option<u32>,
    /// Spiral Abyss summary (for example `12-3`), when fetched.
    pub spiral_abyss: Option<String>,
    /// Imaginarium Theater max completed round, when unlocked.
    pub role_combat_round: Option<u32>,
    /// Unix seconds when this cache entry was last updated.
    pub updated_at: u64,
}

/// One expedition entry from the `MiYouShe` daily note reply.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyNoteExpedition {
    /// Character side avatar URL returned by the daily note reply.
    pub avatar_side_icon: Option<String>,
    /// Optional character display name when the service or fixture provides it.
    pub name: Option<String>,
    /// Whether the expedition status is already finished.
    pub finished: bool,
    /// Remaining seconds until the expedition finishes, when reported.
    pub remained_seconds: Option<u64>,
}

/// Parametric transformer cooldown summary from the daily note reply.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyNoteTransformer {
    /// Whether the account has obtained the gadget.
    pub obtained: bool,
    /// Whether the cooldown has completed and the gadget can be used.
    pub reached: bool,
    /// Remaining cooldown seconds when not yet ready.
    pub remaining_seconds: u64,
}

/// One current/total progress pair for a `砺行修远` cycle.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyNoteProgress {
    /// Completed count.
    pub current: u32,
    /// Target count.
    pub total: u32,
}

/// Version-activity `砺行修远` period and weekly progress, kept optional so
/// missing service fields never fabricate zero values.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyNoteLixing {
    /// Current period progress.
    pub period: Option<DailyNoteProgress>,
    /// Current week progress.
    pub week: Option<DailyNoteProgress>,
}

/// Parsed `MiYouShe` real-time daily note snapshot for one game UID.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyNoteSnapshot {
    /// Game UID owning this snapshot.
    pub uid: String,
    /// Current original resin amount.
    pub current_resin: Option<u32>,
    /// Maximum original resin capacity.
    pub max_resin: Option<u32>,
    /// Seconds until resin is full.
    pub resin_recovery_time: Option<u64>,
    /// Completed daily commissions.
    pub finished_task_num: Option<u32>,
    /// Total daily commissions.
    pub total_task_num: Option<u32>,
    /// Whether the extra commission reward has been claimed.
    pub is_extra_task_reward_received: Option<bool>,
    /// Remaining weekly boss resin discounts.
    pub remain_resin_discount_num: Option<u32>,
    /// Weekly boss resin discount limit.
    pub resin_discount_num_limit: Option<u32>,
    /// Current number of dispatched expeditions.
    pub current_expedition_num: Option<u32>,
    /// Maximum number of expeditions.
    pub max_expedition_num: Option<u32>,
    /// Individual expedition entries.
    pub expeditions: Vec<DailyNoteExpedition>,
    /// Current realm currency.
    pub current_home_coin: Option<u32>,
    /// Maximum realm currency capacity.
    pub max_home_coin: Option<u32>,
    /// Seconds until realm currency storage is full.
    pub home_coin_recovery_time: Option<u64>,
    /// Parametric transformer cooldown summary.
    pub transformer: Option<DailyNoteTransformer>,
    /// Optional version-activity progress for `砺行修远`.
    pub lixing: Option<DailyNoteLixing>,
    /// Unix seconds when the snapshot was fetched.
    pub fetched_at: u64,
}

/// Aggregated local storage metrics and snapshot deltas for one game UID.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UidOverviewMetrics {
    /// Total saved inventory snapshots for this UID.
    pub snapshot_count: usize,
    /// Source label of the newest inventory snapshot, if any.
    pub latest_snapshot_source: Option<String>,
    /// Capture timestamp string of the newest inventory snapshot, if any.
    pub latest_snapshot_at: Option<String>,
    /// Latest Primogem quantity from the newest material-covering snapshot.
    pub primogem: Option<u32>,
    /// Change in Primogem compared with the previous material-covering snapshot.
    pub primogem_delta: Option<i64>,
    /// Latest Mora quantity from the newest material-covering snapshot.
    pub mora: Option<u32>,
    /// Change in Mora compared with the previous material-covering snapshot.
    pub mora_delta: Option<i64>,
    /// Total saved wish records for this UID.
    pub wish_count: usize,
    /// Owned character count from the local captured roster, if saved.
    pub local_character_count: Option<usize>,
    /// Weapon count from the newest weapon-covering snapshot.
    pub weapon_count: Option<usize>,
    /// Change in weapon count compared with the previous weapon-covering snapshot.
    pub weapon_delta: Option<i64>,
    /// Artifact count from the newest artifact-covering snapshot.
    pub artifact_total: Option<usize>,
    /// Change in total artifact count compared with the previous artifact-covering snapshot.
    pub artifact_delta: Option<i64>,
    /// Four-star artifact count from the newest artifact-covering snapshot.
    pub artifact_four_star: Option<usize>,
    /// Three-star artifact count from the newest artifact-covering snapshot.
    pub artifact_three_star: Option<usize>,
    /// Change in four-star artifact count compared with the previous snapshot.
    pub artifact_four_delta: Option<i64>,
    /// Change in three-star artifact count compared with the previous snapshot.
    pub artifact_three_delta: Option<i64>,
    /// Completed local achievement count for this UID.
    pub local_achievement_count: usize,
}
