//! Local, machine-wide Genshin playtime tracking and the game-management card.
//!
//! Sessions are independent of any game UID. The tracker samples the local
//! `YuanShen.exe` process and an unbiased monotonic clock, so time spent with
//! the machine suspended is never counted.

#[cfg(test)]
#[path = "playtime/tests.rs"]
mod ui_tests;

use crate::error_text::{Notice, danger, notice_banner_with_id};
use crate::launcher::home_game_bridge::{
    PlaytimeDaySnapshot, PlaytimeSessionSnapshot, PlaytimeSnapshot,
};
use crate::launcher::{DesktopHost, PlaytimeSample};
use crate::local_db::LocalDb;
use chrono::Datelike;
use genshin_go_ui::components::{
    ConfirmDialogProps, DisclosureProps, DotSize, ProgressSize, ProgressTone, StatusTone,
    action_button_with, action_row, card_surface, confirm_dialog, disclosure_section_with,
    hairline, progress_bar, reactive_tone_badge, status_dot,
};
use genshin_go_ui::keyboard::FocusHandle;
use genshin_go_ui::motion;
use genshin_go_ui::tokens::{
    ACCENT, BORDER, BUTTON_PRESS_BG, CARD_HOVER_BG, INK, MUTED_INK, NAV_ACTIVE_BG, SURFACE, Tone,
};
use genshin_go_ui::typography::{
    body_text, card_heading, control_text, eyebrow_text, item_title, meta_text, muted_text,
};
use nsh_core::element::{desktop::on_app_quit, timer};
use nsh_core::prelude::*;
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Sessions shorter than this are discarded when the game exits.
const MIN_ACTIVE_SECONDS: u64 = 10;
/// Flush the live session to SQLite at most this often while the game runs.
const HEARTBEAT_SECONDS: u64 = 60;
/// Number of calendar days in the overview and the daily window.
const DAYS: usize = 7;
/// Number of recent sessions shown in the detail table.
const RECENT_SESSIONS: usize = 20;
/// Minimum width that keeps the session table's three columns readable; narrower
/// panels scroll horizontally instead of wrapping each column character by character.
pub(crate) const SESSIONS_TABLE_MIN_WIDTH: f32 = 420.0;

/// One persisted playtime session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlaytimeRecord {
    /// Local wall-clock start in Unix seconds.
    pub started_at: u64,
    /// Local wall-clock end in Unix seconds.
    pub ended_at: u64,
    /// Effective active seconds, excluding system suspension.
    pub active_seconds: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LiveSession {
    id: i64,
    started_at: u64,
    active: Duration,
    baseline: Duration,
    last_flush_at: u64,
}

impl LiveSession {
    fn advance(&mut self, sample: PlaytimeSample) {
        let delta = sample.active.saturating_sub(self.baseline);
        self.active = self.active.saturating_add(delta);
        self.baseline = sample.active;
    }
}

/// The persisted and live state rendered by the playtime card.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlaytimeBoard {
    sessions: Vec<PlaytimeRecord>,
    live: Option<LiveSession>,
    summary: Summary,
    now: u64,
    offset: i32,
    error: Option<Notice>,
}

impl PlaytimeBoard {
    fn running(&self) -> bool {
        self.live.is_some()
    }

    fn empty(&self) -> bool {
        self.live.is_none() && self.sessions.is_empty()
    }

    fn badge_label(&self) -> String {
        self.live.as_ref().map_or_else(
            || "未运行".into(),
            |live| {
                format!(
                    "游戏中 · 本次已玩 {}",
                    format_duration(live.active.as_secs())
                )
            },
        )
    }

    fn summary_parts(&self) -> (String, Option<String>) {
        match self.live {
            Some(live) => (
                format!("本次已玩 {}", format_duration(live.active.as_secs())),
                Some(format!("累计 {}", self.total_label())),
            ),
            None if self.summary.total == 0 => ("累计游玩 0 分".into(), None),
            None => (
                format!("累计游玩 {}", self.total_label()),
                Some(format!("今日 {}", self.today_label())),
            ),
        }
    }

    fn total_label(&self) -> String {
        format_duration(self.summary.total)
    }

    fn today_label(&self) -> String {
        format_duration(self.summary.today)
    }

    fn week_label(&self) -> String {
        format_duration(self.summary.week)
    }

    fn month_label(&self) -> String {
        format_duration(self.summary.month)
    }

