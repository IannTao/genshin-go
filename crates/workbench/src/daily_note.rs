//! Home real-time daily note state, local snapshot cache, refresh receipts,
//! and display projection for the TSX Home card and detail dialog.

use crate::account_grant::{GrantLoadError, load_verified_web_grant};
use crate::error_text::NoticeSnapshot;
use crate::launcher::MiyoushePort;
use crate::profile::{Profile, VerifiedAccount};
use genshin_go_core::local_db::LocalDb;
use genshin_go_core::miyoushe::daily_note::{DailyNoteFailure, DailyNoteRequest};
use genshin_go_core::model::{
    DailyNoteExpedition, DailyNoteLixing, DailyNoteProgress, DailyNoteSnapshot,
    DailyNoteTransformer,
};
use nsh_core::prelude::*;
use std::{cell::RefCell, rc::Rc};

const LIXING_PLACEHOLDER: &str = "—";

/// One refresh receipt consumed by the topbar notification center.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DailyNoteReceiptSnapshot {
    /// Semantic tone: `accent`, `warning` or `danger`.
    pub tone: String,
    /// Short notification title.
    pub title: String,
    /// Player-facing notification body.
    pub message: String,
}

/// Resin main metric projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DailyNoteResinSnapshot {
    /// Current resin amount, or `None` when absent.
    pub current: Option<u32>,
    /// Maximum resin capacity, or `None` when absent.
    pub max: Option<u32>,
    /// Clamped progress ratio from 0 to 1.
    pub progress: f64,
    /// Recovery or overflow sentence.
    pub eta: String,
    /// Short recovery clock or stale marker.
    pub eta_short: String,
    /// Whether the high-saturation warning state applies.
    pub warning: bool,
}

/// Expedition row projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DailyNoteExpeditionRowSnapshot {
    /// Number of active expeditions.
    pub current: Option<u32>,
    /// Maximum expedition slots.
    pub max: Option<u32>,
    /// Display text for the row.
    pub value_text: String,
    /// Number of finished expeditions.
    pub finished_count: u32,
    /// Semantic row tone key.
    pub tone: String,
    /// Whether the row carries an alert.
    pub warning: bool,
}

/// Realm currency row projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DailyNoteHomeCoinRowSnapshot {
    /// Current realm currency.
    pub current: Option<u32>,
    /// Maximum realm currency capacity.
    pub max: Option<u32>,
    /// Display text for the row.
    pub value_text: String,
    /// Storage recovery sentence.
    pub eta: String,
    /// Semantic row tone key.
    pub tone: String,
    /// Whether the row carries an alert.
    pub warning: bool,
}

/// Daily commission row projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DailyNoteCommissionRowSnapshot {
    /// Finished commissions.
    pub finished: Option<u32>,
    /// Total commissions.
    pub total: Option<u32>,
    /// Whether the extra reward is confirmed claimed.
    pub extra_received: Option<bool>,
    /// Display text for the row.
    pub value_text: String,
    /// Semantic row tone key.
    pub tone: String,
    /// Whether the row carries an alert.
    pub warning: bool,
}

/// `砺行修远` dual progress row projection; both labels always render and use
/// the neutral `—` placeholder whenever fields are missing.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DailyNoteLixingSnapshot {
    /// Current period progress text.
    pub period_text: String,
    /// Current week progress text.
    pub week_text: String,
}

/// One expedition detail row inside the content dialog.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DailyNoteExpeditionDetailSnapshot {
    /// Zero-based expedition position.
    pub index: u32,
    /// Character display name or positional fallback.
    pub name: String,
    /// Character side avatar URL, when reported.
    pub avatar_url: Option<String>,
    /// Whether this expedition has finished.
    pub finished: bool,
    /// Status badge text.
    pub status_text: String,
    /// Remaining time or finished text.
    pub remain_text: String,
}

/// Detail content dialog projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DailyNoteDetailSnapshot {
    /// Remaining weekly boss discounts.
    pub weekly_boss_remain: Option<u32>,
    /// Weekly boss discount limit.
    pub weekly_boss_max: Option<u32>,
    /// Boss discount counter text.
    pub weekly_boss_text: String,
    /// Boss discount supporting line.
    pub weekly_boss_sub: String,
    /// Transformer status label.
    pub transformer_text: String,
    /// Transformer supporting line.
    pub transformer_sub: String,
    /// Whether the transformer is ready to use.
    pub transformer_ready: bool,
    /// Up to five expedition detail rows.
    pub expeditions: Vec<DailyNoteExpeditionDetailSnapshot>,
}

/// Complete Home daily note card projection.
#[expect(
    clippy::struct_excessive_bools,
    reason = "flat TSX snapshot keeps independent bound, refreshing, stale, retry and renew flags"
)]
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct HomeDailyNoteSnapshot {
    /// Business state: `normal`, `alert`, `unbound` or `degraded`.
    pub state: String,
    /// Whether a `MiYouShe` account is authorized.
    pub account_bound: bool,
    /// Whether a refresh request is currently in flight.
    pub refreshing: bool,
    /// Header badge text.
    pub badge_label: String,
    /// Header badge tone key.
    pub badge_tone: String,
    /// Whether displayed values are a retained cache snapshot.
    pub stale: bool,
    /// Cached snapshot local time label (`HH:mm`).
    pub cached_at_label: String,
    /// Unix seconds of the displayed snapshot, when available.
    pub fetched_at: Option<u64>,
    /// Single degraded-state notice, when applicable.
    pub degraded_notice: Option<NoticeSnapshot>,
    /// Whether the retry refresh action is available.
    pub can_retry: bool,
    /// Whether the renewal route to account management is available.
    pub can_renew: bool,
    /// Label for the account recovery action, when available.
    pub renew_label: String,
    /// Resin main metric.
    pub resin: DailyNoteResinSnapshot,
    /// Expedition row.
    pub expedition: DailyNoteExpeditionRowSnapshot,
    /// Realm currency row.
    pub home_coin: DailyNoteHomeCoinRowSnapshot,
    /// Daily commission row.
    pub commission: DailyNoteCommissionRowSnapshot,
    /// Permanent `砺行修远` dual progress row.
    pub lixing: DailyNoteLixingSnapshot,
    /// Detail dialog content.
    pub detail: DailyNoteDetailSnapshot,
    /// Latest refresh receipt for the notification center.
    pub receipt: Option<DailyNoteReceiptSnapshot>,
    /// Monotonic receipt sequence consumed by the shell observer.
    pub receipt_seq: u32,
}

#[derive(Clone, Default, PartialEq)]
struct DailyNoteState {
    cached: Option<DailyNoteSnapshot>,
    failure: Option<DailyNoteFailure>,
    refreshing: bool,
    receipt: Option<DailyNoteReceiptSnapshot>,
    receipt_seq: u32,
}

impl DailyNoteState {
    fn apply_success(&mut self, snapshot: DailyNoteSnapshot, manual: bool) {
        let hm = format_hm(snapshot.fetched_at);
        let summary = match (snapshot.current_resin, snapshot.max_resin) {
            (Some(current), Some(max)) => format!("已同步原粹树脂 {current}/{max}（{hm}）"),
            _ => format!("已同步实时便签（{hm}）"),
        };
        self.cached = Some(snapshot);
        self.failure = None;
        self.refreshing = false;
        if manual {
            self.bump_receipt(DailyNoteReceiptSnapshot {
                tone: "accent".into(),
                title: "实时便签已刷新".into(),
                message: summary,
            });
        }
    }

