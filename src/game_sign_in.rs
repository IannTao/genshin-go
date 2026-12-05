//! Genshin game sign-in for the locally authorized character.
//!
//! Game sign-in is independent from community sign-in: it targets the verified
//! Sky Island game UID, persists one record per Beijing date, and never requests
//! or caches remote reward icons.
use crate::{
    community_sign_in::{AuthGuard, Clock, Completion, Failure},
    launcher::{MiyoushePort, button, toggle_switch},
    local_db::{CommunityGrant, GrantScope, LocalDb},
    profile::{Profile, VerifiedAccount},
};
use nsh_core::element::{AnyElement, Memo, timer};
use nsh_core::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    fmt,
    future::Future,
    pin::Pin,
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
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
    /// The check or submission failed for a retryable reason.
    Failed,
    /// The service requires manual verification for this day.
    Verification,
    /// The shared authorization is no longer accepted.
    Authorization,
}

impl GameSignInStatus {
    pub(crate) const fn as_db(self) -> &'static str {
        match self {
            Self::Signed => "signed",
            Self::AlreadySigned => "already_signed",
            Self::Failed => "failed",
            Self::Verification => "verification",
            Self::Authorization => "authorization",
        }
    }

    pub(crate) fn from_db(text: &str) -> Option<Self> {
        match text {
            "signed" => Some(Self::Signed),
            "already_signed" => Some(Self::AlreadySigned),
            "failed" => Some(Self::Failed),
            "verification" => Some(Self::Verification),
            "authorization" => Some(Self::Authorization),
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
        Self::without_reward(day, GameSignInStatus::Failed, updated_at)
    }

    const fn blocked(day: u64, status: GameSignInStatus, updated_at: u64) -> Self {
        Self::without_reward(day, status, updated_at)
    }

    const fn without_reward(day: u64, status: GameSignInStatus, updated_at: u64) -> Self {
        Self {
            day,
            status,
            reward_name: None,
            reward_count: None,
            month_signed_days: None,
            updated_at,
        }
    }
}

/// One action offered below the game sign-in status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    /// No action is required.
    None,
    /// The user can start one manual sign-in while automatic sign-in is off.
    Manual,
    /// The last check failed or requires verification and can be retried.
    Retry,
    /// The shared authorization must be renewed by scanning again.
    Renew,
}

/// Categorizes why automatic sign-in is paused for the rest of the day.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Blocked {
    /// The service requires manual verification before the next attempt.
    Verification,
    /// The shared authorization must be renewed before the next attempt.
    Authorization,
    /// Any other failure can be retried without changing the authorization.
    Other,
}

impl Blocked {
    const fn of(failure: &Failure) -> Self {
        match failure {
            Failure::Authorization => Self::Authorization,
            Failure::Verification => Self::Verification,
            Failure::Timeout | Failure::Other(_) => Self::Other,
        }
    }

