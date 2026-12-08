//! Domain values shared by the storage, service, and UI layers.
//!
//! These types are intentionally free of any UI dependency so that other
//! platform entry points can reuse them.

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