    fn apply_failure(&mut self, failure: DailyNoteFailure) {
        self.refreshing = false;
        let (title, message) = failure_receipt(&failure, self.cached.as_ref());
        self.failure = Some(failure);
        self.bump_receipt(DailyNoteReceiptSnapshot {
            tone: "warning".into(),
            title,
            message,
        });
    }

    fn bump_receipt(&mut self, receipt: DailyNoteReceiptSnapshot) {
        self.receipt = Some(receipt);
        self.receipt_seq = self.receipt_seq.wrapping_add(1).max(1);
    }
}

/// Owns the reactive Home daily note snapshot and refresh lifecycle.
#[derive(Clone)]
pub(crate) struct DailyNoteSession {
    owner: Owner,
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    profile: Signal<Profile>,
    state: Signal<DailyNoteState>,
    loaded_key: Rc<RefCell<Option<String>>>,
    generation: Signal<u64>,
}

impl DailyNoteSession {
    /// Creates the shared daily note session and mounts its profile observer.
    pub(crate) fn new(
        db: Result<LocalDb, String>,
        miyoushe: Rc<dyn MiyoushePort>,
        profile: Signal<Profile>,
    ) -> Self {
        let session = Self {
            owner: Owner::current(),
            db,
            miyoushe,
            profile,
            state: signal(DailyNoteState::default()),
            loaded_key: Rc::new(RefCell::new(None)),
            generation: signal(0_u64),
        };
        let watcher = session.clone();
        effect(move || {
            let profile = watcher.profile.get();
            let Some(account) = profile.account else {
                if watcher.loaded_key.borrow_mut().take().is_some() {
                    watcher
                        .generation
                        .update(|value| *value = value.wrapping_add(1));
                    watcher.state.update(|state| {
                        state.cached = None;
                        state.failure = None;
                        state.refreshing = false;
                    });
                }
                return;
            };
            let key = format!(
                "{}:{}:{}",
                account.account_id, account.uid, account.revision
            );
            if watcher.loaded_key.borrow().as_ref() == Some(&key) {
                return;
            }
            *watcher.loaded_key.borrow_mut() = Some(key);
            let cached = watcher
                .db
                .as_ref()
                .ok()
                .and_then(|db| db.load_daily_note_cache(&account.uid).ok().flatten());
            watcher.state.update(|state| {
                state.cached = cached;
                state.failure = None;
                state.refreshing = false;
            });
            watcher.refresh_inner(false);
        });
        session
    }

    /// Triggers one manual refresh request from Home UI controls.
    pub(crate) fn refresh(&self) {
        self.refresh_inner(true);
    }

    /// Projects the current daily note state for the Home bridge snapshot.
    pub(crate) fn snapshot(&self) -> HomeDailyNoteSnapshot {
        let account_bound = self.profile.get().account.is_some();
        project_daily_note(account_bound, &self.state.get())
    }

    fn refresh_inner(&self, manual: bool) {
        if self.state.with_untracked(|state| state.refreshing) {
            return;
        }
        let profile = self.profile.get_untracked();
        let Some(account) = profile.account else {
            return;
        };
        let db = match self.db.as_ref() {
            Ok(db) => db.clone(),
            Err(error) => {
                self.state
                    .update(|state| state.apply_failure(DailyNoteFailure::Other(error.clone())));
                return;
            }
        };
        let request = match build_request(&db, &account) {
            Ok(request) => request,
            Err(failure) => {
                self.state.update(|state| state.apply_failure(failure));
                return;
            }
        };
        self.state.update(|state| state.refreshing = true);
        self.generation
            .update(|value| *value = value.wrapping_add(1));
        let generation = self.generation.get_untracked();
        let this = self.clone();
        let miyoushe = Rc::clone(&self.miyoushe);
        self.owner.run(move || {
            spawn(async move {
                let outcome = miyoushe.fetch_daily_note(request).await;
                if this.generation.get_untracked() != generation {
                    return;
                }
                match outcome {
                    Ok(snapshot) => {
                        if let Ok(db) = this.db.as_ref()
                            && let Err(error) = db.save_daily_note_cache(&snapshot)
                        {
                            log::warn!("保存实时便签缓存失败：{error}");
                        }
                        this.state
                            .update(|state| state.apply_success(snapshot, manual));
                    }
                    Err(failure) => {
                        this.state.update(|state| state.apply_failure(failure));
                    }
                }
            });
        });
    }
}

fn build_request(
    db: &LocalDb,
    account: &VerifiedAccount,
) -> Result<DailyNoteRequest, DailyNoteFailure> {
    let grant = load_verified_web_grant(db, account).map_err(|error| match error {
        GrantLoadError::Database(message) => DailyNoteFailure::Other(message),
        GrantLoadError::Authorization => DailyNoteFailure::Authorization,
    })?;
    Ok(DailyNoteRequest {
        account: account.clone(),
        grant,
    })
}

fn failure_receipt(
    failure: &DailyNoteFailure,
    cached: Option<&DailyNoteSnapshot>,
) -> (String, String) {
    let cached_hm = cached.map(|snapshot| format_hm(snapshot.fetched_at));
    match failure {
        DailyNoteFailure::Verification => (
            "实时便签账号被风控".into(),
            match cached_hm.as_deref() {
                Some(hm) if hm != "—" => format!(
                    "米游社账号触发风控或需要安全验证，已保留 {hm} 同步快照；请在米游社 App 打开实时便签完成验证或重新绑定设备后重试。"
                ),
                _ => "米游社账号触发风控或需要安全验证，请在米游社 App 打开实时便签完成验证或重新绑定设备后重试。".into(),
            },
        ),
        DailyNoteFailure::Authorization => (
            "实时便签授权已失效".into(),
            match cached_hm.as_deref() {
                Some(hm) if hm != "—" => {
                    format!("米游社授权已过期，已保留 {hm} 同步快照；请前往账号管理重新扫码续期。")
                }
                _ => "请前往账号管理重新扫码续期。".into(),
            },
        ),
        DailyNoteFailure::Timeout => (
            "实时便签刷新超时".into(),
            match cached_hm.as_deref() {
                Some(hm) if hm != "—" => {
                    format!("连接米游社实时便签超时，已保留 {hm} 同步快照。")
                }
                _ => "连接米游社实时便签超时，请稍后重试。".into(),
            },
        ),
        DailyNoteFailure::Other(message) => (
            "实时便签刷新失败".into(),
            match cached_hm.as_deref() {
                Some(hm) if hm != "—" => format!("{message}，已保留 {hm} 同步快照。"),
                _ => message.clone(),
            },
        ),
    }
}

