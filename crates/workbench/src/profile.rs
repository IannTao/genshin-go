//! Character roster and growth calculation panels scoped to the active game UID.

use crate::error_text::{danger, notice_banner};
use chrono::{DateTime, FixedOffset, Utc};
use genshin_go_ui::components::{
    action_button, empty_state, primary_button, segment_button, segmented_control,
};
use genshin_go_ui::spacing::RADIUS_CONTROL;
use genshin_go_ui::tokens::{BORDER, CARD};
use genshin_go_ui::typography::control_text;
use nsh_core::prelude::*;
use std::rc::Rc;

pub use genshin_go_core::model::{Profile, VerifiedAccount, validate_uid};

#[cfg(test)]
mod tests;

/// Profile-page snapshots older than this carry the stale badge.
pub(crate) const STALE_AFTER_MS: i64 = 24 * 60 * 60 * 1000;
const DISPLAY_OFFSET_SECONDS: i32 = 8 * 3600;

/// Player-facing snapshot timestamp shared by the roster and growth panels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SnapshotTime {
    /// Time rendered in the documented display timezone: `YYYY-MM-DD HH:mm（UTC+8）`.
    pub(crate) display: String,
    /// Relative age such as `3 小时前` or `1 年前`.
    pub(crate) relative: String,
    /// Whether the snapshot exceeds [`STALE_AFTER_MS`].
    pub(crate) stale: bool,
}

/// Formats one profile-page snapshot timestamp in UTC+8 with relative age and staleness.
pub(crate) fn snapshot_time(ms: i64) -> Option<SnapshotTime> {
    snapshot_time_at(ms, Utc::now().timestamp_millis())
}

/// Parses an RFC3339 capture timestamp and formats it with the profile snapshot rule.
pub(crate) fn snapshot_time_from_raw(raw: &str) -> Option<SnapshotTime> {
    let ms = DateTime::parse_from_rfc3339(raw.trim())
        .ok()?
        .timestamp_millis();
    snapshot_time(ms)
}

pub(crate) fn snapshot_time_at(ms: i64, now_ms: i64) -> Option<SnapshotTime> {
    let offset = FixedOffset::east_opt(DISPLAY_OFFSET_SECONDS)?;
    let time = DateTime::from_timestamp_millis(ms)?.with_timezone(&offset);
    let age_ms = now_ms.saturating_sub(ms);
    Some(SnapshotTime {
        display: format!("{}（UTC+8）", time.format("%Y-%m-%d %H:%M")),
        relative: relative_age(age_ms),
        stale: age_ms >= STALE_AFTER_MS,
    })
}

fn relative_age(age_ms: i64) -> String {
    let seconds = age_ms.max(0) / 1000;
    if seconds < 60 {
        "刚刚".to_owned()
    } else if seconds < 3_600 {
        format!("{} 分钟前", seconds / 60)
    } else if seconds < 86_400 {
        format!("{} 小时前", seconds / 3_600)
    } else {
        let days = seconds / 86_400;
        if days < 30 {
            format!("{days} 天前")
        } else if days < 365 {
            format!("{} 个月前", days / 30)
        } else {
            format!("{} 年前", days / 365)
        }
    }
}

pub(crate) struct ProfilePanels {
    pub(crate) roster: Box<dyn FnOnce() -> View>,
    pub(crate) growth: Box<dyn FnOnce() -> View>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProfileTab {
    Roster,
    Growth,
}

#[derive(Clone, Copy)]
struct ProfileTabMeta {
    test_id: &'static str,
    panel_test_id: &'static str,
    label: &'static str,
}

impl ProfileTab {
    const ALL: [Self; 2] = [Self::Roster, Self::Growth];

    fn meta(self) -> ProfileTabMeta {
        match self {
            Self::Roster => ProfileTabMeta {
                test_id: "profile-tab-roster",
                panel_test_id: "profile-roster-panel",
                label: "已拥有角色",
            },
            Self::Growth => ProfileTabMeta {
                test_id: "profile-tab-growth",
                panel_test_id: "profile-growth-panel",
                label: "养成计划",
            },
        }
    }
}

pub(crate) fn spaces(
    profile: Signal<Profile>,
    load_error: Option<String>,
    panels: Option<ProfilePanels>,
    open_account: &Rc<dyn Fn()>,
) -> impl IntoElement {
    let switch_account = Rc::clone(open_account);
    view()
        .gap_3()
        .child(load_error.map(|error| notice_banner(&danger(error))))
        .child(dynamic(move || {
            let open_switch = Rc::clone(&switch_account);
            profile.get().active_uid.map_or_else(
                || {
                    empty_state(
                        "请先在账号管理中选择游戏 UID",
                        "切换或创建游戏 UID 数据空间后，可在此查看已拥有角色与养成计划。",
                        Some(primary_button("前往账号管理", move || open_switch())),
                    )
                    .test_id("profile-empty-state")
                    .into_element()
                },
                |uid| {
                    let open_switch = Rc::clone(&switch_account);
                    view()
                        .test_id("profile-uid-strip")
                        .w_full()
                        .min_w(px(0.0))
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .rounded(px(RADIUS_CONTROL))
                        .bg(CARD)
                        .border_1()
                        .border_color(BORDER)
                        .child(
                            view()
                                .test_id("profile-active-uid")
                                .child(control_text(format!("当前游戏 UID：{uid}")).tabular_nums()),
                        )
                        .child(action_button("切换游戏 UID", move || open_switch()))
                        .into_element()
                },
            )
        }))
        .child(panels.map(|p| {
            genshin_go_ui::keyboard::with_scope(
                move || profile.get_untracked().active_uid.is_some(),
                move || {
                    view()
                        .style_when(move || profile.get().active_uid.is_none(), Styled::hidden)
                        .child(profile_tabs(p))
                },
            )
        }))
}

fn profile_tabs(panels: ProfilePanels) -> View {
    let tab = signal(ProfileTab::Roster);
    let tabs = segmented_control(ProfileTab::ALL.into_iter().map(|target| {
        let meta = target.meta();
        segment_button(
            meta.test_id,
            meta.label,
            move || tab.get() == target,
            move || tab.set(target),
        )
    }));
    view()
        .gap_3()
        .child(tabs)
        .child(tab_panel(tab, ProfileTab::Roster, panels.roster))
        .child(tab_panel(tab, ProfileTab::Growth, panels.growth))
}

fn tab_panel(
    tab: Signal<ProfileTab>,
    target: ProfileTab,
    build: Box<dyn FnOnce() -> View>,
) -> View {
    genshin_go_ui::keyboard::with_scope(
        move || tab.get_untracked() == target,
        || {
            view()
                .test_id(target.meta().panel_test_id)
                .style_when(move || tab.get() != target, Styled::hidden)
                .child(build())
        },
    )
}
