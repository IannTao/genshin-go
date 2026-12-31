//! Genshin game sign-in for the locally authorized character.
//!
//! Game sign-in is independent from community sign-in: it targets the verified
//! Sky Island game UID, persists one record per Beijing date, and never requests
//! or caches remote reward icons.
use crate::{
    error_text::{Notice, danger},
    launcher::MiyoushePort,
    profile::{Profile, VerifiedAccount},
    sign_in::{
        AuthGuard, Clock, Completion, Failure,
        scheduler::{
            CheckPlan, DriverFuture, SchedulerTrigger, SignInDriver, TickTransition, run_sign_in,
        },
    },
};
use genshin_go_core::local_db::{CommunityGrant, GrantScope, LocalDb};
use nsh_core::element::{Memo, timer};
use nsh_core::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub use genshin_go_core::miyoushe::game_sign_in::{GameSignInRequest, GameSignInResult, Operation};
pub use genshin_go_core::model::{GameSignInRecord, GameSignInStatus, UNSUPPORTED};
pub use genshin_go_core::schema::GAME_SIGN_IN as SCHEMA;

/// Number of Beijing dates shown for each authorized character.
const HISTORY_DAYS: u64 = 7;

fn record_from_result(day: u64, result: &GameSignInResult, updated_at: u64) -> GameSignInRecord {
    let status = match result.completion {
        Completion::Signed => GameSignInStatus::Signed,
        Completion::AlreadySigned => GameSignInStatus::AlreadySigned,
    };
    GameSignInRecord {
        day,
        status,
        reward_name: result.reward_name.clone(),
        reward_count: result.reward_count,
        month_signed_days: result.month_signed_days,
        updated_at,
    }
}

const fn record_failed(day: u64, updated_at: u64) -> GameSignInRecord {
    record_without_reward(day, GameSignInStatus::Failed, updated_at)
}

const fn record_blocked(day: u64, status: GameSignInStatus, updated_at: u64) -> GameSignInRecord {
    record_without_reward(day, status, updated_at)
}