fn project_daily_note(account_bound: bool, state: &DailyNoteState) -> HomeDailyNoteSnapshot {
    let cached_hm = state
        .cached
        .as_ref()
        .map_or_else(|| "—".to_owned(), |snapshot| format_hm(snapshot.fetched_at));
    if !account_bound {
        return HomeDailyNoteSnapshot {
            state: "unbound".into(),
            account_bound: false,
            badge_label: "未绑定".into(),
            badge_tone: "neutral".into(),
            cached_at_label: "—".into(),
            lixing: DailyNoteLixingSnapshot {
                period_text: LIXING_PLACEHOLDER.into(),
                week_text: LIXING_PLACEHOLDER.into(),
            },
            receipt: state.receipt.clone(),
            receipt_seq: state.receipt_seq,
            ..HomeDailyNoteSnapshot::default()
        };
    }
    let snapshot = state.cached.as_ref();
    let show_cached = state.failure.is_some() && snapshot.is_some();
    let mut projected = project_ready(snapshot, show_cached);
    projected.account_bound = true;
    projected.stale = show_cached;
    projected.refreshing = state.refreshing;
    projected.cached_at_label.clone_from(&cached_hm);
    projected.fetched_at = snapshot.map(|value| value.fetched_at);
    projected.receipt.clone_from(&state.receipt);
    projected.receipt_seq = state.receipt_seq;
    let has_warning = projected.resin.warning
        || projected.expedition.warning
        || projected.home_coin.warning
        || projected.commission.warning;
    if let Some(failure) = state.failure.as_ref() {
        let hm = cached_hm.clone();
        let (notice_text, tone) = match (failure, snapshot.is_some()) {
            (DailyNoteFailure::Verification, true) => (
                format!(
                    "米游社账号触发风控或需要安全验证，当前显示 {hm} 缓存快照；请在米游社 App 打开实时便签完成验证或重新绑定设备后重试。"
                ),
                "warning",
            ),
            (DailyNoteFailure::Authorization, true) => (
                format!("米游社授权已过期，当前显示 {hm} 缓存快照；请前往账号管理重新扫码续期。"),
                "warning",
            ),
            (_, true) => (
                format!("实时便签刷新失败，当前显示 {hm} 缓存快照。"),
                "warning",
            ),
            (DailyNoteFailure::Authorization, false) => (
                "米游社授权已失效，请前往账号管理重新扫码续期。".to_owned(),
                "warning",
            ),
            (DailyNoteFailure::Verification, false) => (
                "米游社账号触发风控或需要安全验证，请在米游社 App 打开实时便签完成验证或重新绑定设备后重试。".to_owned(),
                "warning",
            ),
            (_, false) => (failure.player_message(), "warning"),
        };
        projected.state = "degraded".into();
        projected.badge_label = if snapshot.is_some() {
            format!("缓存 · {hm}")
        } else {
            "同步失败".into()
        };
        projected.badge_tone = "warning".into();
        projected.degraded_notice = Some(NoticeSnapshot {
            tone: tone.into(),
            message: notice_text,
        });
        projected.can_retry = !state.refreshing;
        projected.can_renew = matches!(
            failure,
            DailyNoteFailure::Authorization | DailyNoteFailure::Verification
        );
        projected.renew_label = match failure {
            DailyNoteFailure::Verification => "重新绑定".into(),
            DailyNoteFailure::Authorization => "前往续期".into(),
            _ => String::new(),
        };
    } else if state.refreshing {
        projected.state = "alert".into();
        projected.badge_label = "同步中…".into();
        projected.badge_tone = "neutral".into();
    } else if has_warning {
        projected.state = "alert".into();
        projected.badge_label = warning_badge_label(&projected).into();
        projected.badge_tone = if projected.resin.warning {
            "danger".into()
        } else {
            "warning".into()
        };
    } else {
        projected.state = "normal".into();
        projected.badge_label = format!("同步于 {cached_hm}");
        projected.badge_tone = "neutral".into();
    }
    projected
}

fn warning_badge_label(projected: &HomeDailyNoteSnapshot) -> &'static str {
    if projected.resin.warning {
        "树脂即将满溢"
    } else if projected.home_coin.warning {
        "洞天财瓮将满"
    } else if projected.expedition.warning {
        "探索派遣可领取"
    } else {
        "委托奖励待领取"
    }
}

fn project_ready(snapshot: Option<&DailyNoteSnapshot>, stale: bool) -> HomeDailyNoteSnapshot {
    let now = snapshot.map_or(0, |value| value.fetched_at);
    let resin = project_resin(snapshot, stale);
    let expedition = project_expedition(snapshot, stale);
    let home_coin = project_home_coin(snapshot, stale);
    let commission = project_commission(snapshot, stale);
    let lixing = project_lixing(snapshot.and_then(|value| value.lixing.as_ref()));
    let detail = project_detail(snapshot, stale);
    HomeDailyNoteSnapshot {
        resin,
        expedition,
        home_coin,
        commission,
        lixing,
        detail,
        cached_at_label: format_hm(now),
        fetched_at: snapshot.map(|value| value.fetched_at),
        ..HomeDailyNoteSnapshot::default()
    }
}

fn project_resin(snapshot: Option<&DailyNoteSnapshot>, stale: bool) -> DailyNoteResinSnapshot {
    let Some(snapshot) = snapshot else {
        return DailyNoteResinSnapshot {
            eta: "—".into(),
            eta_short: "—".into(),
            ..DailyNoteResinSnapshot::default()
        };
    };
    let current = snapshot.current_resin;
    let max = snapshot.max_resin;
    let recovery = snapshot.resin_recovery_time;
    let progress = match (current, max) {
        (Some(current), Some(max)) if max > 0 => {
            0.0_f64.max((f64::from(current.min(max)) / f64::from(max)).min(1.0))
        }
        _ => 0.0,
    };
    let full = matches!((current, max), (Some(cur), Some(limit)) if cur >= limit && limit > 0);
    let near_full = !stale
        && !full
        && matches!(
            (current, max),
            (Some(cur), Some(limit)) if limit > 0 && u64::from(cur) * 10 >= u64::from(limit) * 9
        )
        || (!stale
            && recovery.is_some_and(|seconds| seconds <= 3_600)
            && !full
            && current.is_some());
    let warning = !stale && (near_full || full);
    let (eta, eta_short) = if stale {
        match recovery {
            Some(seconds) => (
                format!("余 {}", format_duration(seconds)),
                "非实时数据".into(),
            ),
            None => ("—".into(), "非实时数据".into()),
        }
    } else if full {
        ("原粹树脂已满".into(), "已满".into())
    } else {
        match recovery {
            Some(0) => ("即将回满".into(), "即将回满".into()),
            Some(seconds) if warning => (
                format!("{}后溢出", format_duration(seconds)),
                format_fill_clock(snapshot.fetched_at, seconds),
            ),
            Some(seconds) => (
                format!("{}后回满", format_duration(seconds)),
                format_fill_clock(snapshot.fetched_at, seconds),
            ),
            None => ("—".into(), "—".into()),
        }
    };
    DailyNoteResinSnapshot {
        current,
        max,
        progress,
        eta,
        eta_short,
        warning,
    }
}

