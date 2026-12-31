//! Community sign-in for the locally authorized account.
//!
//! 奖励与日期来源（核实方式：公开接口实测响应、[T13 验证记录] 与 UIGF 协议定义）：
//! - 奖励数量来自公开任务接口 `GET /apihub/wapi/getMissions?point_sn=myb` 的任务
//!   `58`（`continuous_sign`，「打卡」）字段 `points`，单位是 `point_sn=myb`
//!   对应的米游币；接口不返回独立的奖励名称。
//! - 领取确认来自 `GET /apihub/wapi/getUserMissionsState?point_sn=myb` 同一任务的
//!   `is_get_award=true`；只有该字段为真才显示「已领取」，`happened_times>0`
//!   只表示当天已签到，奖励仍需等待服务端确认。
//! - 任务状态响应不包含任务日期。日历日期取本机北京日（UTC+08:00）并冻结在单次
//!   签到请求内，返回时若已跨日则丢弃结果；「今日」徽标与状态行使用同一个日号。
//! - 社区签到不支持补签：漏签日期无法事后补领，因此未观测或未确认的日期一律显示
//!   明确状态（`未知` / `未领取`），不以任务定义的数量回填，也不显示 0。
//!
//! [T13 验证记录]: ../../../docs/validation/t13.md
use crate::{
    error_text::Notice,
    launcher::MiyoushePort,
    profile::{Profile, VerifiedAccount},
    sign_in::scheduler::{
        CheckPlan, DriverFuture, SchedulerTrigger, SignInDriver, TickTransition, run_sign_in,
    },
};
use genshin_go_core::local_db::{CommunityGrant, GrantScope, LocalDb};
use nsh_core::{
    element::{Memo, computed, effect, timer},
    prelude::*,
};
use std::{cell::Cell, collections::BTreeMap, rc::Rc, time::Duration};

pub use crate::sign_in::{AuthGuard, Clock, Completion, Failure, FailureDetail};
pub use genshin_go_core::miyoushe::community_sign_in::{
    Operation, Reward, SignInRequest, SignInResult,
};

#[derive(Clone, PartialEq, Eq)]
enum Status {
    Pending,
    Complete(SignInResult),
    Failed(Failure),
}

impl Status {
    fn label(&self) -> String {
        match self {
            Self::Pending => "社区签到：待处理",
            Self::Complete(result) => match result.completion {
                Completion::Signed => "社区签到：成功",
                Completion::AlreadySigned => "社区签到：已签到",
            },
            Self::Failed(Failure::Timeout) => "社区签到：失败，网络超时，请重试",
            Self::Failed(Failure::Authorization(_)) => {
                "社区签到：失败，签到授权已失效，请重新扫码续期"
            }
            Self::Failed(Failure::Verification(_)) => {
                "社区签到：失败，请在米游社完成安全验证后重试"
            }
            Self::Failed(Failure::Other(message)) => return format!("社区签到：失败，{message}"),
        }
        .into()
    }

    fn reward_label(&self) -> String {
        match self {
            Self::Pending => "待处理".into(),
            Self::Failed(_) => "未领取".into(),
            Self::Complete(result) if result.reward_claimed => match &result.reward {
                Some(reward) => format!("已领取 · {}", reward.label()),
                None => "已领取 · 奖励数量未知".into(),
            },
            Self::Complete(_) => "已签到 · 领取待确认".into(),
        }
    }

