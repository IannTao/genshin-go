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
    error_text::{Notice, notice_banner_with_id},
    launcher::MiyoushePort,
    local_db::{CommunityGrant, GrantScope, LocalDb},
    profile::{Profile, VerifiedAccount},
    sign_in::scheduler::{
        CheckPlan, DriverFuture, SchedulerTrigger, SignInDriver, TickTransition, run_sign_in,
    },
};
use genshin_go_ui::components::{
    DisclosureProps, button, card_heading, card_surface, disclosure_section_with, hairline,
    property_line, quiet_badge,
};
use genshin_go_ui::tokens::{BORDER, TABLE_HEADER};
use genshin_go_ui::typography::{control_text, meta_text, tabular_value};
use nsh_core::{
    element::{Memo, computed, effect, timer},
    prelude::*,
};
use std::{cell::Cell, collections::BTreeMap, rc::Rc, time::Duration};

pub use crate::sign_in::{AuthGuard, Clock, Completion, Failure};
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
            Self::Failed(Failure::Authorization) => "社区签到：失败，签到授权不可用",
            Self::Failed(Failure::Verification) => "社区签到：失败，请在米游社完成验证或签到后重试",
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

#[derive(Clone, Default, PartialEq, Eq)]
struct Calendar {
    day: u64,
    entries: BTreeMap<u64, Status>,
    blocked: Option<Failure>,
    notice: Option<Notice>,
    retrying: bool,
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
        self.blocked == Some(Failure::Authorization)
    }

    fn complete(&self) -> bool {
        matches!(self.today(), Status::Complete(_))
    }

    fn reward_label(&self) -> String {
        self.today().reward_label()
    }

    fn retry_label(&self) -> Option<&'static str> {
        if self.retrying {
            return None;
        }
        self.retry_action_label()
    }

    fn retry_action_label(&self) -> Option<&'static str> {
        match (&self.blocked, self.today()) {
            (Some(Failure::Authorization), _) => None,
            (Some(Failure::Verification), _) | (_, Status::Failed(_)) => Some("重试社区签到"),
            (_, Status::Complete(result)) if !result.reward_claimed || result.reward.is_none() => {
                Some("检查奖励领取")
            }
            _ => None,
        }
    }

    fn record(&mut self, status: Status) {
        self.retrying = false;
        self.blocked = match &status {
            Status::Failed(error @ (Failure::Authorization | Failure::Verification)) => {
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
                let (status, reward) = self
                    .day
                    .checked_sub(offset)
                    .and_then(|day| self.entries.get(&day))
                    .map_or_else(
                        || ("未检查".to_owned(), "未知".to_owned()),
                        |status| (status.status_text().to_owned(), status.reward_text()),
                    );
                Some(CalendarDay {
                    date: date.to_string(),
                    status,
                    reward,
                    today: offset == 0,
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
    today: bool,
}

/// Plain read model for the community sign-in card and seven-day calendar.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct CommunityCardState {
    pub(crate) visible: bool,
    pub(crate) status_label: String,
    pub(crate) reward_label: String,
    pub(crate) notice: Option<Notice>,
    pub(crate) needs_renewal: bool,
    pub(crate) retry_label: Option<String>,
    pub(crate) days: Vec<CommunityDayState>,
}

/// One calendar row in the community sign-in read model.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct CommunityDayState {
    pub(crate) date: String,
    pub(crate) status: String,
    pub(crate) reward: String,
    pub(crate) today: bool,
}

const CALENDAR_DATE_WIDTH: f32 = 144.0;
const CALENDAR_STATUS_WIDTH: f32 = 88.0;

fn calendar_header() -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap_2()
        .px(px(12.0))
        .py(px(8.0))
        .bg(TABLE_HEADER)
        .child(calendar_header_cell("北京日期", CALENDAR_DATE_WIDTH))
        .child(calendar_header_cell("签到状态", CALENDAR_STATUS_WIDTH))
        .child(
            meta_text("当日奖励")
                .flex_1()
                .min_w(px(0.0))
                .font_weight(FontWeight::SEMIBOLD),
        )
}

fn calendar_header_cell(label: &'static str, width: f32) -> impl IntoElement {
    meta_text(label)
        .w(px(width))
        .min_w(px(0.0))
        .flex_shrink(1.0)
        .font_weight(FontWeight::SEMIBOLD)
}

fn calendar_row_view(day: &CalendarDay) -> View {
    let row_id = format!("community-sign-in-day-{}", day.date);
    let date = view()
        .w(px(CALENDAR_DATE_WIDTH))
        .min_w(px(0.0))
        .flex_shrink(1.0)
        .flex_row()
        .items_center()
        .gap_1()
        .child(tabular_value(day.date.clone()));
    let date = if day.today {
        date.child(quiet_badge("今日"))
    } else {
        date
    };
    view()
        .test_id(&row_id)
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap_2()
        .px(px(12.0))
        .py(px(8.0))
        .child(date)
        .child(
            tabular_value(day.status.clone())
                .w(px(CALENDAR_STATUS_WIDTH))
                .min_w(px(0.0))
                .flex_shrink(1.0),
        )
        .child(tabular_value(day.reward.clone()).flex_1().min_w(px(0.0)))
}

/// Owns the live community sign-in state shared by the community page and home summary.
#[derive(Clone)]
pub(crate) struct CommunitySignIn {
    account: Memo<Option<VerifiedAccount>>,
    calendar: Signal<Calendar>,
    retry: Signal<Option<u64>>,
    needs_renewal: Memo<bool>,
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
                ..Calendar::default()
            });
            spawn(run(
                db.clone(),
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
        self.calendar.with(Calendar::reward_label)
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
        CommunityCardState {
            visible: true,
            status_label: calendar.with(Calendar::status_label),
            reward_label: calendar.with(Calendar::reward_label),
            notice: calendar.with(Calendar::notice),
            needs_renewal: self.needs_renewal.get(),
            retry_label: calendar.with(|calendar| calendar.retry_label().map(str::to_owned)),
            days: calendar
                .with(Calendar::calendar_days)
                .into_iter()
                .map(|day| CommunityDayState {
                    date: day.date,
                    status: day.status,
                    reward: day.reward,
                    today: day.today,
                })
                .collect(),
        }
    }

    /// Requests one manual retry or reward-delivery check for today.
    pub(crate) fn retry(&self) {
        let Some(day) = self
            .calendar
            .with_untracked(|calendar| calendar.retry_label().map(|_| calendar.day))
        else {
            return;
        };
        self.calendar.update(|calendar| {
            calendar.retrying = true;
        });
        self.retry.set(Some(day));
    }

    /// Renders the full community sign-in controls for the account page.
    #[expect(
        clippy::too_many_lines,
        reason = "renders the community sign-in card and disclosure calendar at one shared site"
    )]
    pub(crate) fn controls(&self) -> (impl IntoElement, impl IntoElement) {
        let account = self.account;
        let calendar = self.calendar;
        let retry = self.retry;
        let needs_renewal = self.needs_renewal;
        let supported = self.supported;
        let visible = move || supported && account.get().is_some();
        let today = when(visible, move || {
            view().test_id("community-sign-in-today").child(
                card_surface()
                    .child(
                        view()
                            .w_full()
                            .min_w(px(0.0))
                            .flex_row()
                            .flex_wrap()
                            .items_baseline()
                            .gap_2()
                            .child(card_heading("社区签到"))
                            .child(meta_text("米游社社区 · 米游币奖励")),
                    )
                    .child(
                        control_text(move || calendar.with(Calendar::status_label))
                            .tabular_nums()
                            .test_id("community-sign-in-status"),
                    )
                    .child(dynamic(move || {
                        calendar.with(Calendar::notice).map(|notice| {
                            notice_banner_with_id("community-sign-in-notice", &notice)
                        })
                    }))
                    .child(property_line("今日奖励", move || {
                        calendar.with(Calendar::reward_label)
                    }))
                    .child(property_line("时区", "北京时间（UTC+08:00）"))
                    .child(
                        view()
                            .w_full()
                            .min_w(px(0.0))
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(dynamic(move || {
                                if needs_renewal.get() {
                                    return Some(
                                        meta_text("请在页面上方点击「重新扫码续期」完成续期。")
                                            .into_element(),
                                    );
                                }
                                calendar
                                    .with(|calendar| {
                                        calendar.retry_label().map(|label| (calendar.day, label))
                                    })
                                    .map(|(day, label)| {
                                        button(label, move || {
                                            calendar.update(|calendar| {
                                                calendar.retrying = true;
                                            });
                                            retry.set(Some(day));
                                        })
                                        .into_element()
                                    })
                            })),
                    ),
            )
        });
        let calendar_open = signal(false);
        let history = when(visible, move || {
            view()
                .test_id("community-sign-in-history")
                .w_full()
                .min_w(px(0.0))
                .child(disclosure_section_with(
                    DisclosureProps {
                        toggle_test_id: "community-sign-in-calendar-toggle",
                        content_test_id: "community-sign-in-calendar-content",
                        title: "本月签到日历与奖励".into(),
                        summary: Some("近七个北京日期 · UTC+08:00".into()),
                        default_open: false,
                    },
                    calendar_open,
                    move || {
                        view()
                            .test_id("community-sign-in-calendar")
                            .w_full()
                            .min_w(px(0.0))
                            .flex_col()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(BORDER)
                            .overflow_hidden()
                            .child(calendar_header())
                            .child(hairline())
                            .child(dynamic(move || {
                                let days = calendar.with(Calendar::calendar_days);
                                let mut children = Vec::new();
                                for (index, day) in days.into_iter().enumerate() {
                                    if index > 0 {
                                        children.push(hairline().into_element());
                                    }
                                    children.push(calendar_row_view(&day).into_element());
                                }
                                view().w_full().min_w(px(0.0)).children(children)
                            }))
                    },
                ))
        });
        (today, history)
    }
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
        return Err(Failure::Authorization);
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
                Some(Failure::Authorization) => false,
                Some(Failure::Verification) => trigger.manual(),
                _ => {
                    trigger.startup()
                        || trigger.new_day()
                        || trigger.resumed()
                        || trigger.manual()
                        || matches!(calendar.today(), Status::Pending)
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
                    calendar.notice = Some(Notice::warning(
                        "今日已签到，但奖励领取状态检查未完成；稍后会自动重试。",
                    ));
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
        assert_eq!(calendar.retry_label(), Some("重试社区签到"));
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