fn project_expedition(
    snapshot: Option<&DailyNoteSnapshot>,
    stale: bool,
) -> DailyNoteExpeditionRowSnapshot {
    let Some(snapshot) = snapshot else {
        return DailyNoteExpeditionRowSnapshot {
            value_text: "—".into(),
            tone: "ink".into(),
            ..DailyNoteExpeditionRowSnapshot::default()
        };
    };
    let current = snapshot.current_expedition_num;
    let max = snapshot.max_expedition_num;
    let finished_count = snapshot
        .expeditions
        .iter()
        .filter(|expedition| expedition.finished)
        .count();
    let base = match (current, max) {
        (Some(current), Some(max)) => format!("{current}/{max}"),
        _ => "—".into(),
    };
    let warning = !stale && finished_count > 0;
    let value_text = if warning {
        format!("{base} · 可领取")
    } else {
        base
    };
    DailyNoteExpeditionRowSnapshot {
        current,
        max,
        value_text,
        finished_count: u32::try_from(finished_count).unwrap_or(u32::MAX),
        tone: if warning {
            "warning".into()
        } else {
            "ink".into()
        },
        warning,
    }
}

fn project_home_coin(
    snapshot: Option<&DailyNoteSnapshot>,
    stale: bool,
) -> DailyNoteHomeCoinRowSnapshot {
    let Some(snapshot) = snapshot else {
        return DailyNoteHomeCoinRowSnapshot {
            value_text: "—".into(),
            eta: "—".into(),
            tone: "ink".into(),
            ..DailyNoteHomeCoinRowSnapshot::default()
        };
    };
    let current = snapshot.current_home_coin;
    let max = snapshot.max_home_coin;
    let recovery = snapshot.home_coin_recovery_time;
    let full = matches!((current, max), (Some(cur), Some(limit)) if cur >= limit && limit > 0);
    let near_full = !stale
        && matches!(
            (current, max),
            (Some(cur), Some(limit)) if limit > 0 && u64::from(cur) * 10 >= u64::from(limit) * 9
        );
    let warning = !stale && (full || near_full);
    let value_text = match (current, max) {
        (Some(current), Some(max)) if full => format!("{current}/{max} · 已满"),
        (Some(current), Some(max)) if near_full => format!("{current}/{max} · 将满"),
        (Some(current), Some(max)) => format!("{current}/{max}"),
        _ => "—".into(),
    };
    let eta = if stale {
        format!("上次同步 {}", format_hm(snapshot.fetched_at))
    } else if full {
        "已存满".into()
    } else if let Some(seconds) = recovery {
        format!("{}后存满", format_duration(seconds))
    } else {
        "—".into()
    };
    DailyNoteHomeCoinRowSnapshot {
        current,
        max,
        value_text,
        eta,
        tone: if warning {
            "warning".into()
        } else {
            "ink".into()
        },
        warning,
    }
}

fn project_commission(
    snapshot: Option<&DailyNoteSnapshot>,
    stale: bool,
) -> DailyNoteCommissionRowSnapshot {
    let Some(snapshot) = snapshot else {
        return DailyNoteCommissionRowSnapshot {
            value_text: "—".into(),
            tone: "ink".into(),
            ..DailyNoteCommissionRowSnapshot::default()
        };
    };
    let finished = snapshot.finished_task_num;
    let total = snapshot.total_task_num;
    let extra_received = snapshot.is_extra_task_reward_received;
    let (value_text, tone, warning) = if stale {
        let text = match (finished, total) {
            (Some(finished), Some(total)) => format!("已完成 {finished}/{total}"),
            _ => "—".into(),
        };
        (text, "ink".to_owned(), false)
    } else if extra_received == Some(true) {
        ("已全部领取".into(), "positive".to_owned(), false)
    } else if extra_received == Some(false) {
        let text = match (finished, total) {
            (Some(finished), Some(total)) if finished >= total => {
                format!("已完成 {finished}/{total} · 未领")
            }
            (Some(finished), Some(total)) => format!("已完成 {finished}/{total} · 未领"),
            _ => "奖励未领取".into(),
        };
        (text, "warning".to_owned(), true)
    } else {
        let text = match (finished, total) {
            (Some(finished), Some(total)) => format!("已完成 {finished}/{total}"),
            _ => "—".into(),
        };
        (text, "ink".to_owned(), false)
    };
    DailyNoteCommissionRowSnapshot {
        finished,
        total,
        extra_received,
        value_text,
        tone,
        warning,
    }
}

fn project_lixing(lixing: Option<&DailyNoteLixing>) -> DailyNoteLixingSnapshot {
    let period_text = lixing
        .and_then(|value| value.period.as_ref())
        .map_or_else(|| LIXING_PLACEHOLDER.to_owned(), format_progress);
    let week_text = lixing
        .and_then(|value| value.week.as_ref())
        .map_or_else(|| LIXING_PLACEHOLDER.to_owned(), format_progress);
    DailyNoteLixingSnapshot {
        period_text,
        week_text,
    }
}

fn format_progress(progress: &DailyNoteProgress) -> String {
    format!("{}/{}", progress.current, progress.total)
}

fn project_detail(snapshot: Option<&DailyNoteSnapshot>, stale: bool) -> DailyNoteDetailSnapshot {
    let Some(snapshot) = snapshot else {
        return DailyNoteDetailSnapshot {
            weekly_boss_text: "—".into(),
            weekly_boss_sub: "—".into(),
            transformer_text: "—".into(),
            transformer_sub: "—".into(),
            ..DailyNoteDetailSnapshot::default()
        };
    };
    let weekly_boss_remain = snapshot.remain_resin_discount_num;
    let weekly_boss_max = snapshot.resin_discount_num_limit;
    let (weekly_boss_text, weekly_boss_sub) = match (weekly_boss_remain, weekly_boss_max) {
        (Some(remain), Some(max)) => (
            format!("{remain}/{max}"),
            format!("本周剩余 {remain} 次消耗减半"),
        ),
        _ => ("—".into(), "—".into()),
    };
    let (transformer_text, transformer_sub, transformer_ready) = match snapshot.transformer.as_ref()
    {
        None => ("—".into(), "—".into(), false),
        Some(DailyNoteTransformer {
            obtained: false, ..
        }) => ("未获得".into(), "未获得参量质变仪".into(), false),
        Some(transformer) if transformer.reached => {
            ("已就绪".into(), "可使用参量质变仪".into(), true)
        }
        Some(transformer) => {
            let sub = format!("剩余 {}", format_days_hours(transformer.remaining_seconds));
            let sub = if stale {
                format!("{sub}（{} 缓存）", format_hm(snapshot.fetched_at))
            } else {
                sub
            };
            ("冷却中".into(), sub, false)
        }
    };
    let expeditions = snapshot
        .expeditions
        .iter()
        .take(5)
        .enumerate()
        .map(|(index, expedition)| project_expedition_detail(index, expedition, snapshot, stale))
        .collect();
    DailyNoteDetailSnapshot {
        weekly_boss_remain,
        weekly_boss_max,
        weekly_boss_text,
        weekly_boss_sub,
        transformer_text,
        transformer_sub,
        transformer_ready,
        expeditions,
    }
}