    /// Returns the calendar status column without implying an unconfirmed reward.
    fn status_text(&self) -> &'static str {
        match self {
            Self::Pending => "待处理",
            Self::Complete(result) if result.reward_claimed => "已领取",
            Self::Complete(_) => "已签到",
            Self::Failed(_) => "失败",
        }
    }

    /// Returns the calendar reward column, keeping unknown and unavailable explicit.
    fn reward_text(&self) -> String {
        match self {
            Self::Pending => "未知".into(),
            Self::Failed(_) => "未领取".into(),
            Self::Complete(result) if !result.reward_claimed => "领取待确认".into(),
            Self::Complete(result) => result
                .reward
                .as_ref()
                .map_or_else(|| "未知".into(), Reward::label),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Calendar {
    day: u64,
    entries: BTreeMap<u64, Status>,
    blocked: Option<Failure>,
    notice: Option<Notice>,
    retrying: bool,
    auto_enabled: bool,
}

impl Default for Calendar {
    fn default() -> Self {
        Self {
            day: 0,
            entries: BTreeMap::new(),
            blocked: None,
            notice: None,
            retrying: false,
            auto_enabled: true,
        }
    }
}

impl Calendar {
    fn today(&self) -> &Status {
        self.entries.get(&self.day).unwrap_or(&Status::Pending)
    }

    fn status_label(&self) -> String {
        if self.retrying {
            return "社区签到：正在重试…".into();
        }
        self.blocked.as_ref().map_or_else(
            || self.today().label(),
            |failure| Status::Failed(failure.clone()).label(),
        )
    }

    fn needs_renewal(&self) -> bool {
        matches!(self.blocked, Some(Failure::Authorization(_)))
    }

    fn complete(&self) -> bool {
        matches!(self.today(), Status::Complete(_))
    }

    fn reward_label(&self) -> String {
        self.today().reward_label()
    }

    fn retry_action_label(&self) -> Option<&'static str> {
        match (&self.blocked, self.today()) {
            (Some(Failure::Authorization(_)), _) => None,
            (Some(Failure::Verification(_)), _) | (_, Status::Failed(_)) => Some("重试社区签到"),
            (_, Status::Complete(result)) if !result.reward_claimed || result.reward.is_none() => {
                Some("检查奖励领取")
            }
            (_, Status::Pending) if !self.auto_enabled => Some("立即社区签到"),
            _ => None,
        }
    }

    fn failure_detail(&self) -> Option<String> {
        let failure = self.blocked.as_ref().or_else(|| match self.today() {
            Status::Failed(failure) => Some(failure),
            _ => None,
        })?;
        let detail = failure.detail()?;
        (!detail.is_empty()).then(|| detail.summary())
    }

    fn manual_action_label(&self) -> Option<&'static str> {
        if self.retrying {
            return None;
        }
        self.retry_action_label()
    }

    fn auto_label(&self) -> &'static str {
        if matches!(self.blocked, Some(Failure::Authorization(_))) {
            "已暂停"
        } else if self.auto_enabled {
            "已开启"
        } else {
            "已关闭"
        }
    }

    fn auto_switch_on(&self) -> bool {
        self.auto_enabled && !matches!(self.blocked, Some(Failure::Authorization(_)))
    }

    fn auto_switch_enabled(&self) -> bool {
        !matches!(self.blocked, Some(Failure::Authorization(_)))
    }

    fn card_value(&self) -> String {
        if !self.auto_enabled && matches!(self.today(), Status::Pending) {
            return "自动签到已关闭".into();
        }
        self.reward_label()
    }

    fn recent_signed_days(&self) -> Option<u32> {
        let first = self.day.saturating_sub(6);
        let mut count = 0_u32;
        for (&day, status) in &self.entries {
            if (first..=self.day).contains(&day) && matches!(status, Status::Complete(_)) {
                count = count.saturating_add(1);
            }
        }
        (count > 0).then_some(count)
    }

    fn record(&mut self, status: Status) {
        self.retrying = false;
        self.blocked = match &status {
            Status::Failed(error @ (Failure::Authorization(_) | Failure::Verification(_))) => {
                Some(error.clone())
            }
            _ => None,
        };
        if !matches!(status, Status::Failed(_)) || !matches!(self.today(), Status::Complete(_)) {
            self.entries.insert(self.day, status);
        }
    }

    fn advance(&mut self, day: u64) {
        self.day = day;
        self.retrying = false;
        self.notice = None;
        self.entries
            .retain(|saved, _| (day.saturating_sub(6)..=day).contains(saved));
    }

    fn notice(&self) -> Option<Notice> {
        self.notice.clone()
    }

    /// 近七个北京日期（含今日）的表格行，供签到日历表使用。
    fn calendar_days(&self) -> Vec<CalendarDay> {
        let Some(today) = i32::try_from(self.day)
            .ok()
            .and_then(chrono::NaiveDate::from_epoch_days)
        else {
            return Vec::new();
        };
        (0..7)
            .filter_map(|offset| {
                let date = today.checked_sub_days(chrono::Days::new(offset))?;
                let day_number = self.day.checked_sub(offset);
                let (status, reward, state) = day_number
                    .and_then(|day| self.entries.get(&day))
                    .map_or_else(
                        || ("未检查".to_owned(), "未知".to_owned(), "unchecked"),
                        |status| {
                            (
                                status.status_text().to_owned(),
                                status.reward_text(),
                                status.visual_state(),
                            )
                        },
                    );
                let first = self.day.saturating_sub(6);
                let cumulative = day_number.map_or(0, |row_day| {
                    self.entries
                        .iter()
                        .filter(|(day, status)| {
                            **day >= first
                                && **day <= row_day
                                && matches!(status, Status::Complete(_))
                        })
                        .count()
                });
                let month = if cumulative > 0 {
                    format!("近 7 日 {cumulative} 天")
                } else {
                    "—".to_owned()
                };
                Some(CalendarDay {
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

/// One row of the seven-day Beijing calendar.
struct CalendarDay {
    date: String,
    status: String,
    reward: String,
    month: String,
    today: bool,
    state: &'static str,
}

impl Status {
    fn visual_state(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Complete(_) => "complete",
            Self::Failed(_) => "failed",
        }
    }
}

/// Plain read model for the community sign-in card and seven-day calendar.
#[derive(Clone, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors independent visibility, renewal and automatic-switch flags consumed together by the TSX card"
)]
pub(crate) struct CommunityCardState {
    pub(crate) visible: bool,
    pub(crate) status_label: String,
    pub(crate) status_tone: &'static str,
    pub(crate) reward_label: String,
    pub(crate) total_label: String,
    pub(crate) notice: Option<Notice>,
    pub(crate) needs_renewal: bool,
    pub(crate) retry_label: Option<String>,
    pub(crate) action_label: Option<String>,
    pub(crate) failure_detail: Option<String>,
    pub(crate) auto_switch_on: bool,
    pub(crate) auto_switch_enabled: bool,
    pub(crate) auto_label: String,
    pub(crate) days: Vec<CommunityDayState>,
}

/// One calendar row in the community sign-in read model.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct CommunityDayState {
    pub(crate) date: String,
    pub(crate) status: String,
    pub(crate) reward: String,
    pub(crate) month: String,
    pub(crate) today: bool,
    pub(crate) state: &'static str,
}

/// Owns the live community sign-in state shared by the community page and home summary.
#[derive(Clone)]
pub(crate) struct CommunitySignIn {
    account: Memo<Option<VerifiedAccount>>,
    calendar: Signal<Calendar>,
    retry: Signal<Option<u64>>,
    needs_renewal: Memo<bool>,
    db: Result<LocalDb, String>,
    supported: bool,
}

impl CommunitySignIn {
    /// Starts the shared community sign-in sampler for one launcher process.
    pub(crate) fn new(
        db: Result<LocalDb, String>,
        miyoushe: &Rc<dyn MiyoushePort>,
        profile: Signal<Profile>,
    ) -> Self {
        let account = computed(move || profile.get().account);
        let calendar = signal(Calendar::default());
        let retry = signal(None);
        let supported = miyoushe.sign_in_clock().is_some();
        let visible = move || supported && account.get().is_some();
        let needs_renewal = computed(move || visible() && calendar.with(Calendar::needs_renewal));
        let watch_remote = Rc::clone(miyoushe);
        let sessions = Rc::new(Cell::new(0_u64));
        let watch_sessions = Rc::clone(&sessions);
        let effect_db = db.clone();
        effect(move || {
            let session = watch_sessions.get().wrapping_add(1);
            watch_sessions.set(session);
            let Some(account) = account.get() else { return };
            let Some(clock) = watch_remote.sign_in_clock() else {
                return;
            };
            retry.set(None);
            calendar.set(Calendar {
                day: clock.day,
                auto_enabled: auto_enabled(&effect_db),
                ..Calendar::default()
            });
            spawn(run(
                effect_db.clone(),
                watch_remote.clone(),
                account,
                session,
                Rc::clone(&watch_sessions),
                calendar,
                retry,
            ));
        });
        Self {
            account,
            calendar,
            retry,
            needs_renewal,
            db,
            supported,
        }
    }

    /// Reports whether community sign-in is available and bound to an account.
    pub(crate) fn visible(&self) -> bool {
        self.supported && self.account.get().is_some()
    }

    /// Reports whether today's community sign-in is complete.
    pub(crate) fn signed(&self) -> bool {
        self.visible() && self.calendar.with(Calendar::complete)
    }

    /// Reports whether today's community sign-in failed or is blocked by authorization/verification.
    pub(crate) fn failed(&self) -> bool {
        self.visible()
            && self.calendar.with(|calendar| {
                calendar.blocked.is_some() || matches!(calendar.today(), Status::Failed(_))
            })
    }

    /// Returns the home summary value for the community sign-in row.
    pub(crate) fn card_value(&self) -> String {
        if !self.supported {
            return "当前仅支持 Windows 社区签到".into();
        }
        if self.account.get().is_none() {
            return "未绑定米哈游账号".into();
        }
        self.calendar.with(Calendar::card_value)
    }

    /// Returns the one-click retry or reward-check label offered on Home.
    pub(crate) fn action_label(&self) -> Option<String> {
        if !self.visible() {
            return None;
        }
        self.calendar
            .with(|calendar| calendar.manual_action_label().map(str::to_owned))
    }

    /// Exposes the authorization-renewal flag for the community page header.
    pub(crate) fn needs_renewal(&self) -> Memo<bool> {
        self.needs_renewal
    }

    /// Captures the current community sign-in card and calendar state for TSX.
    pub(crate) fn card_state(&self) -> CommunityCardState {
        if !self.visible() {
            return CommunityCardState::default();
        }
        let calendar = self.calendar;
        let status_tone = calendar.with(|calendar| {
            if matches!(calendar.blocked, Some(Failure::Authorization(_)))
                || matches!(calendar.today(), Status::Failed(_))
            {
                "danger"
            } else if calendar.complete() {
                "accent"
            } else {
                "neutral"
            }
        });
        CommunityCardState {
            visible: true,
            status_label: calendar.with(Calendar::status_label),
            status_tone,
            reward_label: calendar.with(Calendar::reward_label),
            total_label: calendar.with(|calendar| {
                calendar
                    .recent_signed_days()
                    .map_or_else(|| "—".into(), |days| format!("近 7 日已签 {days} 天"))
            }),
            notice: calendar.with(Calendar::notice),
            needs_renewal: self.needs_renewal.get(),
            retry_label: calendar
                .with(|calendar| calendar.manual_action_label().map(str::to_owned)),
            action_label: calendar
                .with(|calendar| calendar.manual_action_label().map(str::to_owned)),
            failure_detail: calendar.with(Calendar::failure_detail),
            auto_switch_on: calendar.with(Calendar::auto_switch_on),
            auto_switch_enabled: calendar.with(Calendar::auto_switch_enabled),
            auto_label: calendar.with(Calendar::auto_label).to_owned(),
            days: calendar
                .with(Calendar::calendar_days)
                .into_iter()
                .map(|day| CommunityDayState {
                    date: day.date,
                    status: day.status,
                    reward: day.reward,
                    month: day.month,
                    today: day.today,
                    state: day.state,
                })
                .collect(),
        }
    }

    /// Toggles the persisted automatic community sign-in switch.
    pub(crate) fn toggle_auto_enabled(&self) {
        if !self.calendar.with_untracked(Calendar::auto_switch_enabled) {
            return;
        }
        let previous = self
            .calendar
            .with_untracked(|calendar| calendar.auto_enabled);
        let enabled = !previous;
        self.calendar
            .update(|calendar| calendar.auto_enabled = enabled);
        let saved = self
            .db
            .as_ref()
            .is_ok_and(|db| db.set_community_sign_in_enabled(enabled).is_ok());
        if saved {
            self.calendar.update(|calendar| calendar.notice = None);
        } else {
            self.calendar.update(|calendar| {
                calendar.auto_enabled = previous;
                calendar.notice = Some(Notice::danger(
                    "自动社区签到开关未能保存到本机，请稍后重试。",
                ));
            });
        }
    }

    /// Requests one manual community sign-in, retry or reward-delivery check for today.
    pub(crate) fn retry(&self) {
        let Some(day) = self
            .calendar
            .with_untracked(|calendar| calendar.retry_action_label().map(|_| calendar.day))
        else {
            return;
        };
        self.calendar.update(|calendar| {
            calendar.retrying = true;
        });
        self.retry.set(Some(day));
    }

    /// Requests one manual community sign-in for today.
    pub(crate) fn request_manual(&self) {
        self.retry();
    }
}

fn auto_enabled(db: &Result<LocalDb, String>) -> bool {
    db.as_ref()
        .ok()
        .and_then(|db| db.community_sign_in_enabled().ok())
        .unwrap_or(true)
}

fn build_sign_in_request(
    db: &Result<LocalDb, String>,
    account: &VerifiedAccount,
    day: u64,
    allow_submission: bool,
) -> Result<SignInRequest, Failure> {
    let local_db = match db {
        Ok(local_db) => local_db,
        Err(error) => return Err(Failure::Other(error.clone())),
    };
    let device_grant = local_db
        .grant(GrantScope::VerifiedCommunity(account))
        .map_err(Failure::Other)?;
    let Some(authorization) = device_grant.authorization else {
        return Err(Failure::authorization());
    };
    let check_db = local_db.clone();
    let expected = account.clone();
    Ok(SignInRequest {
        account: account.clone(),
        grant: CommunityGrant {
            web_cookie: authorization.cookie_header,
            community_cookie: authorization.community_cookie,
            device_id: device_grant.device_id,
        },
        day,
        allow_submission,
        auth_guard: AuthGuard::new(move || check_db.is_current_authorization(&expected)),
    })
}

struct CommunitySignInDriver {
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    account: VerifiedAccount,
    session: u64,
    sessions: Rc<Cell<u64>>,
    calendar: Signal<Calendar>,
    retry: Signal<Option<u64>>,
    previous_completed: Option<SignInResult>,
}

impl SignInDriver for CommunitySignInDriver {
    type Result = SignInResult;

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
        self.sessions.get() == self.session
    }

    fn on_start(&mut self, now: Clock) -> Option<CheckPlan> {
        self.plan_check(now, SchedulerTrigger::Startup)
    }

    fn on_tick(&mut self, now: Clock, transition: TickTransition) {
        if transition.new_day {
            self.calendar.update(|calendar| calendar.advance(now.day));
        }
    }

    fn take_manual(&mut self, day: u64) -> bool {
        let requested = self.retry.get_untracked() == Some(day);
        self.retry.set(None);
        requested
            && self
                .calendar
                .with_untracked(Calendar::retry_action_label)
                .is_some()
    }

    fn plan_check(&mut self, now: Clock, trigger: SchedulerTrigger) -> Option<CheckPlan> {
        let should_check = self
            .calendar
            .with_untracked(|calendar| match calendar.blocked {
                Some(Failure::Authorization(_)) => false,
                Some(Failure::Verification(_)) => trigger.manual(),
                _ => {
                    trigger.manual()
                        || (calendar.auto_enabled
                            && (trigger.startup()
                                || trigger.new_day()
                                || trigger.resumed()
                                || matches!(calendar.today(), Status::Pending)))
                }
            });
        if !should_check {
            return None;
        }
        let completed = self
            .calendar
            .with_untracked(|calendar| match calendar.today() {
                Status::Complete(result) => Some(result.clone()),
                _ => None,
            });
        if completed.is_none() {
            self.calendar
                .update(|calendar| calendar.record(Status::Pending));
        }
        self.previous_completed = completed;
        Some(CheckPlan {
            day: now.day,
            allow_submission: self.previous_completed.is_none(),
            automatic: true,
        })
    }

    fn attempt(&mut self, plan: CheckPlan) -> DriverFuture<SignInResult> {
        let request =
            build_sign_in_request(&self.db, &self.account, plan.day, plan.allow_submission);
        let miyoushe = Rc::clone(&self.miyoushe);
        Box::pin(async move {
            match request {
                Ok(request) => miyoushe.community_sign_in(request).await,
                Err(error) => Err(error),
            }
        })
    }

    fn timeout_retry_allowed(&self, _plan: CheckPlan) -> bool {
        true
    }

    fn apply_result(&mut self, _plan: CheckPlan, result: Result<SignInResult, Failure>) {
        self.calendar.update(|calendar| calendar.retrying = false);
        let previous = self.previous_completed.take();
        match (result, previous) {
            (Ok(mut result), previous) => {
                if let Some(previous) = previous {
                    if result.completion == Completion::AlreadySigned {
                        result.completion = previous.completion;
                    }
                    result.reward_claimed |= previous.reward_claimed;
                    result.reward = previous.reward.or(result.reward);
                }
                self.calendar.update(|calendar| {
                    calendar.notice = None;
                    calendar.record(Status::Complete(result));
                });
            }
            (Err(Failure::Timeout | Failure::Other(_)), Some(_)) => {
                self.calendar.update(|calendar| {
                    calendar.notice = Some(Notice::warning("今日已签到，奖励领取待确认。"));
                });
            }
            (Err(error), _) => {
                self.calendar
                    .update(|calendar| calendar.record(Status::Failed(error)));
            }
        }
    }

    fn apply_blocking(&mut self, _plan: CheckPlan, failure: Failure) {
        self.previous_completed = None;
        self.calendar.update(|calendar| {
            calendar.retrying = false;
            calendar.record(Status::Failed(failure));
        });
    }

    fn cancel_check(&mut self, _plan: CheckPlan) {
        self.previous_completed = None;
        self.calendar.update(|calendar| calendar.retrying = false);
    }
}

