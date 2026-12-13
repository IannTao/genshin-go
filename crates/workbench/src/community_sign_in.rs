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
//!   明确状态（`未知` / `不可用`），不以任务定义的数量回填，也不显示 0。
//!
//! [T13 验证记录]: ../../../docs/validation/t13.md
use crate::{
    launcher::MiyoushePort,
    local_db::{CommunityGrant, GrantScope, LocalDb},
    profile::{Profile, VerifiedAccount},
};
use genshin_go_ui::components::{
    alert_banner_with_id, button, card_heading, card_surface, hairline, property_line, quiet_badge,
};
use genshin_go_ui::tokens::{BORDER, TABLE_HEADER, Tone};
use genshin_go_ui::typography::{control_text, meta_text, muted_text, tabular_value};
use nsh_core::{
    element::{AnyElement, Memo, computed, effect, timer},
    prelude::*,
};
use std::{
    collections::BTreeMap, fmt, future::Future, pin::Pin, rc::Rc, sync::Arc, time::Duration,
};

/// Opaque handle verifying that the bound authorization revision is still current.
#[derive(Clone)]
pub struct AuthGuard(Arc<dyn Fn() -> Result<bool, String> + Send + Sync>);

impl AuthGuard {
    pub(crate) fn new(check: impl Fn() -> Result<bool, String> + Send + Sync + 'static) -> Self {
        Self(Arc::new(check))
    }

    /// Checks synchronously whether the bound [`VerifiedAccount`] still matches local storage.
    pub fn is_current(&self) -> Result<bool, String> {
        (self.0)()
    }

    /// Runs [`Self::is_current`] on a blocking worker thread between remote HTTP requests.
    #[cfg(target_os = "windows")]
    pub async fn is_current_async(&self) -> Result<bool, String> {
        let guard = self.clone();
        tokio::task::spawn_blocking(move || guard.is_current())
            .await
            .map_err(|_| "无法核验本机签到授权".to_owned())?
    }
}

/// Request passed across [`MiyoushePort::community_sign_in`] with loaded credentials and revision guard.
pub struct SignInRequest {
    /// Verified account whose daily sign-in is being checked or submitted.
    pub account: VerifiedAccount,
    /// Decrypted credentials and device identifier loaded from [`LocalDb`].
    pub grant: CommunityGrant,
    /// Expected Beijing calendar day as days since the Unix epoch.
    pub day: u64,
    /// Whether submitting sign-in is permitted when today is not yet signed.
    pub allow_submission: bool,
    /// Revision check run before HTTP submission.
    pub auth_guard: AuthGuard,
}

impl fmt::Debug for SignInRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignInRequest")
            .field("account", &self.account)
            .field("grant", &self.grant)
            .field("day", &self.day)
            .field("allow_submission", &self.allow_submission)
            .field("auth_guard", &"[guard]")
            .finish()
    }
}

/// Represents one clock sample for community sign-in.
#[derive(Clone, Copy)]
pub struct Clock {
    /// Identifies the current Beijing calendar date as days since the Unix epoch.
    pub day: u64,
    /// Counts the time the system has spent suspended since boot.
    pub suspended: Duration,
}

/// Describes the day's completed community sign-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Completion {
    /// Indicates that the launcher completed sign-in.
    Signed,
    /// Indicates that sign-in was already complete.
    AlreadySigned,
}

/// Describes the reward associated with one community sign-in day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reward {
    /// Contains the point currency name reported by the mission definition.
    pub name: String,
    /// Contains the confirmed point amount from the mission definition.
    pub count: u64,
}

impl Reward {
    /// Returns the amount followed by the currency name, for example `30 米游币`.
    #[must_use]
    pub fn label(&self) -> String {
        format!("{} {}", self.count, self.name)
    }
}

/// Describes the confirmed sign-in and its reward status for the checked day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignInResult {
    /// Indicates how sign-in completed.
    pub completion: Completion,
    /// Indicates whether the service confirmed that the award was received.
    pub reward_claimed: bool,
    /// Contains the reward when both the task state and definition are available.
    pub reward: Option<Reward>,
}

/// Describes a community sign-in failure and its recovery path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Indicates that the service request timed out.
    Timeout,
    /// Indicates that the saved authorization requires a new scan.
    Authorization,
    /// Indicates that the service requires manual verification.
    Verification,
    /// Contains a displayable error for other failures.
    Other(String),
}