fn project_expedition_detail(
    index: usize,
    expedition: &DailyNoteExpedition,
    snapshot: &DailyNoteSnapshot,
    stale: bool,
) -> DailyNoteExpeditionDetailSnapshot {
    let name = expedition
        .name
        .clone()
        .unwrap_or_else(|| format!("派遣 {}", index.saturating_add(1)));
    let status_text = if expedition.finished {
        "可领取".into()
    } else {
        "进行中".into()
    };
    let remain_text = if expedition.finished {
        if stale {
            format!("已完成（{} 缓存）", format_hm(snapshot.fetched_at))
        } else {
            "已完成".into()
        }
    } else {
        match expedition.remained_seconds {
            Some(seconds) => {
                let text = format_duration(seconds);
                if stale {
                    format!("{text}（{} 缓存）", format_hm(snapshot.fetched_at))
                } else {
                    text
                }
            }
            None => "—".into(),
        }
    };
    DailyNoteExpeditionDetailSnapshot {
        index: u32::try_from(index).unwrap_or(u32::MAX),
        name,
        avatar_url: expedition.avatar_side_icon.clone(),
        finished: expedition.finished,
        status_text,
        remain_text,
    }
}

fn format_duration(seconds: u64) -> String {
    let hours = seconds / 3_600;
    let minutes = (seconds % 3_600) / 60;
    if hours > 0 && minutes > 0 {
        format!("{hours} 小时 {minutes} 分")
    } else if hours > 0 {
        format!("{hours} 小时")
    } else if minutes > 0 {
        format!("{minutes} 分")
    } else {
        "< 1 分".into()
    }
}

fn format_days_hours(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    match (days, hours) {
        (0, _) => format_duration(seconds),
        (_, 0) => format!("{days} 天"),
        (_, _) => format!("{days} 天 {hours} 小时"),
    }
}

fn format_hm(unix_seconds: u64) -> String {
    let Ok(seconds) = i64::try_from(unix_seconds) else {
        return "—".into();
    };
    chrono::DateTime::from_timestamp(seconds, 0).map_or_else(
        || "—".into(),
        |time| {
            time.with_timezone(&chrono::Local)
                .format("%H:%M")
                .to_string()
        },
    )
}

fn format_fill_clock(fetched_at: u64, remaining_seconds: u64) -> String {
    let target = fetched_at.saturating_add(remaining_seconds);
    let Ok(seconds) = i64::try_from(target) else {
        return "—".into();
    };
    let Some(time) = chrono::DateTime::from_timestamp(seconds, 0) else {
        return "—".into();
    };
    let now_time = i64::try_from(fetched_at)
        .ok()
        .and_then(|value| chrono::DateTime::from_timestamp(value, 0));
    let target_local = time.with_timezone(&chrono::Local);
    let target_day = target_local.format("%Y-%m-%d").to_string();
    let now_day = now_time.map_or_default(|value| {
        value
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d")
            .to_string()
    });
    let tomorrow = now_time.map_or_default(|value| {
        (value.with_timezone(&chrono::Local) + chrono::Duration::days(1))
            .format("%Y-%m-%d")
            .to_string()
    });
    let clock = target_local.format("%H:%M").to_string();
    if target_day == tomorrow {
        format!("明日 {clock} 回满")
    } else if target_day == now_day {
        format!("{clock} 回满")
    } else {
        format!("{} 回满", target_local.format("%m-%d %H:%M"))
    }
}

#[cfg(all(test, target_os = "windows"))]
mod interface_tests {
    use super::*;
    use crate::launcher::MiyoushePort;
    use genshin_go_core::local_db::TempDb;
    use genshin_go_core::miyoushe::daily_note::DailyNoteOperation;
    use genshin_go_core::model::Authorization;
    use nsh_core::{ApproxTextEngine, Core, element::Root};
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use tokio::sync::{mpsc, oneshot};

    type Command = Box<dyn FnOnce()>;
    type DailyResult = Result<DailyNoteSnapshot, DailyNoteFailure>;

    enum ScriptedReply {
        Ready(Box<DailyResult>),
        Deferred(oneshot::Receiver<DailyResult>),
    }

    fn ready_reply(result: DailyResult) -> ScriptedReply {
        ScriptedReply::Ready(Box::new(result))
    }

    struct ScriptedPort {
        calls: RefCell<Vec<DailyNoteRequest>>,
        replies: RefCell<VecDeque<ScriptedReply>>,
    }

    impl ScriptedPort {
        fn new(replies: Vec<ScriptedReply>) -> Rc<Self> {
            Rc::new(Self {
                calls: RefCell::new(Vec::new()),
                replies: RefCell::new(replies.into()),
            })
        }

        fn call_count(&self) -> usize {
            self.calls.borrow().len()
        }
    }

    impl MiyoushePort for ScriptedPort {
        fn fetch_daily_note(&self, request: DailyNoteRequest) -> DailyNoteOperation {
            self.calls.borrow_mut().push(request);
            let reply = self.replies.borrow_mut().pop_front().unwrap_or_else(|| {
                ready_reply(Err(DailyNoteFailure::Other(
                    "unexpected scripted daily note call".into(),
                )))
            });
            Box::pin(async move {
                match reply {
                    ScriptedReply::Ready(result) => *result,
                    ScriptedReply::Deferred(receiver) => receiver.await.unwrap_or_else(|_| {
                        Err(DailyNoteFailure::Other("scripted reply dropped".into()))
                    }),
                }
            })
        }
    }

    fn deferred_reply() -> (oneshot::Sender<DailyResult>, ScriptedReply) {
        let (sender, receiver) = oneshot::channel();
        (sender, ScriptedReply::Deferred(receiver))
    }

    fn snapshot_with(resin: u32, fetched_at: u64) -> DailyNoteSnapshot {
        DailyNoteSnapshot {
            uid: "123456789".into(),
            current_resin: Some(resin),
            max_resin: Some(200),
            resin_recovery_time: Some(87_360),
            fetched_at,
            ..DailyNoteSnapshot::default()
        }
    }

    thread_local! {
        static PROBE_DB: RefCell<Option<Result<LocalDb, String>>> = const { RefCell::new(None) };
        static PROBE_PORT: RefCell<Option<Rc<ScriptedPort>>> = const { RefCell::new(None) };
        static PROBE_PROFILE: RefCell<Option<Profile>> = const { RefCell::new(None) };
        static PROBE_SIGNAL: RefCell<Option<Signal<Profile>>> = const { RefCell::new(None) };
        static PROBE_SESSION: RefCell<Option<DailyNoteSession>> = const { RefCell::new(None) };
        static PROBE_RX: RefCell<Option<mpsc::UnboundedReceiver<Command>>> =
            const { RefCell::new(None) };
    }

    #[component]
    fn DailyNoteProbe() -> impl IntoElement {
        let db = PROBE_DB
            .with(|slot| slot.borrow_mut().take())
            .unwrap_or_else(|| unreachable!("missing probe database"));
        let port = PROBE_PORT
            .with(|slot| slot.borrow_mut().take())
            .unwrap_or_else(|| unreachable!("missing probe port"));
        let profile = PROBE_PROFILE
            .with(|slot| slot.borrow_mut().take())
            .unwrap_or_else(|| unreachable!("missing probe profile"));
        let receiver = PROBE_RX.with(|slot| slot.borrow_mut().take());
        let profile_signal = signal(profile);
        PROBE_SIGNAL.with(|slot| *slot.borrow_mut() = Some(profile_signal));
        let session = DailyNoteSession::new(db, port as Rc<dyn MiyoushePort>, profile_signal);
        PROBE_SESSION.with(|slot| *slot.borrow_mut() = Some(session));
        spawn(async move {
            let Some(mut receiver) = receiver else {
                return;
            };
            while let Some(command) = receiver.recv().await {
                command();
            }
        });
        view()
    }

