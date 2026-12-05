//! Genshin game sign-in for the locally authorized character.
//!
//! Game sign-in is independent from community sign-in: it targets the verified
//! Sky Island game UID, persists one record per Beijing date, and never requests
//! or caches remote reward icons.
use crate::{
    community_sign_in::{AuthGuard, Completion, Failure},
    launcher::MiyoushePort,
    local_db::{CommunityGrant, GrantScope, LocalDb},
    profile::{Profile, VerifiedAccount},
};
use nsh_core::prelude::*;
use std::{
    cell::Cell,
    collections::BTreeMap,
    fmt,
    future::Future,
    pin::Pin,
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

/// Versioned SQLite schema for game sign-in settings and daily records.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS game_sign_in_settings (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    auto_enabled INTEGER NOT NULL DEFAULT 1 CHECK (auto_enabled IN (0, 1))
);
INSERT OR IGNORE INTO game_sign_in_settings (singleton, auto_enabled) VALUES (1, 1);
CREATE TABLE IF NOT EXISTS game_sign_in_records (
    account_id TEXT NOT NULL,
    uid TEXT NOT NULL,
    beijing_day INTEGER NOT NULL,
    status TEXT NOT NULL,
    reward_name TEXT,
    reward_count INTEGER,
    month_signed_days INTEGER,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, uid, beijing_day)
);
";

/// Number of Beijing dates shown for each authorized character.
const HISTORY_DAYS: u64 = 7;

/// Message used by adapters that do not implement game sign-in.
pub(crate) const UNSUPPORTED: &str = "本期仅支持 Windows 游戏签到";

/// Request passed across [`MiyoushePort::game_sign_in`] with loaded credentials and revision guard.
pub struct GameSignInRequest {
    /// Verified account whose game character is being checked or signed in.
    pub account: VerifiedAccount,
    /// Decrypted web credentials and device identifier loaded from [`LocalDb`].
    pub grant: CommunityGrant,
    /// Expected Beijing calendar day as days since the Unix epoch.
    pub day: u64,
    /// Revision check run before HTTP submission.
    pub auth_guard: AuthGuard,
}

impl fmt::Debug for GameSignInRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GameSignInRequest")
            .field("account", &self.account)
            .field("grant", &self.grant)
            .field("day", &self.day)
            .field("auth_guard", &"[guard]")
            .finish()
    }
}

/// Describes the confirmed game sign-in and the day's reward.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameSignInResult {
    /// Indicates how the day's game sign-in completed.
    pub completion: Completion,
    /// Contains the reward name parsed from the activity definition.
    pub reward_name: Option<String>,
    /// Contains the reward amount parsed from the activity definition.
    pub reward_count: Option<u64>,
    /// Contains the number of days already signed in the current month.
    pub month_signed_days: Option<u32>,
}

/// Represents a game sign-in check at the application boundary.
pub type Operation = Pin<Box<dyn Future<Output = Result<GameSignInResult, Failure>>>>;

/// Persisted outcome for one Beijing date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameSignInStatus {
    /// The launcher submitted today's game sign-in.
    Signed,
    /// The service reported that today was already signed in.
    AlreadySigned,
    /// The check or submission failed.
    Failed,
}