    fn count_label(&self) -> String {
        format!("{} 次", self.summary.count)
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "bar widths are display-only fractions of the largest day"
    )]
    fn days(&self) -> Vec<DayRow> {
        let summary = self.summary;
        let max = summary.days.iter().copied().max().unwrap_or(0);
        let today = local_day(self.now, self.offset);
        (0..DAYS)
            .map(|offset| {
                let day = today - i64::try_from(offset).unwrap_or(0);
                let seconds = summary.days.get(offset).copied().unwrap_or(0);
                DayRow {
                    day,
                    today: offset == 0,
                    seconds,
                    fraction: if max == 0 {
                        0.0
                    } else {
                        seconds as f32 / max as f32
                    },
                }
            })
            .collect()
    }

    fn day(&self, index: usize) -> Option<DayRow> {
        self.days().into_iter().nth(index)
    }

    fn sessions(&self) -> Vec<SessionRow> {
        let mut rows = Vec::with_capacity(RECENT_SESSIONS);
        if let Some(live) = self.live {
            rows.push(SessionRow {
                started_at: live.started_at,
                ended_at: Some(self.now),
                active_seconds: live.active.as_secs(),
                running: true,
                offset: self.offset,
            });
        }
        rows.extend(self.sessions.iter().map(|record| SessionRow {
            started_at: record.started_at,
            ended_at: Some(record.ended_at),
            active_seconds: record.active_seconds,
            running: false,
            offset: self.offset,
        }));
        rows.truncate(RECENT_SESSIONS);
        rows
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Summary {
    total: u64,
    today: u64,
    week: u64,
    month: u64,
    count: u64,
    days: [u64; DAYS],
}

fn summarize(
    sessions: &[PlaytimeRecord],
    live: Option<LiveSession>,
    now: u64,
    offset: i32,
) -> Summary {
    let today = local_day(now, offset);
    let week_start = today - i64::try_from(DAYS).unwrap_or(7) + 1;
    let month_start = month_start_day(today).unwrap_or(today);
    let mut summary = Summary {
        total: 0,
        today: 0,
        week: 0,
        month: 0,
        count: u64::try_from(sessions.len()).unwrap_or(u64::MAX),
        days: [0; DAYS],
    };
    if live.is_some() {
        summary.count = summary.count.saturating_add(1);
    }
    for record in sessions {
        if record.active_seconds < MIN_ACTIVE_SECONDS {
            summary.count = summary.count.saturating_sub(1);
            continue;
        }
        add_segments(&mut summary, record, today, week_start, month_start, offset);
    }
    if let Some(live) = live {
        let record = PlaytimeRecord {
            started_at: live.started_at,
            ended_at: now,
            active_seconds: live.active.as_secs(),
        };
        add_segments(
            &mut summary,
            &record,
            today,
            week_start,
            month_start,
            offset,
        );
    }
    summary
}

fn add_segments(
    summary: &mut Summary,
    record: &PlaytimeRecord,
    today: i64,
    week_start: i64,
    month_start: i64,
    offset: i32,
) {
    for (day, seconds) in split_session(record, offset) {
        summary.total = summary.total.saturating_add(seconds);
        if day == today {
            summary.today = summary.today.saturating_add(seconds);
        }
        if (week_start..=today).contains(&day) {
            let index = usize::try_from(today - day).unwrap_or(0);
            if let Some(slot) = summary.days.get_mut(index) {
                *slot = slot.saturating_add(seconds);
            }
            summary.week = summary.week.saturating_add(seconds);
        }
        if day >= month_start && day <= today {
            summary.month = summary.month.saturating_add(seconds);
        }
    }
}

/// Splits effective seconds across local natural days, proportionally to the
/// overlap of each day with the session's wall-clock interval.
fn split_session(record: &PlaytimeRecord, offset: i32) -> Vec<(i64, u64)> {
    let started_at = record.started_at;
    let ended_at = record.ended_at.max(started_at);
    let active = record.active_seconds;
    if ended_at == started_at {
        return vec![(local_day(started_at, offset), active)];
    }
    let first_day = local_day(started_at, offset);
    let last_day = local_day(ended_at.saturating_sub(1), offset);
    if first_day == last_day || active == 0 {
        return vec![(first_day, active)];
    }
    let wall = ended_at - started_at;
    let mut segments = Vec::new();
    let mut allocated = 0_u64;
    for day in first_day..=last_day {
        let day_start = day.saturating_mul(86_400).saturating_sub(i64::from(offset));
        let day_end = day_start.saturating_add(86_400);
        let overlap_start = i64::try_from(started_at).unwrap_or(i64::MAX).max(day_start);
        let overlap_end = i64::try_from(ended_at).unwrap_or(i64::MAX).min(day_end);
        if overlap_end <= overlap_start {
            continue;
        }
        let overlap = u64::try_from(overlap_end - overlap_start).unwrap_or(wall);
        let seconds = if day == last_day {
            active.saturating_sub(allocated)
        } else {
            active.saturating_mul(overlap) / wall
        };
        allocated = allocated.saturating_add(seconds);
        segments.push((day, seconds));
    }
    if segments.is_empty() {
        segments.push((first_day, active));
    }
    segments
}

fn month_start_day(today: i64) -> Option<i64> {
    let date = chrono::NaiveDate::from_epoch_days(i32::try_from(today).ok()?)?;
    let first = date.with_day(1)?;
    let epoch = chrono::NaiveDate::from_ymd_opt(1970, 1, 1)?;
    Some(first.signed_duration_since(epoch).num_days())
}

fn local_day(seconds: u64, offset: i32) -> i64 {
    (i64::try_from(seconds).unwrap_or(i64::MAX) + i64::from(offset)).div_euclid(86_400)
}

fn current_offset() -> i32 {
    use chrono::Offset;
    chrono::Local::now().offset().fix().local_minus_utc()
}

fn unix_seconds(wall_clock: SystemTime) -> u64 {
    wall_clock
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn format_local(seconds: u64, offset: i32, pattern: &str) -> String {
    let Some(offset) = chrono::FixedOffset::east_opt(offset) else {
        return String::new();
    };
    let Some(time) = chrono::DateTime::from_timestamp(i64::try_from(seconds).unwrap_or(0), 0)
    else {
        return String::new();
    };
    time.with_timezone(&offset).format(pattern).to_string()
}

/// Formats effective seconds for every playtime surface.
///
/// DESIGN.md §06.4 requires the compact `X 小时 Y 分` / `< 1 分` wording.
pub(crate) fn format_duration(seconds: u64) -> String {
    if seconds == 0 {
        return "0 分".into();
    }
    if seconds < 60 {
        return "< 1 分".into();
    }
    let hours = seconds / 3_600;
    let minutes = seconds % 3_600 / 60;
    if hours == 0 {
        format!("{minutes} 分")
    } else {
        format!("{hours} 小时 {minutes} 分")
    }
}

#[derive(Clone, Copy)]
struct DayRow {
    day: i64,
    today: bool,
    seconds: u64,
    fraction: f32,
}

impl DayRow {
    fn label(self) -> String {
        let date = chrono::NaiveDate::from_epoch_days(i32::try_from(self.day).unwrap_or(0));
        let text = date.map_or_else(String::new, |date| {
            format!("{:02}-{:02}", date.month(), date.day())
        });
        if self.today {
            format!("{text}（今天）")
        } else {
            text
        }
    }

    fn duration(self) -> String {
        format_duration(self.seconds)
    }
}

#[derive(Clone, Copy)]
struct SessionRow {
    started_at: u64,
    ended_at: Option<u64>,
    active_seconds: u64,
    running: bool,
    offset: i32,
}

impl SessionRow {
    fn start_label(self) -> String {
        format_local(self.started_at, self.offset, "%Y-%m-%d %H:%M")
    }

    fn end_label(self) -> String {
        if self.running {
            "进行中（实时更新）".into()
        } else {
            self.ended_at.map_or_else(String::new, |ended| {
                format_local(ended, self.offset, "%Y-%m-%d %H:%M")
            })
        }
    }

    fn duration_label(self) -> String {
        let duration = format_duration(self.active_seconds);
        let ended = self.ended_at.unwrap_or(self.started_at);
        let crosses_midnight = local_day(self.started_at, self.offset)
            != local_day(ended.saturating_sub(1), self.offset);
        if crosses_midnight {
            format!("{duration}（跨日拆分统计）")
        } else {
            duration
        }
    }
}

/// Persists sessions and keeps the live sample for one running launcher.
struct Tracker {
    db: Result<LocalDb, String>,
    desktop: Rc<dyn DesktopHost>,
    live: Option<LiveSession>,
    sessions: Vec<PlaytimeRecord>,
    now: u64,
    offset: i32,
    error: Option<Notice>,
}

impl Tracker {
    fn open(db: Result<LocalDb, String>, desktop: Rc<dyn DesktopHost>) -> Self {
        let mut tracker = Self {
            db,
            desktop,
            live: None,
            sessions: Vec::new(),
            now: unix_seconds(SystemTime::now()),
            offset: current_offset(),
            error: None,
        };
        if let Err(error) = &tracker.db {
            tracker.error = Some(danger(error));
        }
        tracker.recover();
        tracker.reload();
        tracker.observe();
        tracker
    }

    /// Closes sessions left open by an abnormal launcher exit without adding
    /// the offline interval, then reloads the persisted history.
    fn recover(&mut self) {
        let Some(db) = self.db.as_ref().ok() else {
            return;
        };
        let open = match db.playtime_open_sessions() {
            Ok(open) => open,
            Err(error) => {
                self.error = Some(danger(error));
                return;
            }
        };
        for session in open {
            let result = if session.active_seconds < MIN_ACTIVE_SECONDS {
                db.playtime_delete(session.id)
            } else {
                let ended = session.last_heartbeat_at.max(session.started_at);
                db.playtime_finish(session.id, ended, session.active_seconds, ended)
            };
            if let Err(error) = result {
                self.error = Some(danger(error));
            }
        }
    }

    fn reload(&mut self) {
        let Some(db) = self.db.as_ref().ok() else {
            return;
        };
        match db.playtime_sessions() {
            Ok(sessions) => {
                self.sessions = sessions
                    .into_iter()
                    .filter(|session| session.active_seconds >= MIN_ACTIVE_SECONDS)
                    .map(|session| PlaytimeRecord {
                        started_at: session.started_at,
                        ended_at: session.ended_at,
                        active_seconds: session.active_seconds,
                    })
                    .collect();
            }
            Err(error) => self.error = Some(danger(error)),
        }
    }

    /// Samples the process and clocks once, updating the live session.
    fn observe(&mut self) {
        let sample = match self.desktop.playtime_sample() {
            Ok(sample) => sample,
            Err(error) => {
                self.error = Some(danger(error));
                return;
            }
        };
        self.error = None;
        self.now = unix_seconds(sample.wall_clock);
        self.offset = current_offset();
        if sample.running {
            if let Some(live) = &mut self.live {
                live.advance(sample);
                if self.now.saturating_sub(live.last_flush_at) >= HEARTBEAT_SECONDS {
                    if let Ok(db) = self.db.as_ref()
                        && let Err(error) =
                            db.playtime_update(live.id, live.active.as_secs(), self.now)
                    {
                        self.error = Some(danger(error));
                    }
                    live.last_flush_at = self.now;
                }
            } else {
                self.start(sample);
            }
        } else if let Some(mut live) = self.live.take() {
            live.advance(sample);
            self.finish(live);
        }
    }

    fn start(&mut self, sample: PlaytimeSample) {
        let started_at = unix_seconds(sample.wall_clock);
        let Some(db) = self.db.as_ref().ok() else {
            return;
        };
        match db.playtime_begin(started_at, started_at) {
            Ok(id) => {
                self.live = Some(LiveSession {
                    id,
                    started_at,
                    active: Duration::ZERO,
                    baseline: sample.active,
                    last_flush_at: started_at,
                });
            }
            Err(error) => self.error = Some(danger(error)),
        }
    }

    fn finish(&mut self, live: LiveSession) {
        let Some(db) = self.db.as_ref().ok() else {
            return;
        };
        let active_seconds = live.active.as_secs();
        let result = if active_seconds < MIN_ACTIVE_SECONDS {
            db.playtime_delete(live.id)
        } else {
            let ended = self.now.max(live.started_at);
            db.playtime_finish(live.id, ended, active_seconds, ended)
        };
        if let Err(error) = result {
            self.error = Some(danger(error));
        }
        self.reload();
    }

    /// Flushes the live session when the launcher closes normally.
    fn flush(&mut self) {
        self.observe();
        let Some(live) = self.live else {
            return;
        };
        if let Some(db) = self.db.as_ref().ok()
            && let Err(error) = db.playtime_update(
                live.id,
                live.active.as_secs(),
                self.now.max(live.last_flush_at),
            )
        {
            self.error = Some(danger(error));
        }
    }

    fn clear(&mut self) {
        let Some(db) = self.db.as_ref().ok() else {
            return;
        };
        if let Err(error) = db.playtime_clear() {
            self.error = Some(danger(error));
            return;
        }
        self.live = None;
        self.sessions.clear();
        self.observe();
    }

    fn board(&self) -> PlaytimeBoard {
        PlaytimeBoard {
            sessions: self.sessions.clone(),
            live: self.live,
            summary: summarize(&self.sessions, self.live, self.now, self.offset),
            now: self.now,
            offset: self.offset,
            error: self.error.clone(),
        }
    }
}

/// Owns playtime tracking for one launcher process and renders its card.
#[derive(Clone)]
pub(crate) struct PlaytimeSession {
    tracker: Rc<RefCell<Tracker>>,
    board: Signal<PlaytimeBoard>,
    confirming_clear: Signal<bool>,
    clear_handle: Signal<Option<FocusHandle>>,
}

impl PlaytimeSession {
    /// Opens persisted history, recovers interrupted sessions, and starts sampling.
    pub(crate) fn new(db: Result<LocalDb, String>, desktop: Rc<dyn DesktopHost>) -> Self {
        let tracker = Rc::new(RefCell::new(Tracker::open(db, desktop)));
        let board = signal(tracker.borrow().board());
        let session = Self {
            tracker,
            board,
            confirming_clear: signal(false),
            clear_handle: signal(None),
        };
        let ticking = session.clone();
        spawn(async move {
            loop {
                timer(Duration::from_secs(1)).await;
                ticking.refresh();
            }
        });
        let quitting = session.clone();
        on_app_quit(move || {
            quitting.flush();
            async {}
        });
        session
    }

    fn refresh(&self) {
        self.tracker.borrow_mut().observe();
        self.publish();
    }

    fn flush(&self) {
        self.tracker.borrow_mut().flush();
        self.publish();
    }

    fn clear(&self) {
        self.tracker.borrow_mut().clear();
        self.publish();
    }

    fn publish(&self) {
        let board = self.tracker.borrow().board();
        self.board.set(board);
    }

    fn confirm_clear(&self) {
        if !self.confirming_clear.get_untracked() {
            self.confirming_clear.set(true);
        }
    }

    fn cancel_clear(&self) {
        if self.confirming_clear.get_untracked() {
            self.confirming_clear.set(false);
        }
    }

    fn perform_clear(&self) {
        self.confirming_clear.set(false);
        self.clear();
    }

    /// Projects the current playtime board to the typed TSX bridge shape.
    pub(crate) fn bridge_snapshot(&self) -> PlaytimeSnapshot {
        let board = self.board.get();
        let (summary_first, summary_second) = board.summary_parts();
        let days = board
            .days()
            .into_iter()
            .map(|day| PlaytimeDaySnapshot {
                label: day.label(),
                duration: day.duration(),
                fraction: day.fraction,
                today: day.today,
                has_time: day.seconds > 0,
            })
            .collect();
        let sessions = board
            .sessions()
            .into_iter()
            .map(|row| PlaytimeSessionSnapshot {
                key: format!(
                    "{}-{}-{}",
                    row.started_at,
                    row.ended_at.unwrap_or(row.started_at),
                    row.running
                ),
                start_label: row.start_label(),
                end_label: row.end_label(),
                duration_label: row.duration_label(),
                running: row.running,
            })
            .collect();
        PlaytimeSnapshot {
            supported: true,
            error: board.error.as_ref().map(Notice::snapshot),
            empty: board.empty(),
            running: board.running(),
            badge_label: board.badge_label(),
            summary_first,
            summary_second,
            total_label: board.total_label(),
            today_label: board.today_label(),
            week_label: board.week_label(),
            month_label: board.month_label(),
            count_label: board.count_label(),
            days,
            sessions,
        }
    }

    /// Clears all playtime history and restarts a running session.
    pub(crate) fn bridge_clear(&self) {
        self.perform_clear();
    }

    /// Renders the lightweight home playtime summary shared with the management card.
    pub(crate) fn summary(&self, open: impl Fn() + 'static) -> View {
        let board = self.board;
        let running = move || board.with(PlaytimeBoard::running);
        let press_scale = motion::press_scale();
        let (summary, _) = genshin_go_ui::keyboard::register_button(
            view()
                .test_id("home-playtime-summary")
                .w_full()
                .min_w(px(0.0))
                .px(px(12.0))
                .py(px(4.0))
                .rounded(px(6.0))
                .flex_row()
                .items_center()
                .gap_2()
                .role(AccessibilityRole::Button)
                .cursor_pointer()
                .bg(move || if running() { NAV_ACTIVE_BG } else { SURFACE })
                .border_1()
                .border_color(move || if running() { ACCENT } else { BORDER })
                .transition()
                .duration(motion::duration(motion::PRESS_MS))
                .ease_out()
                .hover(move |style| {
                    style
                        .bg(if running() {
                            NAV_ACTIVE_BG
                        } else {
                            CARD_HOVER_BG
                        })
                        .duration(motion::duration(motion::MICRO_MS))
                })
                .active(move |style| {
                    style
                        .bg(BUTTON_PRESS_BG)
                        .scale(press_scale)
                        .duration(motion::duration(motion::PRESS_MS))
                })
                .disabled_style(|style| style.opacity(0.5))
                .child(when(running, || {
                    status_dot(DotSize::Medium, StatusTone::Accent).test_id("home-playtime-dot")
                }))
                .child(dynamic(move || {
                    let (first, second) = board.with(PlaytimeBoard::summary_parts);
                    let mut text_row = view()
                        .test_id("home-playtime-text")
                        .flex_1()
                        .min_w(px(0.0))
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            meta_text(first)
                                .tabular_nums()
                                .text_color(move || if running() { ACCENT } else { MUTED_INK })
                                .style_when(running, |style| style.font_weight(FontWeight::BOLD)),
                        );
                    if let Some(second) = second {
                        text_row =
                            text_row.child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(meta_text("·").text_color(move || {
                                        if running() { ACCENT } else { MUTED_INK }
                                    }))
                                    .child(
                                        meta_text(second)
                                            .tabular_nums()
                                            .text_color(
                                                move || {
                                                    if running() { ACCENT } else { MUTED_INK }
                                                },
                                            )
                                            .style_when(running, |style| {
                                                style.font_weight(FontWeight::BOLD)
                                            }),
                                    ),
                            );
                    }
                    text_row
                })),
            Rc::new(open),
            None,
        );
        summary
    }

    /// Renders the complete game-management playtime card.
    pub(crate) fn section(&self) -> View {
        let board = self.board;
        let details_open = signal(false);
        let dialog_controller = self.clone();
        let dialog_check = self.clone();
        let clearer = self.clone();
        card_surface()
            .test_id("playtime-section")
            .gap(px(12.0))
            .child(card_header(board))
            .child(meta_text(
                "自动记录本机游戏运行时长（自动扣除系统休眠），独立于 UID 数据空间。",
            ))
            .child(dynamic(move || {
                board
                    .with(|board| board.error.clone())
                    .map(|error| notice_banner_with_id("playtime-error", &error))
            }))
            .child(dynamic(move || {
                if board.with(PlaytimeBoard::empty) {
                    None
                } else {
                    Some(metrics_row(board).into_element())
                }
            }))
            .child(dynamic(move || {
                if board.with(PlaytimeBoard::empty) {
                    Some(empty_state().into_element())
                } else {
                    let clearer = clearer.clone();
                    Some(
                        disclosure_section_with(
                            DisclosureProps {
                                toggle_test_id: "playtime-details-toggle",
                                content_test_id: "playtime-details-content",
                                title: "近 7 日统计与游玩记录".into(),
                                summary: None,
                                default_open: false,
                            },
                            details_open,
                            move || {
                                let clear_session = clearer.clone();
                                view()
                                    .w_full()
                                    .min_w(px(0.0))
                                    .gap(px(12.0))
                                    .items_start()
                                    .child(dynamic(move || {
                                        let stacked = window().width.0 < 900.0;
                                        let days = days_panel(board).min_w(px(0.0));
                                        let sessions = sessions_panel(board).min_w(px(0.0));
                                        let days = if stacked {
                                            days.w_full()
                                        } else {
                                            days.flex_1()
                                        };
                                        let sessions = if stacked {
                                            sessions.w_full()
                                        } else {
                                            sessions.flex_1()
                                        };
                                        let history = if stacked {
                                            view().w_full().min_w(px(0.0)).flex_col()
                                        } else {
                                            view().w_full().min_w(px(0.0)).flex_row().flex_wrap()
                                        };
                                        history.gap(px(12.0)).child(days).child(sessions)
                                    }))
                                    .child(hairline())
                                    .child(action_row().child(clear_session.clear_button()))
                            },
                        )
                        .into_element(),
                    )
                }
            }))
            .child(when(
                move || dialog_check.confirming_clear.get(),
                move || clear_confirm_dialog(&dialog_controller),
            ))
    }

    fn clear_button(&self) -> View {
        let board = self.board;
        let session = self.clone();
        let (button, handle) = action_button_with(
            "清空游玩记录",
            move || {
                if !board.with_untracked(PlaytimeBoard::empty) {
                    session.confirm_clear();
                }
            },
            Some(Rc::new(move || !board.with_untracked(PlaytimeBoard::empty))),
        );
        self.clear_handle.set(handle);
        button.test_id("playtime-clear")
    }
}