    struct Harness {
        core: Core<ApproxTextEngine>,
        session: DailyNoteSession,
        profile: Signal<Profile>,
        port: Rc<ScriptedPort>,
        commands: mpsc::UnboundedSender<Command>,
    }

    impl Harness {
        fn open(db: &TempDb, profile: Profile, replies: Vec<ScriptedReply>) -> Self {
            let port = ScriptedPort::new(replies);
            let (commands, receiver) = mpsc::unbounded_channel::<Command>();
            PROBE_DB.with(|slot| *slot.borrow_mut() = Some(Ok((**db).clone())));
            PROBE_PORT.with(|slot| *slot.borrow_mut() = Some(Rc::clone(&port)));
            PROBE_PROFILE.with(|slot| *slot.borrow_mut() = Some(profile));
            PROBE_RX.with(|slot| *slot.borrow_mut() = Some(receiver));
            PROBE_SIGNAL.with(|slot| *slot.borrow_mut() = None);
            PROBE_SESSION.with(|slot| *slot.borrow_mut() = None);
            let mut core = Core::new(ApproxTextEngine, size(px(200.0), px(200.0)));
            core.mount_root(&Root::of::<DailyNoteProbe>());
            let _ = core.commit();
            core.run_component_tasks();
            let session = PROBE_SESSION
                .with(|slot| slot.borrow_mut().take())
                .unwrap_or_else(|| unreachable!("probe did not create a daily note session"));
            let profile = PROBE_SIGNAL
                .with(|slot| *slot.borrow())
                .unwrap_or_else(|| unreachable!("probe did not create a profile signal"));
            let mut harness = Self {
                core,
                session,
                profile,
                port,
                commands,
            };
            harness.pump();
            harness
        }

        fn run(&mut self, command: impl FnOnce() + 'static) {
            let ran = Rc::new(Cell::new(false));
            let marker = Rc::clone(&ran);
            assert!(
                self.commands
                    .send(Box::new(move || {
                        command();
                        marker.set(true);
                    }))
                    .is_ok()
            );
            for _ in 0..32 {
                self.core.run_component_tasks();
                if ran.get() {
                    break;
                }
            }
            assert!(ran.get(), "test command did not run");
            self.pump();
        }

        fn pump(&mut self) {
            for _ in 0..8 {
                let _ = self.core.commit();
                self.core.run_component_tasks();
            }
        }

        fn snapshot(&mut self) -> HomeDailyNoteSnapshot {
            let output = Rc::new(RefCell::new(None));
            let slot = Rc::clone(&output);
            let session = self.session.clone();
            self.run(move || {
                *slot.borrow_mut() = Some(session.snapshot());
            });
            let value = output.borrow_mut().take();
            value.unwrap_or_else(|| unreachable!("snapshot command produced no value"))
        }

        fn set_profile(&mut self, profile: Profile) {
            let signal = self.profile;
            self.run(move || {
                signal.set(profile);
            });
        }
    }

    fn authorized_db() -> Result<(TempDb, Profile), String> {
        let temp = TempDb::open("genshin-go-daily-note-session")?;
        let profile = temp.save_authorization(
            Authorization {
                account_id: "10001".into(),
                cookie_header: "account_id=10001; cookie_token=secret".into(),
                community_cookie: None,
            },
            "123456789",
            None,
        )?;
        Ok((temp, profile))
    }

    #[test]
    fn daily_note_session_loads_cache_and_persists_successful_refresh() -> Result<(), String> {
        let (temp, profile) = authorized_db()?;
        let cached = snapshot_with(77, 1_700_000_000);
        temp.save_daily_note_cache(&cached)?;
        let (sender, deferred) = deferred_reply();
        let mut harness = Harness::open(&temp, profile, vec![deferred]);
        let loading = harness.snapshot();
        assert_eq!(
            loading.resin.current,
            Some(77),
            "cached snapshot must render while refreshing"
        );
        assert!(loading.refreshing);
        assert_eq!(harness.port.call_count(), 1);
        {
            let calls = harness.port.calls.borrow();
            assert_eq!(calls[0].account.uid, "123456789");
            assert_eq!(
                calls[0].grant.web_cookie,
                "account_id=10001; cookie_token=secret"
            );
        }

        let fresh = snapshot_with(18, 1_700_000_100);
        assert!(sender.send(Ok(fresh.clone())).is_ok());
        harness.pump();
        let loaded = harness.snapshot();
        assert_eq!(loaded.state, "normal");
        assert_eq!(loaded.resin.current, Some(18));
        assert!(!loaded.refreshing);
        assert!(!loaded.stale);
        assert_eq!(
            temp.load_daily_note_cache("123456789")?,
            Some(fresh),
            "successful refresh must persist the snapshot and timestamp"
        );
        Ok(())
    }

    #[test]
    fn daily_note_session_loads_persisted_cache_on_profile_startup() -> Result<(), String> {
        let (temp, profile) = authorized_db()?;
        let cached = snapshot_with(77, 1_700_000_000);
        temp.save_daily_note_cache(&cached)?;
        let (_sender, deferred) = deferred_reply();
        let mut harness = Harness::open(&temp, profile, vec![deferred]);
        let view = harness.snapshot();
        assert_eq!(view.fetched_at, Some(1_700_000_000));
        assert_eq!(view.cached_at_label, format_hm(1_700_000_000));
        assert_eq!(view.resin.current, Some(77));
        Ok(())
    }

    #[test]
    fn daily_note_session_retains_timestamped_cache_when_refresh_fails() -> Result<(), String> {
        let (temp, profile) = authorized_db()?;
        let cached = snapshot_with(77, 1_700_000_000);
        temp.save_daily_note_cache(&cached)?;
        let mut harness = Harness::open(
            &temp,
            profile,
            vec![ready_reply(Err(DailyNoteFailure::Timeout))],
        );
        let failed = harness.snapshot();
        assert_eq!(failed.state, "degraded");
        assert!(failed.stale);
        assert_eq!(failed.resin.current, Some(77));
        assert_eq!(
            failed.badge_label,
            format!("缓存 · {}", format_hm(cached.fetched_at))
        );
        assert!(failed.degraded_notice.as_ref().is_some_and(|notice| {
            notice.message.contains("缓存快照")
                && notice.message.contains(&format_hm(cached.fetched_at))
        }));
        let receipt = failed
            .receipt
            .as_ref()
            .unwrap_or_else(|| panic!("missing failure receipt"));
        assert_eq!(receipt.title, "实时便签刷新超时");
        assert!(receipt.message.contains("已保留"));
        assert_eq!(temp.load_daily_note_cache("123456789")?, Some(cached));
        Ok(())
    }