    const fn title(self) -> Option<&'static str> {
        match self {
            Self::Authorization => Some("原神游戏签到（授权已失效）"),
            Self::Verification => Some("原神游戏签到（触发安全验证）"),
            Self::Other => None,
        }
    }

    const fn status(self) -> Option<&'static str> {
        match self {
            Self::Authorization => Some("授权不可用"),
            Self::Verification => Some("需要安全验证"),
            Self::Other => None,
        }
    }

    const fn action(self) -> Action {
        match self {
            Self::Authorization => Action::Renew,
            Self::Verification | Self::Other => Action::Retry,
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct GameSignInBoard {
    session: u64,
    account: Option<VerifiedAccount>,
    day: u64,
    records: BTreeMap<u64, GameSignInRecord>,
    running: bool,
    auto_enabled: bool,
    blocked: Option<Failure>,
    error: Option<Failure>,
    generation: u64,
}

const OFF_HINT: &str = "关闭后启动器不再自动发起游戏签到请求（不影响社区签到），可随时点击「立即游戏签到」手动执行一次。";
const VERIFICATION_HINT: &str = "米游社返回安全验证要求（retcode 1034 / 风险标记），已暂停今日游戏签到自动重试（不影响社区签到）。请在米游社完成验证或签到后点击「重试游戏签到」。启动器不内置验证码网页或打码服务。";

fn authorization_hint(account_id: &str) -> String {
    format!(
        "米游社授权已失效（-100 / HTTP 401），已暂停社区签到与游戏签到自动执行。请点击「重新扫码：{account_id}」续期共享授权。"
    )
}

impl GameSignInBoard {
    fn today(&self) -> Option<&GameSignInRecord> {
        self.records.get(&self.day)
    }

    fn blocked_kind(&self) -> Option<Blocked> {
        self.blocked.as_ref().map(Blocked::of)
    }

    fn title(&self) -> &'static str {
        if let Some(title) = self.blocked_kind().and_then(Blocked::title) {
            return title;
        }
        if self.auto_enabled {
            "原神游戏签到"
        } else {
            "原神游戏签到（自动签到已关闭）"
        }
    }

    const fn auto_label(&self) -> &'static str {
        if self.auto_enabled {
            "已开启"
        } else {
            "已关闭"
        }
    }

    fn needs_renewal(&self) -> bool {
        self.blocked_kind() == Some(Blocked::Authorization)
    }

    fn action(&self) -> Action {
        if self.running {
            return Action::None;
        }
        if let Some(action) = self.blocked_kind().map(Blocked::action) {
            return action;
        }
        if self
            .today()
            .is_some_and(|record| record.status == GameSignInStatus::Failed)
        {
            return Action::Retry;
        }
        if self.auto_enabled {
            Action::None
        } else {
            Action::Manual
        }
    }

    fn status_label(&self) -> String {
        if self.running {
            return "今日检查中".into();
        }
        if let Some(status) = self.blocked_kind().and_then(Blocked::status) {
            return status.into();
        }
        match self.today() {
            Some(record) if record.status == GameSignInStatus::Failed => {
                failure_status_label(self.error.as_ref()).into()
            }
            _ if !self.auto_enabled => "自动签到已关闭".into(),
            Some(record) => record.status.labels().0.into(),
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

    fn complete(&self) -> bool {
        self.today()
            .is_some_and(|record| record.status.is_complete())
    }

    fn card_value(&self) -> String {
        if self.running {
            return "今日检查中".into();
        }
        if let Some(status) = self.blocked_kind().and_then(Blocked::status) {
            return status.into();
        }
        match self.today() {
            Some(record) if record.status.is_complete() => {
                let month = record
                    .month_signed_days
                    .map_or_else(String::new, |days| format!("（本月 {days} 天）"));
                format!(
                    "{} · {}{month}",
                    record.status.labels().1,
                    reward_text(record)
                )
            }
            Some(record) => record.status.labels().1.into(),
            None if !self.auto_enabled => "自动签到已关闭".into(),
            None => "今日待签到".into(),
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

fn restored_block(
    records: &BTreeMap<u64, GameSignInRecord>,
    day: u64,
    renewed: bool,
) -> Option<Failure> {
    let latest = records.values().next_back()?;
    match latest.status {
        GameSignInStatus::Verification if latest.day == day => Some(Failure::Verification),
        GameSignInStatus::Authorization if !renewed => Some(Failure::Authorization),
        _ => None,
    }
}

fn request_button(
    label: &'static str,
    board: Signal<GameSignInBoard>,
    manual: Signal<Option<u64>>,
) -> AnyElement {
    button(label, move || {
        manual.set(Some(board.with_untracked(|board| board.day)));
    })
    .into_element()
}

/// Owns the live game sign-in state shared by the community page and home summary.
#[derive(Clone)]
pub(crate) struct GameSignIn {
    account: Memo<Option<VerifiedAccount>>,
    board: Signal<GameSignInBoard>,
    manual: Signal<Option<u64>>,
    db: Result<LocalDb, String>,
    needs_renewal: Memo<bool>,
    supported: bool,
}

impl GameSignIn {
    /// Starts the shared game sign-in sampler for one launcher process.
    pub(crate) fn new(
        db: Result<LocalDb, String>,
        miyoushe: &Rc<dyn MiyoushePort>,
        profile: Signal<Profile>,
    ) -> Self {
        let account = computed(move || profile.get().account);
        let supported = miyoushe.community_clock().is_some();
        let board = signal(GameSignInBoard::default());
        let manual = signal(None);
        let visible = move || supported && account.get().is_some();
        let needs_renewal =
            computed(move || visible() && board.with(GameSignInBoard::needs_renewal));
        let next_session = Rc::new(Cell::new(0_u64));
        let last_revision = Rc::new(RefCell::new(None::<String>));
        let effect_db = db.clone();
        let watch_remote = Rc::clone(miyoushe);
        effect(move || {
            let Some(account) = account.get() else {
                last_revision.replace(None);
                board.set(GameSignInBoard::default());
                return;
            };
            let Some(clock) = watch_remote.community_clock() else {
                board.set(GameSignInBoard::default());
                return;
            };
            let renewed = last_revision
                .borrow()
                .as_ref()
                .is_some_and(|previous| previous != &account.revision);
            last_revision.replace(Some(account.revision.clone()));
            let session = next_session.get().wrapping_add(1);
            next_session.set(session);
            manual.set(None);
            let records = load_records(&effect_db, &account, clock.day);
            let blocked = restored_block(&records, clock.day, renewed);
            board.set(GameSignInBoard {
                session,
                account: Some(account.clone()),
                day: clock.day,
                records,
                running: false,
                auto_enabled: auto_enabled(&effect_db),
                blocked,
                error: None,
                generation: 0,
            });
            spawn(run(
                effect_db.clone(),
                Rc::clone(&watch_remote),
                account,
                clock,
                session,
                board,
                manual,
            ));
        });
        Self {
            account,
            board,
            manual,
            db,
            needs_renewal,
            supported,
        }
    }

    /// Reports whether game sign-in is available and bound to an account.
    pub(crate) fn visible(&self) -> bool {
        self.supported && self.account.get().is_some()
    }

    /// Reports whether today's game sign-in is complete.
    pub(crate) fn signed(&self) -> bool {
        self.visible() && self.board.with(GameSignInBoard::complete)
    }

    /// Returns the home summary value for the game sign-in row.
    pub(crate) fn card_value(&self) -> String {
        if !self.supported {
            return "本期仅支持 Windows 游戏签到".into();
        }
        if self.account.get().is_none() {
            return "未绑定米哈游账号".into();
        }
        self.board.with(GameSignInBoard::card_value)
    }

    /// Exposes the authorization-renewal flag for the community page header.
    pub(crate) fn needs_renewal(&self) -> Memo<bool> {
        self.needs_renewal
    }

    /// Renders the full game sign-in section for the community page.
    pub(crate) fn section(
        &self,
        renew_button: impl Fn(&str) -> AnyElement + Clone + 'static,
    ) -> impl IntoElement {
        let account = self.account;
        let board = self.board;
        let manual = self.manual;
        let supported = self.supported;
        let toggle_db = self.db.clone();
        let visible = move || supported && account.get().is_some();
        when(visible, move || {
            let toggle_board = board;
            let toggle_db = toggle_db.clone();
            let (switch, _) = toggle_switch(
                "game-sign-in-auto-switch",
                "自动游戏签到",
                move || toggle_board.with(|board| board.auto_enabled),
                move || {
                    let previous = toggle_board.with_untracked(|board| board.auto_enabled);
                    let enabled = !previous;
                    toggle_board.update(|board| board.auto_enabled = enabled);
                    let saved = toggle_db
                        .as_ref()
                        .is_ok_and(|local_db| local_db.set_game_sign_in_enabled(enabled).is_ok());
                    if !saved {
                        toggle_board.update(|board| board.auto_enabled = previous);
                    }
                },
            );
            GameSignInView {
                account,
                board,
                manual,
                switch,
            }
            .render(renew_button.clone())
        })
    }
}

struct GameSignInView {
    account: Memo<Option<VerifiedAccount>>,
    board: Signal<GameSignInBoard>,
    manual: Signal<Option<u64>>,
    switch: View,
}

impl GameSignInView {
    fn render(
        self,
        renew_button: impl Fn(&str) -> AnyElement + Clone + 'static,
    ) -> impl IntoElement {
        let Self {
            account,
            board,
            manual,
            switch,
        } = self;
        let action_renew = renew_button.clone();
        view()
        .test_id("game-sign-in-section")
        .gap_2()
        .child(
            text(move || board.with(GameSignInBoard::title))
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
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(text("自动游戏签到"))
                .child(switch)
                .child(text(move || board.with(GameSignInBoard::auto_label))),
        )
        .child(dynamic(move || match board.with(GameSignInBoard::action) {
            Action::Manual => Some(request_button("立即游戏签到", board, manual)),
            Action::Retry => Some(request_button("重试游戏签到", board, manual)),
            Action::Renew => account
                .get()
                .map(|saved| action_renew(&saved.account_id)),
            Action::None => None,
        }))
        .child(dynamic(move || {
            let blocked = board.with(|board| board.blocked.clone());
            match blocked {
                Some(Failure::Verification) => Some(text(VERIFICATION_HINT).into_element()),
                Some(Failure::Authorization) => account
                    .get()
                    .map(|saved| text(authorization_hint(&saved.account_id)).into_element()),
                _ if board.with(|board| !board.auto_enabled) => {
                    Some(text(OFF_HINT).into_element())
                }
                _ => None,
            }
        }))
        .child(text(
            "与社区签到独立执行；签到记录保存于本机 SQLite，重启后保留近 7 个北京日期记录。不支持漏签补签，不加载远程奖励图标。",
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
    }
}

async fn run(
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    account: VerifiedAccount,
    mut previous: Clock,
    session: u64,
    board: Signal<GameSignInBoard>,
    manual: Signal<Option<u64>>,
) {
    loop {
        timer(Duration::from_secs(1)).await;
        if !is_current_session(board, session) {
            return;
        }
        let Some(now) = miyoushe.community_clock() else {
            return;
        };
        let new_day = now.day != previous.day;
        let resumed = now.suspended.saturating_sub(previous.suspended) >= Duration::from_secs(1);
        previous = now;
        if new_day {
            let records = load_records(&db, &account, now.day);
            let keep_authorization =
                board.with_untracked(|board| board.blocked_kind() == Some(Blocked::Authorization));
            board.update(|board| {
                board.day = now.day;
                board.records = records;
                board.running = false;
                board.error = None;
                board.generation = board.generation.wrapping_add(1);
                if !keep_authorization {
                    board.blocked = None;
                }
            });
        } else if resumed {
            board.update(|board| {
                if board.blocked.as_ref().is_some_and(|failure| {
                    !matches!(failure, Failure::Authorization | Failure::Verification)
                }) {
                    board.blocked = None;
                }
            });
        }
        let requested = manual.get_untracked();
        manual.set(None);
        let manual_request = requested == Some(now.day);
        if manual_request {
            board.update(|board| {
                board.blocked = None;
                board.error = None;
            });
        }
        let should_check = board.with_untracked(|board| {
            if board.running || board.day != now.day {
                return false;
            }
            manual_request
                || (board.auto_enabled
                    && board.blocked.is_none()
                    && needs_check(&board.records, now.day))
        });
        if should_check {
            check_today(
                db.clone(),
                Rc::clone(&miyoushe),
                account.clone(),
                now.day,
                session,
                board,
                !manual_request,
            )
            .await;
        }
    }
}

async fn check_today(
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    account: VerifiedAccount,
    day: u64,
    session: u64,
    board: Signal<GameSignInBoard>,
    automatic: bool,
) {
    board.update(|board| {
        if board.session == session && board.day == day {
            board.generation = board.generation.wrapping_add(1);
            board.running = true;
        }
    });
    let generation = board.with_untracked(|board| board.generation);
    let Some(result) = attempt(&db, miyoushe.as_ref(), &account, day, board, automatic).await
    else {
        board.update(|board| {
            if board.session == session && board.day == day {
                board.running = false;
            }
        });
        return;
    };
    if !is_current_check(board, &account, day, session, generation) {
        return;
    }
    let updated_at = unix_seconds();
    let record = match &result {
        Ok(result) => GameSignInRecord::from_result(day, result, updated_at),
        Err(Failure::Verification) => {
            GameSignInRecord::blocked(day, GameSignInStatus::Verification, updated_at)
        }
        Err(Failure::Authorization) => {
            GameSignInRecord::blocked(day, GameSignInStatus::Authorization, updated_at)
        }
        Err(_) => GameSignInRecord::failed(day, updated_at),
    };
    if let Ok(local_db) = db.as_ref() {
        let _ = local_db.save_game_sign_in_record(&account, &record);
    }
    board.update(|board| {
        if board.session == session && board.generation == generation && board.day == day {
            board.records.insert(day, record);
            board.running = false;
            match result {
                Ok(_) => {
                    board.blocked = None;
                    board.error = None;
                }
                Err(failure) => {
                    board.blocked = Some(failure.clone());
                    board.error = Some(failure);
                }
            }
        }
    });
}

async fn attempt(
    db: &Result<LocalDb, String>,
    miyoushe: &dyn MiyoushePort,
    account: &VerifiedAccount,
    day: u64,
    board: Signal<GameSignInBoard>,
    automatic: bool,
) -> Option<Result<GameSignInResult, Failure>> {
    for delay in [1, 2] {
        let result = run_once(db, miyoushe, account, day).await;
        if result != Err(Failure::Timeout)
            || (automatic && !board.with_untracked(|board| board.auto_enabled))
        {
            return Some(result);
        }
        timer(Duration::from_secs(delay)).await;
        if automatic && !board.with_untracked(|board| board.auto_enabled) {
            return Some(result);
        }
        if miyoushe.community_clock()?.day != day {
            return None;
        }
    }
    Some(run_once(db, miyoushe, account, day).await)
}

async fn run_once(
    db: &Result<LocalDb, String>,
    miyoushe: &dyn MiyoushePort,
    account: &VerifiedAccount,
    day: u64,
) -> Result<GameSignInResult, Failure> {
    match build_request(db, account, day) {
        Ok(request) => miyoushe.game_sign_in(request).await,
        Err(error) => Err(error),
    }
}

fn is_current_session(board: Signal<GameSignInBoard>, session: u64) -> bool {
    board.with_untracked(|board| board.session == session)
}

fn is_current_check(
    board: Signal<GameSignInBoard>,
    account: &VerifiedAccount,
    day: u64,
    session: u64,
    generation: u64,
) -> bool {
    board.with_untracked(|board| {
        board.session == session
            && board.generation == generation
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
            auto_enabled: true,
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
            auto_enabled: true,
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

    #[test]
    fn restores_verification_for_today_and_authorization_across_days() {
        let day = beijing_epoch_day(2026, 12, 3);
        let mut records = BTreeMap::new();
        records.insert(day, record(day, GameSignInStatus::Verification));
        assert_eq!(
            restored_block(&records, day, false),
            Some(Failure::Verification)
        );
        assert_eq!(restored_block(&records, day + 1, false), None);

        records.insert(day, record(day, GameSignInStatus::Authorization));
        assert_eq!(
            restored_block(&records, day + 1, false),
            Some(Failure::Authorization)
        );
        assert_eq!(restored_block(&records, day + 1, true), None);

        records.insert(day, record(day, GameSignInStatus::Failed));
        assert_eq!(restored_block(&records, day + 1, false), None);
    }

    #[test]
    fn persisted_statuses_round_trip_through_their_database_text() {
        for status in [
            GameSignInStatus::Signed,
            GameSignInStatus::AlreadySigned,
            GameSignInStatus::Failed,
            GameSignInStatus::Verification,
            GameSignInStatus::Authorization,
        ] {
            assert_eq!(GameSignInStatus::from_db(status.as_db()), Some(status));
        }
        assert_eq!(GameSignInStatus::from_db("unknown"), None);
    }

    #[test]
    fn labels_closed_verification_and_authorization_states() {
        let mut board = GameSignInBoard {
            day: beijing_epoch_day(2026, 12, 3),
            ..GameSignInBoard::default()
        };
        assert_eq!(board.title(), "原神游戏签到（自动签到已关闭）");
        assert_eq!(board.status_label(), "自动签到已关闭");
        assert_eq!(board.action(), Action::Manual);

        board.auto_enabled = true;
        board.blocked = Some(Failure::Verification);
        assert_eq!(board.title(), "原神游戏签到（触发安全验证）");
        assert_eq!(board.status_label(), "需要安全验证");
        assert_eq!(board.action(), Action::Retry);

        board.blocked = Some(Failure::Authorization);
        assert_eq!(board.title(), "原神游戏签到（授权已失效）");
        assert_eq!(board.status_label(), "授权不可用");
        assert_eq!(board.action(), Action::Renew);
        assert!(board.needs_renewal());
    }
}