fn clear_confirm_dialog(session: &PlaytimeSession) -> nsh_core::element::Dialog {
    let cancel = session.clone();
    let accept = session.clone();
    confirm_dialog(
        ConfirmDialogProps {
            dialog_test_id: "playtime-clear-dialog",
            card_test_id: "playtime-clear-card",
            body_test_id: "playtime-clear-body",
            cancel_test_id: "playtime-clear-cancel",
            accept_test_id: "playtime-clear-confirm",
            title: "确认清空全部游玩记录？".into(),
            body: "将永久删除本机保存的所有游玩时长、每日统计与会话明细；若当前正在游戏中，本次计时将从当前时刻重新累计。此操作不影响各游戏 UID 的数据或米游社授权。".into(),
            cancel_label: "取消".into(),
            accept_label: "清空".into(),
            destructive: true,
            restore_to: session.clear_handle.get_untracked(),
        },
        move || cancel.cancel_clear(),
        move || accept.perform_clear(),
    )
}

fn card_header(board: Signal<PlaytimeBoard>) -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(12.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(card_heading("游玩时间"))
                .child(badge(board)),
        )
}

fn metrics_row(board: Signal<PlaytimeBoard>) -> View {
    let metrics = [
        (
            "playtime-metric-total",
            "累计总时长",
            PlaytimeBoard::total_label as fn(&PlaytimeBoard) -> String,
            false,
        ),
        (
            "playtime-metric-today",
            "今日时长",
            PlaytimeBoard::today_label,
            true,
        ),
        (
            "playtime-metric-week",
            "近 7 天时长",
            PlaytimeBoard::week_label,
            false,
        ),
        (
            "playtime-metric-month",
            "本月时长",
            PlaytimeBoard::month_label,
            false,
        ),
        (
            "playtime-metric-count",
            "累计游玩次数",
            PlaytimeBoard::count_label,
            false,
        ),
    ];
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(16.0))
        .children(
            metrics
                .into_iter()
                .map(|(id, label, value, accent)| metric(board, id, label, value, accent)),
        )
}