    #[test]
    fn daily_note_session_discards_out_of_order_response_by_generation() -> Result<(), String> {
        let (temp, profile) = authorized_db()?;
        let (old_sender, old_reply) = deferred_reply();
        let (new_sender, new_reply) = deferred_reply();
        let mut harness = Harness::open(&temp, profile.clone(), vec![old_reply, new_reply]);
        assert_eq!(harness.port.call_count(), 1);

        let signed_out = Profile {
            uids: profile.uids.clone(),
            active_uid: profile.active_uid.clone(),
            account: None,
        };
        harness.set_profile(signed_out);
        harness.set_profile(profile);
        assert_eq!(harness.port.call_count(), 2);

        assert!(
            old_sender
                .send(Ok(snapshot_with(11, 1_700_000_050)))
                .is_ok()
        );
        harness.pump();
        let after_stale = harness.snapshot();
        assert_ne!(after_stale.resin.current, Some(11));
        assert!(after_stale.refreshing);
        assert_eq!(temp.load_daily_note_cache("123456789")?, None);

        assert!(
            new_sender
                .send(Ok(snapshot_with(22, 1_700_000_200)))
                .is_ok()
        );
        harness.pump();
        let after_fresh = harness.snapshot();
        assert_eq!(after_fresh.state, "normal");
        assert_eq!(after_fresh.resin.current, Some(22));
        assert_eq!(
            temp.load_daily_note_cache("123456789")?,
            Some(snapshot_with(22, 1_700_000_200))
        );
        Ok(())
    }

    #[test]
    fn daily_note_session_maps_authorization_verification_timeout_and_private_errors()
    -> Result<(), String> {
        struct Case {
            failure: DailyNoteFailure,
            title: &'static str,
            needle: &'static str,
            can_renew: bool,
            renew_label: &'static str,
        }
        let cases = [
            Case {
                failure: DailyNoteFailure::Authorization,
                title: "实时便签授权已失效",
                needle: "授权已失效",
                can_renew: true,
                renew_label: "前往续期",
            },
            Case {
                failure: DailyNoteFailure::Verification,
                title: "实时便签账号被风控",
                needle: "风控或需要安全验证",
                can_renew: true,
                renew_label: "重新绑定",
            },
            Case {
                failure: DailyNoteFailure::Timeout,
                title: "实时便签刷新超时",
                needle: "超时",
                can_renew: false,
                renew_label: "",
            },
            Case {
                failure: DailyNoteFailure::Other(
                    "米游社实时便签未公开，请在米游社开启实时便签后重试".into(),
                ),
                title: "实时便签刷新失败",
                needle: "未公开",
                can_renew: false,
                renew_label: "",
            },
        ];
        for case in cases {
            let (temp, profile) = authorized_db()?;
            let mut harness =
                Harness::open(&temp, profile, vec![ready_reply(Err(case.failure.clone()))]);
            let view = harness.snapshot();
            assert_eq!(view.state, "degraded", "case {}", case.title);
            assert_eq!(view.badge_label, "同步失败");
            assert_eq!(view.can_renew, case.can_renew, "case {}", case.title);
            assert_eq!(view.renew_label, case.renew_label, "case {}", case.title);
            let notice = view
                .degraded_notice
                .as_ref()
                .unwrap_or_else(|| panic!("missing degraded notice for {}", case.title));
            assert!(
                notice.message.contains(case.needle),
                "case {}: {}",
                case.title,
                notice.message
            );
            let receipt = view
                .receipt
                .as_ref()
                .unwrap_or_else(|| panic!("missing receipt for {}", case.title));
            assert_eq!(receipt.title, case.title);
        }
        Ok(())
    }