const fn record_without_reward(
    day: u64,
    status: GameSignInStatus,
    updated_at: u64,
) -> GameSignInRecord {
    GameSignInRecord {
        day,
        status,
        reward_name: None,
        reward_count: None,
        month_signed_days: None,
        updated_at,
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
            Failure::Authorization(_) => Self::Authorization,
            Failure::Verification(_) => Self::Verification,
            Failure::Timeout | Failure::Other(_) => Self::Other,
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
    save_error: Option<Notice>,
}

const OFF_HINT: &str = "自动游戏签到已关闭，可手动签到。";
const VERIFICATION_HINT: &str = "需在米游社完成安全验证后重试。";

const AUTHORIZATION_HINT: &str = "米游社授权已失效，请重新扫码续期。";
#[cfg(test)]
const GAME_SIGN_IN_TITLE: &str = "游戏签到";

impl GameSignInBoard {
    fn today(&self) -> Option<&GameSignInRecord> {
        self.records.get(&self.day)
    }

    fn blocked_kind(&self) -> Option<Blocked> {
        self.blocked.as_ref().map(Blocked::of)
    }

    fn auto_label(&self) -> &'static str {
        if matches!(self.blocked_kind(), Some(Blocked::Authorization)) {
            "已暂停"
        } else if self.auto_enabled {
            "已开启"
        } else {
            "已关闭"
        }
    }

    fn auto_switch_on(&self) -> bool {
        self.auto_enabled && !matches!(self.blocked_kind(), Some(Blocked::Authorization))
    }

    fn auto_switch_enabled(&self) -> bool {
        !matches!(self.blocked_kind(), Some(Blocked::Authorization))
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

    fn days(&self) -> Vec<GameDayState> {
        (0..HISTORY_DAYS)
            .filter_map(|offset| {
                let day = self.day.checked_sub(offset)?;
                let date = i32::try_from(day)
                    .ok()
                    .and_then(chrono::NaiveDate::from_epoch_days)?;
                let record = self.records.get(&day);
                let (status, reward, month, state) = record.map_or_else(
                    || {
                        if offset == 0 && self.running {
                            (
                                "检查中".to_owned(),
                                "—".to_owned(),
                                "—".to_owned(),
                                "pending",
                            )
                        } else {
                            (
                                "未检查".to_owned(),
                                "—".to_owned(),
                                "—".to_owned(),
                                "unchecked",
                            )
                        }
                    },
                    |record| {
                        let state = if record.status.is_complete() {
                            "complete"
                        } else {
                            "failed"
                        };
                        (
                            record.status.labels().1.to_owned(),
                            reward_text(record),
                            record
                                .month_signed_days
                                .map_or_else(|| "—".into(), |days| format!("本月 {days} 天")),
                            state,
                        )
                    },
                );
                Some(GameDayState {
                    date: date.to_string(),
                    status,
                    reward,
                    month,
                    today: offset == 0,
                    state,
                })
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
        Some(Failure::Authorization(_)) => "今日签到失败（授权不可用）",
        Some(Failure::Verification(_)) => "今日签到失败（需要人工验证）",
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
        GameSignInStatus::Verification if latest.day == day => Some(Failure::verification()),
        GameSignInStatus::Authorization if !renewed => Some(Failure::authorization()),
        _ => None,
    }
}

/// One structured row of the game sign-in seven-day history.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct GameDayState {
    pub(crate) date: String,
    pub(crate) status: String,
    pub(crate) reward: String,
    pub(crate) month: String,
    pub(crate) today: bool,
    pub(crate) state: &'static str,
}

/// Plain read model for the game sign-in card and seven-day record list.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct GameCardState {
    pub(crate) visible: bool,
    pub(crate) status_label: String,
    pub(crate) status_tone: &'static str,
    pub(crate) save_error: Option<Notice>,
    pub(crate) character_uid: String,
    pub(crate) month_value: String,
    pub(crate) reward_value: String,
    pub(crate) auto_switch_on: bool,
    pub(crate) auto_switch_enabled: bool,
    pub(crate) auto_label: String,
    pub(crate) action_label: Option<String>,
    pub(crate) hint: Option<String>,
    pub(crate) days: Vec<GameDayState>,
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
        let account = computed(move || {
            let profile = profile.get();
            let account = profile.account?;
            profile
                .uids
                .iter()
                .any(|uid| uid == &account.uid)
                .then_some(account)
        });
        let supported = miyoushe.sign_in_clock().is_some();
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
            let Some(clock) = watch_remote.sign_in_clock() else {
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
                save_error: None,
            });
            spawn(run(
                effect_db.clone(),
                Rc::clone(&watch_remote),
                account,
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

    /// Reports whether today's game sign-in failed or is blocked by authorization/verification.
    pub(crate) fn failed(&self) -> bool {
        self.visible()
            && self.board.with(|board| {
                board.blocked.is_some()
                    || board.error.is_some()
                    || board
                        .today()
                        .is_some_and(|record| record.status == GameSignInStatus::Failed)
            })
    }

    /// Returns the home summary value for the game sign-in row.
    pub(crate) fn card_value(&self) -> String {
        if !self.supported {
            return "当前仅支持 Windows 游戏签到".into();
        }
        if self.account.get().is_none() {
            return "未绑定米哈游账号".into();
        }
        self.board.with(GameSignInBoard::card_value)
    }

    /// Returns the one-click manual sign-in or retry label offered on Home.
    pub(crate) fn action_label(&self) -> Option<String> {
        if !self.visible() {
            return None;
        }
        match self.board.with(GameSignInBoard::action) {
            Action::Manual => Some("立即游戏签到".into()),
            Action::Retry => Some("重试游戏签到".into()),
            Action::None | Action::Renew => None,
        }
    }

    /// Exposes the authorization-renewal flag for the community page header.
    pub(crate) fn needs_renewal(&self) -> Memo<bool> {
        self.needs_renewal
    }

    /// Captures the current game sign-in card and history state for TSX.
    pub(crate) fn card_state(&self) -> GameCardState {
        let Some(account) = self.account.get() else {
            return GameCardState::default();
        };
        if !self.supported {
            return GameCardState::default();
        }
        let board = self.board.get();
        let status_tone = if board.blocked_kind().is_some() {
            "warning"
        } else if board
            .today()
            .is_some_and(|record| record.status == GameSignInStatus::Failed)
        {
            "danger"
        } else if board.complete() {
            "accent"
        } else {
            "neutral"
        };
        let action_label = match board.action() {
            Action::Manual => Some("立即游戏签到".to_owned()),
            Action::Retry => Some("重试游戏签到".to_owned()),
            Action::Renew | Action::None => None,
        };
        let hint = match board.blocked.clone() {
            Some(Failure::Verification(_)) => Some(VERIFICATION_HINT.to_owned()),
            Some(Failure::Authorization(_)) => Some(AUTHORIZATION_HINT.to_owned()),
            _ if !board.auto_enabled => Some(OFF_HINT.to_owned()),
            _ => None,
        };
        GameCardState {
            visible: true,
            status_label: board.status_label(),
            status_tone,
            save_error: board.save_error.clone(),
            character_uid: account.uid,
            month_value: board
                .month_label()
                .trim_start_matches("本月累计：")
                .to_owned(),
            reward_value: board
                .reward_label()
                .trim_start_matches("今日奖励：")
                .to_owned(),
            auto_switch_on: board.auto_switch_on(),
            auto_switch_enabled: board.auto_switch_enabled(),
            auto_label: board.auto_label().to_owned(),
            action_label,
            hint,
            days: board.days(),
        }
    }

    /// Toggles the persisted automatic game sign-in switch.
    pub(crate) fn toggle_auto_enabled(&self) {
        if !self
            .board
            .with_untracked(GameSignInBoard::auto_switch_enabled)
        {
            return;
        }
        let previous = self.board.with_untracked(|board| board.auto_enabled);
        let enabled = !previous;
        self.board.update(|board| board.auto_enabled = enabled);
        let saved = self
            .db
            .as_ref()
            .is_ok_and(|db| db.set_game_sign_in_enabled(enabled).is_ok());
        if saved {
            self.board.update(|board| board.save_error = None);
        } else {
            self.board.update(|board| {
                board.auto_enabled = previous;
                board.save_error = Some(Notice::danger(
                    "自动游戏签到开关未能保存到本机，请稍后重试。",
                ));
            });
        }
    }

    /// Starts one manual game sign-in or retry request for the current day.
    pub(crate) fn request_manual(&self) {
        let day = self.board.with_untracked(|board| board.day);
        self.board.update(|board| {
            board.running = true;
            board.error = None;
        });
        self.manual.set(Some(day));
    }
}

struct GameSignInDriver {
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    account: VerifiedAccount,
    session: u64,
    board: Signal<GameSignInBoard>,
    manual: Signal<Option<u64>>,
}

impl SignInDriver for GameSignInDriver {
    type Result = GameSignInResult;

    fn clock(&self) -> Option<Clock> {
        self.miyoushe.sign_in_clock()
    }

    fn sleep(
        &self,
        duration: Duration,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()>>> {
        Box::pin(timer(duration))
    }

    fn is_active(&self) -> bool {
        is_current_session(self.board, self.session)
    }

    fn on_start(&mut self, now: Clock) -> Option<CheckPlan> {
        self.plan_check(now, SchedulerTrigger::Startup)
    }

    fn on_tick(&mut self, now: Clock, transition: TickTransition) {
        if transition.new_day {
            let records = load_records(&self.db, &self.account, now.day);
            let keep_authorization = self
                .board
                .with_untracked(|board| board.blocked_kind() == Some(Blocked::Authorization));
            self.board.update(|board| {
                board.day = now.day;
                board.records = records;
                board.running = false;
                board.error = None;
                if !keep_authorization {
                    board.blocked = None;
                }
            });
        } else if transition.resumed {
            self.board.update(|board| {
                if board.blocked.as_ref().is_some_and(|failure| {
                    !matches!(
                        failure,
                        Failure::Authorization(_) | Failure::Verification(_)
                    )
                }) {
                    board.blocked = None;
                }
            });
        }
    }

    fn take_manual(&mut self, day: u64) -> bool {
        let requested = self.manual.get_untracked();
        self.manual.set(None);
        let manual_request = requested == Some(day);
        if manual_request {
            self.board.update(|board| {
                board.blocked = None;
                board.error = None;
            });
        }
        manual_request
    }

    fn plan_check(&mut self, now: Clock, trigger: SchedulerTrigger) -> Option<CheckPlan> {
        let should_check = self.board.with_untracked(|board| {
            if board.day != now.day {
                return false;
            }
            trigger.manual()
                || (!board.running
                    && board.auto_enabled
                    && board.blocked.is_none()
                    && needs_check(&board.records, now.day))
        });
        if !should_check {
            return None;
        }
        self.board.update(|board| {
            if board.session == self.session && board.day == now.day {
                board.running = true;
            }
        });
        Some(CheckPlan {
            day: now.day,
            allow_submission: true,
            automatic: !trigger.manual(),
        })
    }

    fn attempt(&mut self, plan: CheckPlan) -> DriverFuture<GameSignInResult> {
        let request = build_request(&self.db, &self.account, plan.day);
        let miyoushe = Rc::clone(&self.miyoushe);
        Box::pin(async move {
            match request {
                Ok(request) => miyoushe.game_sign_in(request).await,
                Err(error) => Err(error),
            }
        })
    }

    fn timeout_retry_allowed(&self, plan: CheckPlan) -> bool {
        !plan.automatic || self.board.with_untracked(|board| board.auto_enabled)
    }

    fn apply_result(&mut self, plan: CheckPlan, result: Result<GameSignInResult, Failure>) {
        let day = plan.day;
        let updated_at = unix_seconds();
        let record = match &result {
            Ok(result) => record_from_result(day, result, updated_at),
            Err(Failure::Verification(_)) => {
                record_blocked(day, GameSignInStatus::Verification, updated_at)
            }
            Err(Failure::Authorization(_)) => {
                record_blocked(day, GameSignInStatus::Authorization, updated_at)
            }
            Err(_) => record_failed(day, updated_at),
        };
        let save_error = self.db.as_ref().err().cloned().or_else(|| {
            self.db.as_ref().ok().and_then(|local_db| {
                local_db
                    .save_game_sign_in_record(&self.account, &record)
                    .err()
            })
        });
        self.board.update(|board| {
            if board.session == self.session && board.day == day {
                board.records.insert(day, record);
                board.running = false;
                board.save_error = save_error
                    .clone()
                    .map(|error| danger(format!("签到记录未能保存到本机：{error}")));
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

    fn apply_blocking(&mut self, plan: CheckPlan, failure: Failure) {
        self.apply_result(plan, Err(failure));
    }

    fn cancel_check(&mut self, plan: CheckPlan) {
        self.board.update(|board| {
            if board.session == self.session && board.day == plan.day {
                board.running = false;
            }
        });
    }
}

async fn run(
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    account: VerifiedAccount,
    session: u64,
    board: Signal<GameSignInBoard>,
    manual: Signal<Option<u64>>,
) {
    run_sign_in(GameSignInDriver {
        db,
        miyoushe,
        account,
        session,
        board,
        manual,
    })
    .await;
}

fn is_current_session(board: Signal<GameSignInBoard>, session: u64) -> bool {
    board.with_untracked(|board| board.session == session)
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
        return Err(Failure::authorization());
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

        let days = board
            .days()
            .into_iter()
            .map(|day| {
                (
                    day.date, day.status, day.reward, day.month, day.state, day.today,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            days,
            vec![
                (
                    "2026-12-03".to_owned(),
                    "已签到".to_owned(),
                    "原石 × 20".to_owned(),
                    "本月 12 天".to_owned(),
                    "complete",
                    true,
                ),
                (
                    "2026-12-02".to_owned(),
                    "未检查".to_owned(),
                    "—".to_owned(),
                    "—".to_owned(),
                    "unchecked",
                    false,
                ),
                (
                    "2026-12-01".to_owned(),
                    "未检查".to_owned(),
                    "—".to_owned(),
                    "—".to_owned(),
                    "unchecked",
                    false,
                ),
                (
                    "2026-11-30".to_owned(),
                    "未检查".to_owned(),
                    "—".to_owned(),
                    "—".to_owned(),
                    "unchecked",
                    false,
                ),
                (
                    "2026-11-29".to_owned(),
                    "未检查".to_owned(),
                    "—".to_owned(),
                    "—".to_owned(),
                    "unchecked",
                    false,
                ),
                (
                    "2026-11-28".to_owned(),
                    "未检查".to_owned(),
                    "—".to_owned(),
                    "—".to_owned(),
                    "unchecked",
                    false,
                ),
                (
                    "2026-11-27".to_owned(),
                    "未检查".to_owned(),
                    "—".to_owned(),
                    "—".to_owned(),
                    "unchecked",
                    false,
                ),
            ]
        );
        assert_eq!(board.status_label(), "今日已签到");
        assert_eq!(board.month_label(), "本月已签 12 天");
        assert_eq!(board.reward_label(), "今日奖励：原石 × 20");
        board.running = true;
        board.records.clear();
        let checking = board.days();
        assert_eq!(checking[0].status, "检查中");
        assert_eq!(checking[0].state, "pending");
    }

    #[test]
    fn keeps_failed_and_successful_results_distinct() {
        let mut board = GameSignInBoard {
            day: beijing_epoch_day(2026, 12, 3),
            auto_enabled: true,
            ..GameSignInBoard::default()
        };
        board.records.insert(board.day, record_failed(board.day, 0));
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
            Some(Failure::verification())
        );
        assert_eq!(restored_block(&records, day + 1, false), None);

        records.insert(day, record(day, GameSignInStatus::Authorization));
        assert_eq!(
            restored_block(&records, day + 1, false),
            Some(Failure::authorization())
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
        assert_eq!(GAME_SIGN_IN_TITLE, "游戏签到");
        assert_eq!(board.status_label(), "自动签到已关闭");
        assert_eq!(board.auto_label(), "已关闭");
        assert!(!board.auto_switch_on());
        assert!(board.auto_switch_enabled());
        assert_eq!(board.action(), Action::Manual);

        board.auto_enabled = true;
        board.blocked = Some(Failure::verification());
        assert_eq!(board.status_label(), "需要安全验证");
        assert_eq!(board.auto_label(), "已开启");
        assert!(board.auto_switch_on());
        assert_eq!(board.action(), Action::Retry);

        board.blocked = Some(Failure::authorization());
        assert_eq!(board.status_label(), "授权不可用");
        assert_eq!(board.auto_label(), "已暂停");
        assert!(!board.auto_switch_on());
        assert!(!board.auto_switch_enabled());
        assert_eq!(board.action(), Action::Renew);
        assert!(board.needs_renewal());
    }
}