fn badge(board: Signal<PlaytimeBoard>) -> View {
    reactive_tone_badge(
        move || board.with(PlaytimeBoard::badge_label),
        Some("playtime-badge-text"),
        move || {
            if board.with(PlaytimeBoard::running) {
                Tone::Accent
            } else {
                Tone::Neutral
            }
        },
    )
    .test_id("playtime-badge")
}

fn metric(
    board: Signal<PlaytimeBoard>,
    id: &'static str,
    label: &'static str,
    value: fn(&PlaytimeBoard) -> String,
    accent: bool,
) -> View {
    view()
        .test_id(id)
        .flex_1()
        .min_w(px(112.0))
        .gap(px(2.0))
        .child(meta_text(label))
        .child(
            control_text(move || board.with(value))
                .tabular_nums()
                .test_id(&format!("{id}-value"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if accent { ACCENT } else { INK }),
        )
}

fn days_panel(board: Signal<PlaytimeBoard>) -> View {
    view()
        .test_id("playtime-days")
        .min_w(px(0.0))
        .gap(px(8.0))
        .child(item_title("近 7 天每日时长（按本地自然日）"))
        .children((0..DAYS).map(move |index| day_row(board, index)))
}

fn day_row(board: Signal<PlaytimeBoard>, index: usize) -> View {
    view()
        .test_id(&format!("playtime-day-{index}"))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .child(
            meta_text(move || {
                board.with(|board| board.day(index).map_or_else(String::new, DayRow::label))
            })
            .tabular_nums()
            .test_id(&format!("playtime-day-{index}-label"))
            .w(px(84.0))
            .flex_shrink_0()
            .text_color(move || {
                if board.with(|board| board.day(index).is_some_and(|day| day.today)) {
                    ACCENT
                } else {
                    MUTED_INK
                }
            }),
        )
        .child(
            progress_bar(
                move || board.with(|board| board.day(index).map_or(0.0, |day| day.fraction)),
                ProgressTone::Accent,
                ProgressSize::Regular,
            )
            .flex_1(),
        )
        .child(
            view()
                .w(px(88.0))
                .flex_shrink_0()
                .flex_row()
                .justify_end()
                .child(
                    meta_text(move || {
                        board.with(|board| {
                            board.day(index).map_or_else(String::new, DayRow::duration)
                        })
                    })
                    .tabular_nums()
                    .test_id(&format!("playtime-day-{index}-duration"))
                    .text_color(move || {
                        if board.with(|board| board.day(index).is_some_and(|day| day.seconds > 0)) {
                            ACCENT
                        } else {
                            MUTED_INK
                        }
                    }),
                ),
        )
}

fn sessions_panel(board: Signal<PlaytimeBoard>) -> View {
    let header = view()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .w_full()
        .child(eyebrow_text("开始时间").flex_1())
        .child(eyebrow_text("结束时间").flex_1())
        .child(eyebrow_text("持续时长").w(px(140.0)).flex_shrink_0());
    view()
        .test_id("playtime-sessions")
        .min_w(px(0.0))
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .w_full()
                .child(item_title("近期游玩会话（最近 20 条）"))
                .child(view().flex_1().min_w(px(0.0)))
                .child(eyebrow_text("过滤 < 10 秒瞬时退出 · 每 60 秒自动保存")),
        )
        .child(
            scroll()
                .test_id("playtime-sessions-scroll")
                .horizontal()
                .w_full()
                .child(
                    view()
                        .test_id("playtime-sessions-table")
                        .w_full()
                        .min_w(px(SESSIONS_TABLE_MIN_WIDTH))
                        .gap(px(0.0))
                        .child(header)
                        .child(dynamic(move || {
                            let rows = board.with(PlaytimeBoard::sessions);
                            Some(
                                view()
                                    .gap(px(0.0))
                                    .children(
                                        rows.into_iter()
                                            .enumerate()
                                            .map(|(index, row)| session_row(row, index)),
                                    )
                                    .into_element(),
                            )
                        })),
                ),
        )
}

