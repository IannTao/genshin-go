//! Genshin game sign-in for the locally authorized character.
//!
//! Game sign-in is independent from community sign-in: it targets the verified
//! Sky Island game UID, persists one record per Beijing date, and never requests
//! or caches remote reward icons.
use crate::{
    error_text::{Notice, danger, notice_banner_with_id},
    launcher::MiyoushePort,
    local_db::{CommunityGrant, GrantScope, LocalDb},
    profile::{Profile, VerifiedAccount},
    sign_in::{
        AuthGuard, Clock, Completion, Failure,
        scheduler::{
            CheckPlan, DriverFuture, SchedulerTrigger, SignInDriver, TickTransition, run_sign_in,
        },
    },
};
use genshin_go_ui::components::{
    DisclosureProps, action_row, button, disclosure_section_with, property_line,
    property_line_tabular, reactive_tone_badge, toggle_switch_with,
};
use genshin_go_ui::tokens::Tone;
use genshin_go_ui::typography::{card_heading, control_text, meta_text};
use nsh_core::element::{AnyElement, Memo, timer};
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
            Failure::Authorization => Self::Authorization,
            Failure::Verification => Self::Verification,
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

const OFF_HINT: &str = "关闭后启动器不再自动发起游戏签到请求（不影响社区签到），可随时点击「立即游戏签到」手动执行一次。";
const VERIFICATION_HINT: &str = "米游社要求完成安全验证，已暂停今日游戏签到自动重试（不影响社区签到）。请在米游社完成验证或签到后点击「重试游戏签到」。启动器不内置验证码网页或打码服务。";

const AUTHORIZATION_HINT: &str = "米游社授权已失效，已暂停社区签到与游戏签到自动执行。请在页面上方点击「重新扫码续期」续期共享授权。";
const GAME_SIGN_IN_TITLE: &str = "游戏签到";
const GAME_SIGN_IN_META: &str = "原神 · 天空岛（国服官服）";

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
        let day = board.with_untracked(|board| board.day);
        board.update(|board| {
            board.running = true;
            board.error = None;
        });
        manual.set(Some(day));
    })
    .into_element()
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
    pub(crate) rows: Vec<String>,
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
            Some(Failure::Verification) => Some(VERIFICATION_HINT.to_owned()),
            Some(Failure::Authorization) => Some(AUTHORIZATION_HINT.to_owned()),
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
            rows: board.rows(),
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

    /// Renders the full game sign-in section for the account page.
    pub(crate) fn section(&self) -> impl IntoElement {
        let account = self.account;
        let board = self.board;
        let manual = self.manual;
        let supported = self.supported;
        let toggle_db = self.db.clone();
        let visible = move || supported && account.get().is_some();
        let history_open = signal(false);
        when(visible, move || {
            let toggle_board = board;
            let toggle_db = toggle_db.clone();
            let (switch, _) = toggle_switch_with(
                "game-sign-in-auto-switch",
                "自动游戏签到",
                move || toggle_board.with(GameSignInBoard::auto_switch_on),
                move || {
                    if !toggle_board.with_untracked(GameSignInBoard::auto_switch_enabled) {
                        return;
                    }
                    let previous = toggle_board.with_untracked(|board| board.auto_enabled);
                    let enabled = !previous;
                    toggle_board.update(|board| board.auto_enabled = enabled);
                    let saved = toggle_db
                        .as_ref()
                        .is_ok_and(|local_db| local_db.set_game_sign_in_enabled(enabled).is_ok());
                    if saved {
                        toggle_board.update(|board| board.save_error = None);
                    } else {
                        toggle_board.update(|board| {
                            board.auto_enabled = previous;
                            board.save_error = Some(Notice::danger(
                                "自动游戏签到开关未能保存到本机，请稍后重试。",
                            ));
                        });
                    }
                },
                move || toggle_board.with(GameSignInBoard::auto_switch_enabled),
            );
            GameSignInView {
                account,
                board,
                manual,
                switch,
                history_open,
            }
            .render()
        })
    }
}

struct GameSignInView {
    account: Memo<Option<VerifiedAccount>>,
    board: Signal<GameSignInBoard>,
    manual: Signal<Option<u64>>,
    switch: View,
    history_open: Signal<bool>,
}