impl GameSignInStatus {
    pub(crate) const fn as_db(self) -> &'static str {
        match self {
            Self::Signed => "signed",
            Self::AlreadySigned => "already_signed",
            Self::Failed => "failed",
        }
    }

    pub(crate) fn from_db(text: &str) -> Option<Self> {
        match text {
            "signed" => Some(Self::Signed),
            "already_signed" => Some(Self::AlreadySigned),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }

    const fn is_complete(self) -> bool {
        matches!(self, Self::Signed | Self::AlreadySigned)
    }

    const fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Signed => ("今日签到成功", "签到成功"),
            Self::AlreadySigned => ("今日已签到", "已签到"),
            Self::Failed => ("今日签到失败", "签到失败"),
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

impl GameSignInRecord {
    fn from_result(day: u64, result: &GameSignInResult, updated_at: u64) -> Self {
        let status = match result.completion {
            Completion::Signed => GameSignInStatus::Signed,
            Completion::AlreadySigned => GameSignInStatus::AlreadySigned,
        };
        Self {
            day,
            status,
            reward_name: result.reward_name.clone(),
            reward_count: result.reward_count,
            month_signed_days: result.month_signed_days,
            updated_at,
        }
    }

    const fn failed(day: u64, updated_at: u64) -> Self {
        Self {
            day,
            status: GameSignInStatus::Failed,
            reward_name: None,
            reward_count: None,
            month_signed_days: None,
            updated_at,
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct GameSignInBoard {
    account: Option<VerifiedAccount>,
    day: u64,
    records: BTreeMap<u64, GameSignInRecord>,
    running: bool,
    error: Option<Failure>,
    generation: u64,
}

impl GameSignInBoard {
    fn today(&self) -> Option<&GameSignInRecord> {
        self.records.get(&self.day)
    }

    fn status_label(&self) -> String {
        match self.today() {
            Some(record) if record.status == GameSignInStatus::Failed => {
                failure_status_label(self.error.as_ref()).into()
            }
            Some(record) => record.status.labels().0.into(),
            None if self.running => "今日检查中".into(),
            None => "今日待签到".into(),
        }
    }

    fn month_label(&self) -> String {
        self.today()
            .and_then(|record| record.month_signed_days)
            .map_or_else(
                || "本月累计：—".into(),
                |days| format!("本月已签 {days} 天"),
            )
    }

    fn reward_label(&self) -> String {
        match self.today() {
            Some(record) => format!("今日奖励：{}", reward_text(record)),
            None => "今日奖励：待签到后确认".into(),
        }
    }

    fn rows(&self) -> Vec<String> {
        (0..HISTORY_DAYS)
            .filter_map(|offset| {
                let day = self.day.checked_sub(offset)?;
                let date = i32::try_from(day)
                    .ok()
                    .and_then(chrono::NaiveDate::from_epoch_days)?;
                let suffix = if offset == 0 { "（今日）" } else { "" };
                let record = self.records.get(&day);
                let status = record.map_or_else(
                    || {
                        if offset == 0 && self.running {
                            "检查中"
                        } else {
                            "未检查"
                        }
                    },
                    |record| record.status.labels().1,
                );
                let reward = record.map_or_else(|| "—".into(), reward_text);
                let month = record
                    .and_then(|record| record.month_signed_days)
                    .map_or_else(|| "—".into(), |days| format!("本月 {days} 天"));
                Some(format!("{date}{suffix} · {status} · {reward} · {month}"))
            })
            .collect()
    }
}

fn reward_text(record: &GameSignInRecord) -> String {
    match (&record.reward_name, record.reward_count) {
        (Some(name), Some(count)) => format!("{name} × {count}"),
        (Some(name), None) => name.clone(),
        _ => "—".into(),
    }
}

fn failure_status_label(failure: Option<&Failure>) -> &'static str {
    match failure {
        Some(Failure::Timeout) => "今日签到失败（网络超时）",
        Some(Failure::Authorization) => "今日签到失败（授权不可用）",
        Some(Failure::Verification) => "今日签到失败（需要人工验证）",
        Some(Failure::Other(_)) | None => "今日签到失败",
    }
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn load_records(
    db: &Result<LocalDb, String>,
    account: &VerifiedAccount,
    day: u64,
) -> BTreeMap<u64, GameSignInRecord> {
    let first = day.saturating_sub(HISTORY_DAYS - 1);
    let Ok(local_db) = db.as_ref() else {
        return BTreeMap::new();
    };
    local_db
        .game_sign_in_records(account, first, day)
        .unwrap_or_default()
        .into_iter()
        .map(|record| (record.day, record))
        .collect()
}

fn auto_enabled(db: &Result<LocalDb, String>) -> bool {
    db.as_ref()
        .ok()
        .and_then(|db| db.game_sign_in_enabled().ok())
        .unwrap_or(true)
}

fn needs_check(records: &BTreeMap<u64, GameSignInRecord>, day: u64) -> bool {
    !records
        .get(&day)
        .is_some_and(|record| record.status.is_complete())
}

pub(crate) fn section(
    db: Result<LocalDb, String>,
    miyoushe: &Rc<dyn MiyoushePort>,
    profile: Signal<Profile>,
) -> impl IntoElement {
    let account = computed(move || profile.get().account);
    let supported = miyoushe.community_clock().is_some();
    let board = signal(GameSignInBoard::default());
    let check_generation = Rc::new(Cell::new(0_u64));
    let watch_remote = Rc::clone(miyoushe);
    effect(move || {
        let Some(account) = account.get() else {
            board.set(GameSignInBoard::default());
            return;
        };
        let Some(clock) = watch_remote.community_clock() else {
            board.set(GameSignInBoard::default());
            return;
        };
        let in_flight = board.with_untracked(|board| {
            board.running
                && board.day == clock.day
                && board.account.as_ref().is_some_and(|current| {
                    current.account_id == account.account_id && current.uid == account.uid
                })
        });
        if in_flight {
            return;
        }
        let records = load_records(&db, &account, clock.day);
        let running = auto_enabled(&db) && needs_check(&records, clock.day);
        let generation = check_generation.get().wrapping_add(1);
        check_generation.set(generation);
        board.set(GameSignInBoard {
            account: Some(account.clone()),
            day: clock.day,
            records,
            running,
            error: None,
            generation,
        });
        if running {
            spawn(check_today(
                db.clone(),
                watch_remote.clone(),
                account,
                clock.day,
                generation,
                board,
            ));
        }
    });
    let visible = move || supported && account.get().is_some();
    when(visible, move || {
        view()
            .test_id("game-sign-in-section")
            .gap_2()
            .child(
                text("原神游戏签到")
                    .text_size(px(20.0))
                    .font_weight(FontWeight::BOLD),
            )
            .child(
                text(move || board.with(GameSignInBoard::status_label))
                    .test_id("game-sign-in-status")
                    .text_size(px(16.0)),
            )
            .child(text(move || board.with(GameSignInBoard::month_label)))
            .child(text(move || {
                account.with(|account| {
                    account.as_ref().map_or_else(String::new, |account| {
                        format!("目标角色：UID {} · 天空岛（国服官服）", account.uid)
                    })
                })
            }))
            .child(text(move || board.with(GameSignInBoard::reward_label)))
            .child(text(
                "与社区签到独立执行；签到记录保存于本机，重启后保留近 7 个北京日期记录。",
            ))
            .child(
                text("北京日期（UTC+08:00） · 签到状态 · 当日奖励 · 本月累计")
                    .text_size(px(13.0))
                    .font_weight(FontWeight::BOLD),
            )
            .child(
                view()
                    .test_id("game-sign-in-history")
                    .gap_1()
                    .child(dynamic(move || {
                        board.with(|board| {
                            board
                                .rows()
                                .into_iter()
                                .map(|row| text(row).into_element())
                                .collect::<Vec<_>>()
                        })
                    })),
            )
    })
}

async fn check_today(
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    account: VerifiedAccount,
    day: u64,
    generation: u64,
    board: Signal<GameSignInBoard>,
) {
    let result = match build_request(&db, &account, day) {
        Ok(request) => miyoushe.game_sign_in(request).await,
        Err(error) => Err(error),
    };
    if !is_current_check(board, &account, day, generation) {
        return;
    }
    let updated_at = unix_seconds();
    let record = match &result {
        Ok(result) => GameSignInRecord::from_result(day, result, updated_at),
        Err(_) => GameSignInRecord::failed(day, updated_at),
    };
    if let Ok(local_db) = db.as_ref() {
        let _ = local_db.save_game_sign_in_record(&account, &record);
    }
    board.update(|board| {
        if board.generation == generation {
            board.records.insert(day, record);
            board.running = false;
            board.error = result.err();
        }
    });
}

fn is_current_check(
    board: Signal<GameSignInBoard>,
    account: &VerifiedAccount,
    day: u64,
    generation: u64,
) -> bool {
    board.with_untracked(|board| {
        board.generation == generation
            && board.day == day
            && board.account.as_ref().is_some_and(|current| {
                current.account_id == account.account_id && current.uid == account.uid
            })
    })
}

fn build_request(
    db: &Result<LocalDb, String>,
    account: &VerifiedAccount,
    day: u64,
) -> Result<GameSignInRequest, Failure> {
    let local_db = db.as_ref().map_err(|error| Failure::Other(error.clone()))?;
    let device_grant = local_db
        .grant(GrantScope::VerifiedWeb(account))
        .map_err(Failure::Other)?;
    let Some(authorization) = device_grant.authorization else {
        return Err(Failure::Authorization);
    };
    let check_db = local_db.clone();
    let expected = account.clone();
    Ok(GameSignInRequest {
        account: account.clone(),
        grant: CommunityGrant {
            web_cookie: authorization.cookie_header,
            community_cookie: None,
            device_id: device_grant.device_id,
        },
        day,
        auth_guard: AuthGuard::new(move || check_db.is_current_authorization(&expected)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beijing_epoch_day(year: i32, month: u32, day: u32) -> u64 {
        let epoch = chrono::NaiveDate::from_ymd_opt(1970, 1, 1).unwrap_or_default();
        let date = chrono::NaiveDate::from_ymd_opt(year, month, day).unwrap_or(epoch);
        u64::try_from(date.signed_duration_since(epoch).num_days()).unwrap_or_default()
    }

    fn record(day: u64, status: GameSignInStatus) -> GameSignInRecord {
        GameSignInRecord {
            day,
            status,
            reward_name: Some("原石".into()),
            reward_count: Some(20),
            month_signed_days: Some(12),
            updated_at: 0,
        }
    }

    #[test]
    fn lists_seven_beijing_rows_and_marks_unchecked_dates() {
        let mut board = GameSignInBoard {
            day: beijing_epoch_day(2026, 12, 3),
            ..GameSignInBoard::default()
        };
        board.records.insert(
            board.day,
            record(board.day, GameSignInStatus::AlreadySigned),
        );

        assert_eq!(
            board.rows(),
            vec![
                "2026-12-03（今日） · 已签到 · 原石 × 20 · 本月 12 天",
                "2026-12-02 · 未检查 · — · —",
                "2026-12-01 · 未检查 · — · —",
                "2026-11-30 · 未检查 · — · —",
                "2026-11-29 · 未检查 · — · —",
                "2026-11-28 · 未检查 · — · —",
                "2026-11-27 · 未检查 · — · —",
            ]
        );
        assert_eq!(board.status_label(), "今日已签到");
        assert_eq!(board.month_label(), "本月已签 12 天");
        assert_eq!(board.reward_label(), "今日奖励：原石 × 20");
    }

    #[test]
    fn keeps_failed_and_successful_results_distinct() {
        let mut board = GameSignInBoard {
            day: beijing_epoch_day(2026, 12, 3),
            ..GameSignInBoard::default()
        };
        board
            .records
            .insert(board.day, GameSignInRecord::failed(board.day, 0));
        assert_eq!(board.status_label(), "今日签到失败");
        assert_eq!(board.month_label(), "本月累计：—");
        assert_eq!(board.reward_label(), "今日奖励：—");

        board
            .records
            .insert(board.day, record(board.day, GameSignInStatus::Signed));
        assert_eq!(board.status_label(), "今日签到成功");
        assert!(!needs_check(&board.records, board.day));
    }
}