/// Represents a community sign-in check at the application boundary.
pub type Operation = Pin<Box<dyn Future<Output = Result<SignInResult, Failure>>>>;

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
            Self::Failed(Failure::Authorization) => "社区签到：失败，签到授权不可用，请重新扫码",
            Self::Failed(Failure::Verification) => "社区签到：失败，请在米游社完成验证或签到后重试",
            Self::Failed(Failure::Other(message)) => return format!("社区签到：失败，{message}"),
        }
        .into()
    }

    fn reward_label(&self) -> String {
        match self {
            Self::Pending => "待处理".into(),
            Self::Failed(_) => "失败".into(),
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
            Self::Failed(_) => "不可用".into(),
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
    notice: Option<String>,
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

    fn notice(&self) -> Option<String> {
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
        let supported = miyoushe.community_clock().is_some();
        let visible = move || supported && account.get().is_some();
        let needs_renewal = computed(move || visible() && calendar.with(Calendar::needs_renewal));
        let watch_remote = Rc::clone(miyoushe);
        effect(move || {
            let Some(account) = account.get() else { return };
            let Some(clock) = watch_remote.community_clock() else {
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
                clock,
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

    /// Renders the full community sign-in controls for the community page.
    pub(crate) fn controls(
        &self,
        renew_button: impl Fn(&str) -> AnyElement + Clone + 'static,
    ) -> (impl IntoElement, impl IntoElement) {
        let account = self.account;
        let calendar = self.calendar;
        let retry = self.retry;
        let needs_renewal = self.needs_renewal;
        let supported = self.supported;
        let visible = move || supported && account.get().is_some();
        let today = when(visible, move || {
            let renew_button = renew_button.clone();
            view().test_id("community-sign-in-today").child(
                card_surface()
                    .child(card_heading("社区签到（米游币）"))
                    .child(
                        control_text(move || calendar.with(Calendar::status_label))
                            .tabular_nums()
                            .test_id("community-sign-in-status"),
                    )
                    .child(dynamic(move || {
                        calendar.with(Calendar::notice).map(|notice| {
                            alert_banner_with_id("community-sign-in-notice", Tone::Warning, notice)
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
                            .gap_2()
                            .child(dynamic(move || {
                                if needs_renewal.get() {
                                    return account
                                        .get()
                                        .map(|saved| renew_button(&saved.account_id));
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
        let history = when(visible, move || {
            view().test_id("community-sign-in-history").child(
                card_surface()
                    .gap_1()
                    .child(card_heading("社区签到奖励日历"))
                    .child(muted_text("近七个北京日期 · 北京时间（UTC+08:00）"))
                    .child(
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
                            })),
                    ),
            )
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

async fn run(
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    account: VerifiedAccount,
    mut previous: Clock,
    calendar: Signal<Calendar>,
    retry: Signal<Option<u64>>,
) {
    let mut check = true;
    loop {
        if check {
            let completed = calendar.with_untracked(|calendar| match calendar.today() {
                Status::Complete(result) => Some(result.clone()),
                _ => None,
            });
            if completed.is_none() {
                calendar.update(|calendar| calendar.record(Status::Pending));
            }
            let result = attempt(
                &db,
                miyoushe.as_ref(),
                &account,
                previous.day,
                completed.is_none(),
            )
            .await;
            calendar.update(|calendar| calendar.retrying = false);
            if let Some(result) = result
                && (matches!(result, Err(Failure::Authorization | Failure::Verification))
                    || miyoushe
                        .community_clock()
                        .is_some_and(|now| now.day == previous.day))
            {
                match (result, completed) {
                    (Ok(mut result), previous) => {
                        if let Some(previous) = previous {
                            if result.completion == Completion::AlreadySigned {
                                result.completion = previous.completion;
                            }
                            result.reward_claimed |= previous.reward_claimed;
                            result.reward = previous.reward.or(result.reward);
                        }
                        calendar.update(|calendar| {
                            calendar.notice = None;
                            calendar.record(Status::Complete(result));
                        });
                    }
                    (Err(Failure::Timeout | Failure::Other(_)), Some(_)) => {
                        calendar.update(|calendar| {
                            calendar.notice = Some(
                                "今日已签到，但奖励领取状态检查未完成；稍后会自动重试。".into(),
                            );
                        });
                    }
                    (Err(error), _) => {
                        calendar.update(|calendar| calendar.record(Status::Failed(error)));
                    }
                }
            }
        }

        timer(Duration::from_secs(1)).await;
        let Some(now) = miyoushe.community_clock() else {
            return;
        };
        let new_day = now.day != previous.day;
        if new_day {
            calendar.update(|calendar| calendar.advance(now.day));
        }
        let resumed = now.suspended.saturating_sub(previous.suspended) >= Duration::from_secs(1);
        if resumed {
            previous.suspended = now.suspended;
        }
        previous.day = now.day;
        let requested = retry.get_untracked() == Some(now.day);
        retry.set(None);
        check = calendar.with_untracked(|calendar| {
            let manual = requested && calendar.retry_action_label().is_some();
            match calendar.blocked {
                Some(Failure::Authorization) => false,
                Some(Failure::Verification) => manual,
                _ => new_day || resumed || manual || matches!(calendar.today(), Status::Pending),
            }
        });
    }
}

async fn attempt(
    db: &Result<LocalDb, String>,
    miyoushe: &dyn MiyoushePort,
    account: &VerifiedAccount,
    day: u64,
    allow_submission: bool,
) -> Option<Result<SignInResult, Failure>> {
    for delay in [1, 2] {
        let request = match build_sign_in_request(db, account, day, allow_submission) {
            Ok(request) => request,
            Err(error) => return Some(Err(error)),
        };
        let result = miyoushe.community_sign_in(request).await;
        if result != Err(Failure::Timeout) {
            return Some(result);
        }
        timer(Duration::from_secs(delay)).await;
        if miyoushe.community_clock()?.day != day {
            return None;
        }
    }
    let request = match build_sign_in_request(db, account, day, allow_submission) {
        Ok(request) => request,
        Err(error) => return Some(Err(error)),
    };
    Some(miyoushe.community_sign_in(request).await)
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
                    "不可用".to_owned()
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
        assert_eq!(Status::Failed(Failure::Timeout).reward_text(), "不可用");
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
        assert_eq!(today.reward_text(), "不可用");
        assert!(!calendar.complete());
        assert_eq!(calendar.retry_label(), Some("重试社区签到"));
    }

    #[test]
    fn today_badge_and_calendar_rows_share_the_beijing_day_boundary() {
        let before = Calendar {
            day: crate::miyoushe::beijing_day(57_599),
            ..Calendar::default()
        };
        let before_rows = before.calendar_days();
        assert_eq!(before_rows[0].date, "1970-01-01");
        assert!(before_rows[0].today);
        assert!(!before_rows[1].today);

        let after = Calendar {
            day: crate::miyoushe::beijing_day(57_600),
            ..Calendar::default()
        };
        let after_rows = after.calendar_days();
        assert_eq!(after_rows[0].date, "1970-01-02");
        assert!(after_rows[0].today);
    }
}