    #[test]
    fn daily_note_session_maps_missing_grant_to_authorization_without_remote_call()
    -> Result<(), String> {
        let temp = TempDb::open("genshin-go-daily-note-missing-grant")?;
        let profile = Profile {
            uids: vec!["123456789".into()],
            active_uid: Some("123456789".into()),
            account: Some(VerifiedAccount {
                account_id: "10001".into(),
                uid: "123456789".into(),
                revision: "missing-revision".into(),
            }),
        };
        let mut harness = Harness::open(&temp, profile, Vec::new());
        let view = harness.snapshot();
        assert_eq!(view.state, "degraded");
        assert_eq!(view.renew_label, "前往续期");
        assert_eq!(harness.port.call_count(), 0);
        assert!(
            view.degraded_notice
                .as_ref()
                .is_some_and(|notice| { notice.message.contains("授权已失效") })
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_lixing() -> DailyNoteLixing {
        DailyNoteLixing {
            period: Some(DailyNoteProgress {
                current: 8,
                total: 8,
            }),
            week: Some(DailyNoteProgress {
                current: 5,
                total: 5,
            }),
        }
    }

    fn sample_snapshot() -> DailyNoteSnapshot {
        DailyNoteSnapshot {
            uid: "123456789".into(),
            current_resin: Some(18),
            max_resin: Some(200),
            resin_recovery_time: Some(87_360),
            finished_task_num: Some(4),
            total_task_num: Some(4),
            is_extra_task_reward_received: Some(true),
            remain_resin_discount_num: Some(3),
            resin_discount_num_limit: Some(3),
            current_expedition_num: Some(5),
            max_expedition_num: Some(5),
            expeditions: vec![DailyNoteExpedition {
                avatar_side_icon: Some("https://act-webstatic.mihoyo.com/avatar/1.png".into()),
                name: Some("班尼特".into()),
                finished: false,
                remained_seconds: Some(44_280),
            }],
            current_home_coin: Some(780),
            max_home_coin: Some(2400),
            home_coin_recovery_time: Some(194_400),
            transformer: Some(DailyNoteTransformer {
                obtained: true,
                reached: false,
                remaining_seconds: 4 * 86_400 + 6 * 3_600,
            }),
            lixing: Some(sample_lixing()),
            fetched_at: 1_700_000_000,
        }
    }

    #[test]
    fn projects_normal_state_and_always_renders_lixing() {
        let mut state = DailyNoteState {
            cached: Some(sample_snapshot()),
            ..DailyNoteState::default()
        };
        let projected = project_daily_note(true, &state);
        assert_eq!(projected.state, "normal");
        assert_eq!(projected.lixing.period_text, "8/8");
        assert_eq!(projected.lixing.week_text, "5/5");
        assert_eq!(projected.resin.current, Some(18));
        assert_eq!(projected.resin.max, Some(200));
        assert!(!projected.resin.warning);
        assert_eq!(projected.expedition.value_text, "5/5");
        assert_eq!(projected.home_coin.value_text, "780/2400");
        assert_eq!(projected.commission.value_text, "已全部领取");
        assert!(projected.degraded_notice.is_none());

        state
            .cached
            .as_mut()
            .unwrap_or_else(|| panic!("missing cache"))
            .lixing = None;
        let missing = project_daily_note(true, &state);
        assert_eq!(missing.state, "normal");
        assert_eq!(missing.lixing.period_text, "—");
        assert_eq!(missing.lixing.week_text, "—");
        assert_eq!(missing.lixing.week_text, LIXING_PLACEHOLDER);
    }

    #[test]
    fn projects_high_saturation_warning_and_syncing_state() {
        let mut snapshot = sample_snapshot();
        snapshot.current_resin = Some(194);
        snapshot.resin_recovery_time = Some(2_880);
        snapshot.current_home_coin = Some(2400);
        snapshot.home_coin_recovery_time = Some(0);
        snapshot.finished_task_num = Some(3);
        snapshot.is_extra_task_reward_received = Some(false);
        snapshot.expeditions[0].finished = true;
        let state = DailyNoteState {
            cached: Some(snapshot),
            ..DailyNoteState::default()
        };
        let alert = project_daily_note(true, &state);
        assert_eq!(alert.state, "alert");
        assert!(alert.resin.warning);
        assert_eq!(alert.badge_label, "树脂即将满溢");
        assert_eq!(alert.badge_tone, "danger");
        assert!(alert.home_coin.warning);
        assert_eq!(alert.home_coin.value_text, "2400/2400 · 已满");
        assert_eq!(alert.commission.value_text, "已完成 3/4 · 未领");
        assert!(alert.expedition.warning);
        assert_eq!(alert.expedition.value_text, "5/5 · 可领取");

        let refreshing = DailyNoteState {
            refreshing: true,
            ..state
        };
        let syncing = project_daily_note(true, &refreshing);
        assert_eq!(syncing.state, "alert");
        assert_eq!(syncing.badge_label, "同步中…");
        assert!(syncing.refreshing);
    }

    #[test]
    fn projects_unbound_and_degraded_states_without_fake_zeroes() {
        let unbound = project_daily_note(false, &DailyNoteState::default());
        assert_eq!(unbound.state, "unbound");
        assert_eq!(unbound.badge_label, "未绑定");
        assert_eq!(unbound.lixing.period_text, "—");
        assert_eq!(unbound.lixing.week_text, "—");
        assert!(unbound.degraded_notice.is_none());

        let cached = sample_snapshot();
        let cached_hm = format_hm(cached.fetched_at);
        let mut state = DailyNoteState {
            cached: Some(cached),
            failure: Some(DailyNoteFailure::Verification),
            ..DailyNoteState::default()
        };
        let degraded = project_daily_note(true, &state);
        assert_eq!(degraded.state, "degraded");
        assert!(degraded.stale);
        assert_eq!(degraded.resin.eta, "余 24 小时 16 分");
        assert_eq!(degraded.badge_label, format!("缓存 · {cached_hm}"));
        let notice = degraded
            .degraded_notice
            .as_ref()
            .unwrap_or_else(|| panic!("missing degraded notice"));
        assert!(notice.message.contains("缓存快照"));
        assert!(notice.message.contains("风控"));
        assert!(notice.message.contains("米游社 App"));
        assert!(notice.message.contains(&cached_hm));
        assert_eq!(degraded.lixing.period_text, "8/8");
        assert_eq!(degraded.lixing.week_text, "5/5");
        assert!(degraded.can_retry);
        assert!(degraded.can_renew);
        assert_eq!(degraded.renew_label, "重新绑定");
        assert_eq!(degraded.commission.value_text, "已完成 4/4");
        assert_eq!(
            degraded.detail.transformer_sub,
            format!("剩余 4 天 6 小时（{cached_hm} 缓存）")
        );

        state.failure = Some(DailyNoteFailure::Authorization);
        let expired = project_daily_note(true, &state);
        assert_eq!(expired.state, "degraded");
        assert_eq!(expired.renew_label, "前往续期");
        assert!(
            expired
                .degraded_notice
                .as_ref()
                .is_some_and(|notice| notice.message.contains("授权已过期"))
        );

        state.cached = None;
        let no_cache = project_daily_note(true, &state);
        assert_eq!(no_cache.state, "degraded");
        assert_eq!(no_cache.badge_label, "同步失败");
        assert_eq!(no_cache.resin.current, None);
        assert_eq!(no_cache.lixing.period_text, "—");
        assert_eq!(no_cache.lixing.week_text, "—");
        assert!(no_cache.degraded_notice.is_some());
        assert_eq!(no_cache.detail.weekly_boss_text, "—");
        assert_eq!(no_cache.detail.transformer_text, "—");

        state.failure = Some(DailyNoteFailure::Verification);
        let verification = project_daily_note(true, &state);
        let notice = verification
            .degraded_notice
            .as_ref()
            .unwrap_or_else(|| panic!("missing verified degraded notice"));
        assert!(notice.message.contains("风控"));
        assert!(notice.message.contains("重新绑定设备"));
        assert!(verification.can_retry);
        assert!(verification.can_renew);
        assert_eq!(verification.renew_label, "重新绑定");
    }

    #[test]
    fn refresh_failure_keeps_cache_and_bumps_notification_receipt() {
        let cached = sample_snapshot();
        let mut state = DailyNoteState {
            cached: Some(cached.clone()),
            ..DailyNoteState::default()
        };
        state.apply_failure(DailyNoteFailure::Verification);
        assert_eq!(state.cached, Some(cached.clone()));
        assert_eq!(state.failure, Some(DailyNoteFailure::Verification));
        assert!(!state.refreshing);
        assert_eq!(state.receipt_seq, 1);
        let receipt = state
            .receipt
            .as_ref()
            .unwrap_or_else(|| panic!("missing failure receipt"));
        assert_eq!(receipt.title, "实时便签账号被风控");
        assert!(receipt.message.contains("同步快照"));
        assert!(receipt.message.contains("风控"));
        assert!(receipt.message.contains("米游社 App"));
        assert!(receipt.message.contains("重新绑定设备"));
        assert!(receipt.message.contains(&format_hm(cached.fetched_at)));

        let mut next = sample_snapshot();
        next.current_resin = Some(19);
        state.apply_success(next, true);
        assert_eq!(state.failure, None);
        assert_eq!(state.receipt_seq, 2);
        let receipt = state
            .receipt
            .as_ref()
            .unwrap_or_else(|| panic!("missing success receipt"));
        assert_eq!(receipt.tone, "accent");
        assert_eq!(receipt.title, "实时便签已刷新");
        assert!(receipt.message.contains("19/200"));

        // Automatic background success updates data without adding a receipt.
        state.apply_success(sample_snapshot(), false);
        assert_eq!(state.receipt_seq, 2);
    }

    #[test]
    fn timeout_failure_keeps_cache_and_explains_stale_data() {
        let mut state = DailyNoteState {
            cached: Some(sample_snapshot()),
            ..DailyNoteState::default()
        };
        state.apply_failure(DailyNoteFailure::Timeout);
        assert!(state.cached.is_some());
        let receipt = state
            .receipt
            .as_ref()
            .unwrap_or_else(|| panic!("missing receipt"));
        assert_eq!(receipt.title, "实时便签刷新超时");
        assert!(receipt.message.contains("已保留"));
    }

    #[test]
    fn risk_control_without_cache_explains_account_recovery_steps() {
        let mut state = DailyNoteState::default();
        state.apply_failure(DailyNoteFailure::Verification);
        assert!(state.cached.is_none());
        let receipt = state
            .receipt
            .as_ref()
            .unwrap_or_else(|| panic!("missing receipt"));
        assert_eq!(receipt.title, "实时便签账号被风控");
        assert!(receipt.message.contains("米游社 App"));
        assert!(receipt.message.contains("打开实时便签"));
        assert!(receipt.message.contains("重新绑定设备"));
        let projected = project_daily_note(true, &state);
        assert_eq!(projected.state, "degraded");
        assert_eq!(projected.badge_label, "同步失败");
        assert_eq!(projected.renew_label, "重新绑定");
    }
}