fn session_row(row: SessionRow, index: usize) -> View {
    let ink = if row.running { ACCENT } else { INK };
    view()
        .test_id(&format!("playtime-session-{index}"))
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .w_full()
        .py(px(4.0))
        .child(
            body_text(row.start_label())
                .tabular_nums()
                .test_id(&format!("playtime-session-{index}-start"))
                .flex_1()
                .min_w(px(0.0))
                .text_color(ink)
                .style_when(
                    move || row.running,
                    |style| style.font_weight(FontWeight::BOLD),
                ),
        )
        .child(
            body_text(row.end_label())
                .tabular_nums()
                .test_id(&format!("playtime-session-{index}-end"))
                .flex_1()
                .min_w(px(0.0))
                .text_color(if row.running { ACCENT } else { MUTED_INK }),
        )
        .child(
            view()
                .w(px(140.0))
                .flex_shrink_0()
                .flex_row()
                .justify_end()
                .child(
                    body_text(row.duration_label())
                        .tabular_nums()
                        .test_id(&format!("playtime-session-{index}-duration"))
                        .text_color(ink),
                ),
        )
}

fn empty_state() -> View {
    view()
        .test_id("playtime-empty")
        .w_full()
        .py(px(20.0))
        .items_center()
        .gap(px(8.0))
        .child(item_title("暂无游玩记录"))
        .child(
            muted_text(
                "启动《原神》（含外部直接启动）后将自动记录时长，不足 10 秒的瞬时退出不计入历史。",
            )
            .test_id("playtime-empty-text"),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_db::TempDb;
    use std::collections::VecDeque;

    struct FakeDesktop {
        samples: RefCell<VecDeque<PlaytimeSample>>,
    }

    impl FakeDesktop {
        fn new(samples: Vec<PlaytimeSample>) -> Self {
            Self {
                samples: RefCell::new(samples.into()),
            }
        }
    }

    impl DesktopHost for FakeDesktop {
        fn playtime_sample(&self) -> Result<PlaytimeSample, String> {
            self.samples
                .borrow_mut()
                .pop_front()
                .ok_or_else(|| "没有更多采样".into())
        }
    }

    fn sample(wall: u64, active: u64, running: bool) -> PlaytimeSample {
        PlaytimeSample {
            running,
            wall_clock: UNIX_EPOCH + Duration::from_secs(wall),
            active: Duration::from_secs(active),
        }
    }

    fn local_timestamp(
        year: i32,
        month: u32,
        day: u32,
        hour: u32,
        minute: u32,
        offset: i32,
    ) -> Result<u64, String> {
        let date = chrono::NaiveDate::from_ymd_opt(year, month, day)
            .ok_or_else(|| "无效日期".to_owned())?;
        let time = date
            .and_hms_opt(hour, minute, 0)
            .ok_or_else(|| "无效时间".to_owned())?;
        u64::try_from(time.and_utc().timestamp() - i64::from(offset))
            .map_err(|_| "时间早于纪元".to_owned())
    }

    #[test]
    fn formats_playtime_durations() {
        assert_eq!(format_duration(0), "0 分");
        assert_eq!(format_duration(1), "< 1 分");
        assert_eq!(format_duration(59), "< 1 分");
        assert_eq!(format_duration(60), "1 分");
        assert_eq!(format_duration(3_599), "59 分");
        assert_eq!(format_duration(3_600), "1 小时 0 分");
        assert_eq!(format_duration(4_020), "1 小时 7 分");
        assert_eq!(format_duration(128 * 3_600 + 35 * 60), "128 小时 35 分");
    }

    #[test]
    fn clearing_playtime_discards_history_and_restarts_the_running_session() -> Result<(), String> {
        let temp = TempDb::open("playtime-clear-running")?;
        let old = temp.playtime_begin(400, 400)?;
        temp.playtime_finish(old, 700, 300, 700)?;
        let desktop = Rc::new(FakeDesktop::new(vec![
            sample(1_000, 1_000, true),
            sample(1_100, 1_100, true),
        ]));
        let mut tracker = Tracker::open(Ok((*temp).clone()), desktop);
        assert_eq!(tracker.sessions.len(), 1);
        let previous_id = tracker.live.ok_or("expected a running session")?.id;

        tracker.clear();

        assert_eq!(tracker.sessions.len(), 0);
        assert_eq!(temp.playtime_sessions()?.len(), 0);
        let live = tracker.live.ok_or("expected a restarted running session")?;
        assert_ne!(live.id, previous_id);
        assert_eq!(live.started_at, 1_100);
        assert_eq!(live.active.as_secs(), 0);
        let open = temp.playtime_open_sessions()?;
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].id, live.id);
        assert_eq!(open[0].started_at, 1_100);
        assert_eq!(open[0].active_seconds, 0);
        Ok(())
    }

    #[test]
    fn clearing_playtime_while_idle_leaves_the_empty_state() -> Result<(), String> {
        let temp = TempDb::open("playtime-clear-idle")?;
        let old = temp.playtime_begin(400, 400)?;
        temp.playtime_finish(old, 700, 300, 700)?;
        let desktop = Rc::new(FakeDesktop::new(vec![
            sample(1_000, 0, false),
            sample(1_000, 0, false),
        ]));

        let mut tracker = Tracker::open(Ok((*temp).clone()), desktop);
        assert_eq!(tracker.sessions.len(), 1);
        tracker.clear();

        assert!(tracker.live.is_none());
        assert_eq!(tracker.sessions.len(), 0);
        assert!(tracker.board().empty());
        assert_eq!(tracker.board().error, None);
        assert_eq!(temp.playtime_sessions()?.len(), 0);
        assert_eq!(temp.playtime_open_sessions()?.len(), 0);
        Ok(())
    }

    #[test]
    fn splits_cross_midnight_sessions_into_local_days() -> Result<(), String> {
        let offset = 8 * 3_600;
        let started = local_timestamp(2026, 12, 2, 23, 10, offset)?;
        let ended = local_timestamp(2026, 12, 3, 1, 5, offset)?;
        let record = PlaytimeRecord {
            started_at: started,
            ended_at: ended,
            active_seconds: ended - started,
        };
        let segments = split_session(&record, offset);
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].1, 50 * 60);
        assert_eq!(segments[1].1, 65 * 60);
        assert_eq!(segments[0].0 + 1, segments[1].0);
        Ok(())
    }

    #[test]
    fn subtracts_suspended_time_from_the_live_session() -> Result<(), String> {
        let temp = TempDb::open("playtime-suspend")?;
        let desktop = Rc::new(FakeDesktop::new(vec![
            sample(1_000, 5_000, true),
            sample(4_600, 5_005, true),
        ]));
        let mut tracker = Tracker::open(Ok((*temp).clone()), desktop);
        tracker.observe();
        let live = tracker.live.ok_or("expected a live session")?;
        assert_eq!(live.active.as_secs(), 5);
        assert_eq!(tracker.sessions.len(), 0);
        Ok(())
    }

    #[test]
    fn filters_short_sessions_and_keeps_long_ones() -> Result<(), String> {
        let temp = TempDb::open("playtime-filter")?;
        let desktop = Rc::new(FakeDesktop::new(vec![
            sample(1_000, 0, true),
            sample(1_005, 5, false),
            sample(2_000, 5, true),
            sample(2_100, 105, false),
        ]));
        let mut tracker = Tracker::open(Ok((*temp).clone()), desktop);
        tracker.observe();
        assert_eq!(tracker.live, None);
        assert_eq!(tracker.sessions.len(), 0, "a 5 second session is dropped");
        tracker.observe();
        tracker.observe();
        assert_eq!(tracker.sessions.len(), 1);
        assert_eq!(tracker.sessions[0].active_seconds, 100);
        Ok(())
    }

    #[test]
    fn flushes_the_open_session_on_the_sixty_second_heartbeat() -> Result<(), String> {
        let temp = TempDb::open("playtime-heartbeat")?;
        let desktop = Rc::new(FakeDesktop::new(vec![
            sample(1_000, 0, true),
            sample(1_061, 61, true),
        ]));
        let mut tracker = Tracker::open(Ok((*temp).clone()), desktop);
        tracker.observe();
        let open = temp.playtime_open_sessions()?;
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].active_seconds, 61);
        assert_eq!(open[0].last_heartbeat_at, 1_061);
        Ok(())
    }

    #[test]
    fn flushes_the_open_session_when_the_launcher_closes() -> Result<(), String> {
        let temp = TempDb::open("playtime-quit")?;
        let desktop = Rc::new(FakeDesktop::new(vec![
            sample(1_000, 0, true),
            sample(1_020, 20, true),
        ]));
        let mut tracker = Tracker::open(Ok((*temp).clone()), desktop);
        tracker.flush();
        let open = temp.playtime_open_sessions()?;
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].active_seconds, 20);
        assert_eq!(open[0].last_heartbeat_at, 1_020);
        Ok(())
    }

    #[test]
    fn recovers_open_sessions_at_the_last_heartbeat() -> Result<(), String> {
        let temp = TempDb::open("playtime-recover")?;
        let long = temp.playtime_begin(1_000, 1_000)?;
        temp.playtime_update(long, 120, 1_120)?;
        let short = temp.playtime_begin(2_000, 2_000)?;
        temp.playtime_update(short, 5, 2_005)?;
        let desktop = Rc::new(FakeDesktop::new(vec![sample(3_000, 0, false)]));
        let tracker = Tracker::open(Ok((*temp).clone()), desktop);
        assert_eq!(tracker.sessions.len(), 1);
        assert_eq!(tracker.sessions[0].started_at, 1_000);
        assert_eq!(tracker.sessions[0].ended_at, 1_120);
        assert_eq!(tracker.sessions[0].active_seconds, 120);
        Ok(())
    }

    #[test]
    fn summarizes_totals_per_local_day() -> Result<(), String> {
        let offset = 8 * 3_600;
        let today = local_timestamp(2026, 12, 3, 12, 0, offset)?;
        let start = local_timestamp(2026, 12, 2, 23, 10, offset)?;
        let end = local_timestamp(2026, 12, 3, 1, 5, offset)?;
        let record = PlaytimeRecord {
            started_at: start,
            ended_at: end,
            active_seconds: end - start,
        };
        let summary = summarize(&[record], None, today, offset);
        assert_eq!(summary.total, end - start);
        assert_eq!(summary.today, 65 * 60);
        assert_eq!(summary.week, end - start);
        assert_eq!(summary.month, end - start);
        assert_eq!(summary.count, 1);
        assert_eq!(summary.days[0], 65 * 60);
        Ok(())
    }
}