async fn run(
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    account: VerifiedAccount,
    session: u64,
    sessions: Rc<Cell<u64>>,
    calendar: Signal<Calendar>,
    retry: Signal<Option<u64>>,
) {
    let driver = CommunitySignInDriver {
        db,
        miyoushe,
        account,
        session,
        sessions,
        calendar,
        retry,
        previous_completed: None,
    };
    run_sign_in(driver).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reward(count: u64) -> Reward {
        Reward {
            name: "米游币".into(),
            count,
        }
    }

    fn claimed_result(points: Option<u64>) -> SignInResult {
        SignInResult {
            completion: Completion::Signed,
            reward_claimed: true,
            reward: points.map(reward),
        }
    }

    fn unconfirmed_result(completion: Completion) -> SignInResult {
        SignInResult {
            completion,
            reward_claimed: false,
            reward: None,
        }
    }

    fn beijing_epoch_day(year: i32, month: u32, day: u32) -> u64 {
        let epoch = chrono::NaiveDate::from_ymd_opt(1970, 1, 1).unwrap_or_default();
        let date = chrono::NaiveDate::from_ymd_opt(year, month, day).unwrap_or(epoch);
        u64::try_from(date.signed_duration_since(epoch).num_days()).unwrap_or_default()
    }

    #[test]
    fn calendar_lists_all_six_previous_beijing_dates_and_marks_unchecked_days() {
        let mut calendar = Calendar {
            day: beijing_epoch_day(2026, 11, 22),
            ..Calendar::default()
        };
        calendar.record(Status::Complete(claimed_result(Some(30))));

        let rows = calendar
            .calendar_days()
            .into_iter()
            .map(|day| (day.date, day.status, day.reward))
            .collect::<Vec<_>>();
        assert_eq!(
            rows,
            vec![
                (
                    "2026-11-22".to_owned(),
                    "已领取".to_owned(),
                    "30 米游币".to_owned()
                ),
                (
                    "2026-11-21".to_owned(),
                    "未检查".to_owned(),
                    "未知".to_owned()
                ),
                (
                    "2026-11-20".to_owned(),
                    "未检查".to_owned(),
                    "未知".to_owned()
                ),
                (
                    "2026-11-19".to_owned(),
                    "未检查".to_owned(),
                    "未知".to_owned()
                ),
                (
                    "2026-11-18".to_owned(),
                    "未检查".to_owned(),
                    "未知".to_owned()
                ),
                (
                    "2026-11-17".to_owned(),
                    "未检查".to_owned(),
                    "未知".to_owned()
                ),
                (
                    "2026-11-16".to_owned(),
                    "未检查".to_owned(),
                    "未知".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn calendar_keeps_checked_results_alongside_skipped_unchecked_dates_within_seven_days() {
        let mut calendar = Calendar {
            day: beijing_epoch_day(2026, 11, 19),
            ..Calendar::default()
        };
        calendar.record(Status::Complete(claimed_result(Some(30))));
        calendar.advance(beijing_epoch_day(2026, 11, 20));
        calendar.record(Status::Failed(Failure::Timeout));
        calendar.advance(beijing_epoch_day(2026, 11, 22));
        calendar.record(Status::Complete(unconfirmed_result(
            Completion::AlreadySigned,
        )));

        let rows = calendar
            .calendar_days()
            .into_iter()
            .map(|day| (day.date, day.status, day.reward))
            .collect::<Vec<_>>();
        assert_eq!(
            rows,
            vec![
                (
                    "2026-11-22".to_owned(),
                    "已签到".to_owned(),
                    "领取待确认".to_owned()
                ),
                (
                    "2026-11-21".to_owned(),
                    "未检查".to_owned(),
                    "未知".to_owned()
                ),
                (
                    "2026-11-20".to_owned(),
                    "失败".to_owned(),
                    "未领取".to_owned()
                ),
                (
                    "2026-11-19".to_owned(),
                    "已领取".to_owned(),
                    "30 米游币".to_owned()
                ),
                (
                    "2026-11-18".to_owned(),
                    "未检查".to_owned(),
                    "未知".to_owned()
                ),
                (
                    "2026-11-17".to_owned(),
                    "未检查".to_owned(),
                    "未知".to_owned()
                ),
                (
                    "2026-11-16".to_owned(),
                    "未检查".to_owned(),
                    "未知".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn reward_column_distinguishes_confirmed_pending_failed_and_missing_values() {
        assert_eq!(
            Status::Complete(claimed_result(Some(30))).reward_text(),
            "30 米游币"
        );
        assert_eq!(Status::Complete(claimed_result(None)).reward_text(), "未知");
        assert_eq!(
            Status::Complete(unconfirmed_result(Completion::Signed)).reward_text(),
            "领取待确认"
        );
        assert_eq!(Status::Pending.reward_text(), "未知");
        assert_eq!(Status::Failed(Failure::Timeout).reward_text(), "未领取");
    }

    #[test]
    fn failure_never_counts_as_a_claimed_reward_for_the_day() {
        let mut calendar = Calendar {
            day: beijing_epoch_day(2026, 12, 8),
            ..Calendar::default()
        };
        calendar.record(Status::Failed(Failure::Other("网络异常".into())));

        let today = calendar.today();
        assert_eq!(today.status_text(), "失败");
        assert_eq!(today.reward_text(), "未领取");
        assert_eq!(today.reward_label(), "未领取");
        assert!(!calendar.complete());
        assert_eq!(calendar.retry_action_label(), Some("重试社区签到"));
    }

    #[test]
    fn small_epoch_days_render_the_signed_today_row() {
        let mut calendar = Calendar {
            day: 1,
            ..Calendar::default()
        };
        calendar.record(Status::Complete(claimed_result(Some(30))));
        let rows = calendar.calendar_days();
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[0].date, "1970-01-02");
        assert_eq!(rows[0].status, "已领取");
        assert_eq!(rows[0].reward, "30 米游币");
        assert_eq!(rows[0].month, "近 7 日 1 天");
        assert_eq!(rows[0].state, "complete");
    }

    #[test]
    fn auto_switch_defaults_on_and_manual_label_appears_only_when_off_or_actionable() {
        let day = beijing_epoch_day(2026, 12, 8);
        let mut calendar = Calendar {
            day,
            ..Calendar::default()
        };
        assert!(calendar.auto_enabled);
        assert_eq!(calendar.auto_label(), "已开启");
        assert_eq!(calendar.manual_action_label(), None);
        calendar.auto_enabled = false;
        assert_eq!(calendar.auto_label(), "已关闭");
        assert_eq!(calendar.manual_action_label(), Some("立即社区签到"));
        assert_eq!(calendar.card_value(), "自动签到已关闭");
        calendar.record(Status::Complete(claimed_result(Some(30))));
        assert_eq!(calendar.manual_action_label(), None);
        assert_eq!(calendar.recent_signed_days(), Some(1));
        calendar.record(Status::Complete(unconfirmed_result(Completion::Signed)));
        assert_eq!(calendar.manual_action_label(), Some("检查奖励领取"));
        let mut blocked_calendar = Calendar {
            day,
            auto_enabled: true,
            ..Calendar::default()
        };
        blocked_calendar.record(Status::Failed(Failure::verification()));
        assert_eq!(blocked_calendar.manual_action_label(), Some("重试社区签到"));
        assert!(blocked_calendar.auto_switch_enabled());
        blocked_calendar.record(Status::Failed(Failure::authorization()));
        assert!(!blocked_calendar.auto_switch_enabled());
        assert_eq!(blocked_calendar.auto_label(), "已暂停");
        assert_eq!(blocked_calendar.manual_action_label(), None);
    }

    #[test]
    fn failure_detail_is_exposed_without_leaking_into_the_calendar_status() {
        let day = beijing_epoch_day(2026, 12, 31);
        let mut calendar = Calendar {
            day,
            ..Calendar::default()
        };
        assert_eq!(calendar.failure_detail(), None);
        calendar.record(Status::Failed(Failure::Verification(FailureDetail {
            retcode: Some(5003),
            message: "请完成验证码".into(),
            occurred_at: Some(1_798_703_788),
        })));
        let detail = calendar.failure_detail().unwrap_or_default();
        assert!(detail.contains("服务代码 5003"), "{detail}");
        assert!(detail.contains("请完成验证码"), "{detail}");
        assert!(detail.contains("2026-12-31 15:56:28"), "{detail}");
        assert_eq!(
            calendar.status_label(),
            "社区签到：失败，请在米游社完成安全验证后重试"
        );
        assert_eq!(calendar.today().status_text(), "失败");
        assert_eq!(calendar.today().reward_text(), "未领取");
    }

    #[test]
    fn unchecked_history_days_are_not_backfilled_or_marked_failed() {
        let mut calendar = Calendar {
            day: beijing_epoch_day(2026, 12, 31),
            ..Calendar::default()
        };
        calendar.record(Status::Failed(Failure::Timeout));
        let rows = calendar.calendar_days();
        assert_eq!(rows[0].status, "失败");
        assert_eq!(rows[0].reward, "未领取");
        for row in &rows[1..] {
            assert_eq!(row.status, "未检查");
            assert_eq!(row.reward, "未知");
            assert_eq!(row.state, "unchecked");
        }
        assert_eq!(calendar.recent_signed_days(), None);
    }

    #[test]
    fn missing_saved_authorization_blocks_sign_in_before_remote_calls() {
        let temp = genshin_go_core::local_db::TempDb::open("genshin-go-community-missing-grant")
            .unwrap_or_else(|error| panic!("temp db: {error}"));
        let account = VerifiedAccount {
            account_id: "10001".into(),
            uid: "123456789".into(),
            revision: "missing-revision".into(),
        };
        let failure = build_sign_in_request(&Ok(temp.clone()), &account, 20_000, true)
            .err()
            .unwrap_or_else(|| panic!("missing grant must fail"));
        assert!(matches!(failure, Failure::Authorization(_)));
        let database_failure =
            build_sign_in_request(&Err("数据库不可用".into()), &account, 20_000, true)
                .err()
                .unwrap_or_else(|| panic!("database error must fail"));
        assert_eq!(database_failure, Failure::Other("数据库不可用".into()));
    }

    #[test]
    fn today_badge_and_calendar_rows_share_the_beijing_day_boundary() {
        let before = Calendar {
            day: genshin_go_core::miyoushe::beijing_day(57_599),
            ..Calendar::default()
        };
        let before_rows = before.calendar_days();
        assert_eq!(before_rows[0].date, "1970-01-01");
        assert!(before_rows[0].today);
        assert!(!before_rows[1].today);

        let after = Calendar {
            day: genshin_go_core::miyoushe::beijing_day(57_600),
            ..Calendar::default()
        };
        let after_rows = after.calendar_days();
        assert_eq!(after_rows[0].date, "1970-01-02");
        assert!(after_rows[0].today);
    }
}