impl GameSignInView {
    fn render(self) -> impl IntoElement {
        let Self {
            account,
            board,
            manual,
            switch,
            history_open,
        } = self;
        view()
            .test_id("game-sign-in-section")
            .w_full()
            .min_w(px(0.0))
            .gap_2()
            .child(render_header(board))
            .child(dynamic(move || {
                board
                    .with(|board| board.save_error.clone())
                    .map(|error| notice_banner_with_id("game-sign-in-save-error", &error))
            }))
            .child(property_line_tabular("游戏角色", move || {
                account.with(|account| {
                    account
                        .as_ref()
                        .map_or_else(String::new, |account| format!("UID {}", account.uid))
                })
            }))
            .child(property_line_tabular("本月累计", move || {
                board
                    .with(GameSignInBoard::month_label)
                    .trim_start_matches("本月累计：")
                    .to_owned()
            }))
            .child(property_line("今日奖励", move || {
                board
                    .with(GameSignInBoard::reward_label)
                    .trim_start_matches("今日奖励：")
                    .to_owned()
            }))
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(control_text("自动游戏签到"))
                    .child(switch)
                    .child(meta_text(move || board.with(GameSignInBoard::auto_label))),
            )
            .child(
                action_row().child(dynamic(move || match board.with(GameSignInBoard::action) {
                    Action::Manual => Some(request_button("立即游戏签到", board, manual)),
                    Action::Retry => Some(request_button("重试游戏签到", board, manual)),
                    Action::Renew | Action::None => None,
                })),
            )
            .child(dynamic(move || {
                let blocked = board.with(|board| board.blocked.clone());
                match blocked {
                    Some(Failure::Verification) => {
                        Some(meta_text(VERIFICATION_HINT).into_element())
                    }
                    Some(Failure::Authorization) => {
                        Some(meta_text(AUTHORIZATION_HINT).into_element())
                    }
                    _ if board.with(|board| !board.auto_enabled) => {
                        Some(meta_text(OFF_HINT).into_element())
                    }
                    _ => None,
                }
            }))
            .child(meta_text(
                "与社区签到独立执行；本机保留近 7 个北京日期记录，漏签日期无法事后领取。",
            ))
            .child(render_history_section(board, history_open))
    }
}

fn render_header(board: Signal<GameSignInBoard>) -> View {
    let status_tone = computed(move || {
        board.with(|board| {
            if board.blocked_kind().is_some() {
                Tone::Warning
            } else if board
                .today()
                .is_some_and(|r| r.status == GameSignInStatus::Failed)
            {
                Tone::Danger
            } else if board.complete() {
                Tone::Accent
            } else {
                Tone::Neutral
            }
        })
    });
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            view()
                .min_w(px(0.0))
                .flex_row()
                .flex_wrap()
                .items_baseline()
                .gap_2()
                .child(card_heading(GAME_SIGN_IN_TITLE))
                .child(meta_text(GAME_SIGN_IN_META)),
        )
        .child(reactive_tone_badge(
            move || board.with(GameSignInBoard::status_label),
            Some("game-sign-in-status"),
            move || status_tone.get(),
        ))
}

fn render_history_section(board: Signal<GameSignInBoard>, history_open: Signal<bool>) -> View {
    disclosure_section_with(
        DisclosureProps {
            toggle_test_id: "game-sign-in-history-toggle",
            content_test_id: "game-sign-in-history-content",
            title: "近 7 日签到记录".into(),
            summary: Some("北京时间 UTC+08:00".into()),
            default_open: false,
        },
        history_open,
        move || {
            view()
                .w_full()
                .min_w(px(0.0))
                .gap_1()
                .child(meta_text(
                    "北京日期（UTC+08:00） · 签到状态 · 当日奖励 · 本月累计",
                ))
                .child(
                    view()
                        .test_id("game-sign-in-history")
                        .w_full()
                        .min_w(px(0.0))
                        .gap_1()
                        .child(dynamic(move || {
                            board.with(|board| {
                                board
                                    .rows()
                                    .into_iter()
                                    .map(|row| meta_text(row).tabular_nums().into_element())
                                    .collect::<Vec<_>>()
                            })
                        })),
                )
        },
    )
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
                    !matches!(failure, Failure::Authorization | Failure::Verification)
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
            Err(Failure::Verification) => {
                record_blocked(day, GameSignInStatus::Verification, updated_at)
            }
            Err(Failure::Authorization) => {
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
        assert_eq!(GAME_SIGN_IN_TITLE, "游戏签到");
        assert_eq!(board.status_label(), "自动签到已关闭");
        assert_eq!(board.auto_label(), "已关闭");
        assert!(!board.auto_switch_on());
        assert!(board.auto_switch_enabled());
        assert_eq!(board.action(), Action::Manual);

        board.auto_enabled = true;
        board.blocked = Some(Failure::Verification);
        assert_eq!(board.status_label(), "需要安全验证");
        assert_eq!(board.auto_label(), "已开启");
        assert!(board.auto_switch_on());
        assert_eq!(board.action(), Action::Retry);

        board.blocked = Some(Failure::Authorization);
        assert_eq!(board.status_label(), "授权不可用");
        assert_eq!(board.auto_label(), "已暂停");
        assert!(!board.auto_switch_on());
        assert!(!board.auto_switch_enabled());
        assert_eq!(board.action(), Action::Renew);
        assert!(board.needs_renewal());
    }
}
