//! Native account service bridge consumed by the TSX account page.
//!
//! The bridge exposes one complete read model (`AccountSnapshot`) and
//! fire-and-forget actions over `genshin-go/native`. Actions return the
//! resulting snapshot so presses render the updated state at once, while the
//! mounted workbench effect posts later asynchronous changes (QR polling,
//! authorization checks, overview refreshes and sign-in schedulers) to the
//! subscribed TSX listener.

use super::overview;
use super::{AccountControls, Scan, qr_image};
use crate::community_sign_in::CommunitySignIn;
use crate::error_text::{Notice, danger};
use crate::game_sign_in::GameSignIn;
use crate::launcher::MiyoushePort;
use crate::local_db::LocalDb;
use crate::profile::{Profile, validate_uid};
use crate::role_data::{RoleDataChanges, RoleDataRevisions};
use crate::tone::Tone;
use nsh_core::prelude::*;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

/// Player-facing notice crossed to the TSX account page.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct NoticeSnapshot {
    /// Semantic tone: `neutral`, `accent`, `warning` or `danger`.
    pub tone: String,
    /// Player-facing message.
    pub message: String,
}

/// One primary action offered in the account page header.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct PrimaryActionSnapshot {
    /// Action kind: `add`, `renew` or `refresh`.
    pub kind: String,
    /// Button label.
    pub label: String,
    /// Whether the action can run now.
    pub enabled: bool,
}

/// Header state for the account page.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct HeaderSnapshot {
    /// Whether the UID space dropdown trigger is visible.
    pub show_uid_switcher: bool,
    /// Label of the UID space switcher button.
    pub uid_switcher_label: String,
    /// Tooltip of the UID space switcher button.
    pub uid_switcher_tooltip: String,
    /// Last battle chronicle cache timestamp, when synchronized before.
    pub last_sync_label: Option<String>,
    /// Optional single secondary refresh action.
    pub primary_action: Option<PrimaryActionSnapshot>,
}

/// QR authorization scan state shown below the overview card.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct ScanSnapshot {
    /// Scan stage: `idle`, `creating`, `ready`, `verifying` or `retry`.
    pub kind: String,
    /// Raw SVG markup of the QR code when ready.
    pub qr_svg: Option<String>,
    /// Player-facing QR rendering error, when encoding failed.
    pub qr_error: Option<String>,
    /// Account id being renewed while a scan is active.
    pub target_account_id: Option<String>,
}

/// Authorization card state for the saved `MiYouShe` account.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX authorization card consumes independent action and status flags together"
)]
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AuthorizationSnapshot {
    /// Saved `MiYouShe` account id, when authorized.
    pub account_id: Option<String>,
    /// Verified game UID bound to the saved account.
    pub verified_uid: Option<String>,
    /// Whether community or game sign-in requires scanning again.
    pub needs_renewal: bool,
    /// Status badge label: `有效` or `需续期`.
    pub status_label: String,
    /// Whether a rescan button is offered on the authorization card.
    pub can_rescan: bool,
    /// Whether the 管理授权 button is offered.
    pub can_manage: bool,
    /// Whether the inline authorization management row is expanded.
    pub managing: bool,
    /// Whether an authorization check is in flight.
    pub checking: bool,
}

/// Hero summary state for the active game UID and cached profile.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct HeroSnapshot {
    /// Display nickname or local space title.
    pub display_name: String,
    /// Server region badge, when cached.
    pub region_name: Option<String>,
    /// Whether the six battle chronicle stat cells should be shown.
    pub show_stats: bool,
    /// Complete target UID, or `—`.
    pub uid_full: String,
    /// Masked target UID, or `—`.
    pub uid_masked: String,
    /// Cached local avatar path, when available.
    pub avatar_src: Option<String>,
    /// Adventure rank value.
    pub adventure_rank: String,
    /// Active days value.
    pub active_days: String,
    /// Achievement total value.
    pub achievements: String,
    /// Max friendship character count value.
    pub friendship: String,
    /// Spiral Abyss summary value.
    pub abyss: String,
    /// Imaginarium Theater round value.
    pub theater: String,
}

/// One overview metric card.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct DataMetricSnapshot {
    /// Card title.
    pub title: String,
    /// Main value text.
    pub value: String,
    /// Comparison or hint text.
    pub delta: String,
    /// Card test id.
    pub card_test_id: String,
    /// Value test id.
    pub value_test_id: String,
    /// Delta test id.
    pub delta_test_id: String,
    /// Accessible action label, when the card navigates elsewhere.
    pub action_label: Option<String>,
    /// Target page key (`wishes`, `profile` or `inventory`).
    pub action_target: Option<String>,
}

/// Data overview section state.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct DataOverviewSnapshot {
    /// Pure snapshot count label shown at the card's top right.
    pub snapshot_label: String,
    /// Metric cards in display order.
    pub metrics: Vec<DataMetricSnapshot>,
}

/// Overview card section state.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct OverviewSnapshot {
    /// Whether no account and no local UID space exist yet.
    pub empty: bool,
    /// Hero summary, when a UID or account exists.
    pub hero: Option<HeroSnapshot>,
    /// Data overview, when a UID or account exists.
    pub data_overview: Option<DataOverviewSnapshot>,
    /// Latest overview refresh notice, when any.
    pub refresh_notice: Option<NoticeSnapshot>,
}

/// One UID space switch row.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct UidSpaceSnapshot {
    /// Game UID of the space.
    pub uid: String,
    /// Accessible switch label.
    pub label: String,
    /// Switch row test id.
    pub test_id: String,
    /// Remove-space button test id.
    pub remove_test_id: String,
    /// Clear-history button test id.
    pub clear_history_test_id: String,
    /// Whether this is the active space.
    pub active: bool,
    /// Whether this UID is bound to the saved `MiYouShe` account.
    pub bound: bool,
    /// Locally cached nickname for this UID, when available.
    pub nickname: Option<String>,
    /// Locally cached server region for this UID, when available.
    pub region_name: Option<String>,
    /// Saved inventory snapshot count for this UID.
    pub snapshot_count: usize,
    /// Compact summary of cached nickname, server and snapshot count.
    pub summary: String,
}

/// UID space management panel state.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct SpacesSnapshot {
    /// Whether the UID management drawer is open.
    pub open: bool,
    /// Current game UID label.
    pub active_uid_label: String,
    /// Existing UID spaces in display order.
    pub uids: Vec<UidSpaceSnapshot>,
    /// Active UID whose history can be managed, when any.
    pub history_uid: Option<String>,
    /// Whether the inline history management row is expanded.
    pub history_managing: bool,
    /// UID space and history management notice.
    pub message: Option<NoticeSnapshot>,
}

/// One row of the community sign-in seven-day Beijing calendar.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct CommunityDaySnapshot {
    /// Beijing date (`YYYY-MM-DD`).
    pub date: String,
    /// Sign-in status text.
    pub status: String,
    /// Reward text.
    pub reward: String,
    /// Accumulated signed-days text for the observed window.
    pub month: String,
    /// Visual state key: `complete`, `pending`, `failed` or `unchecked`.
    pub state: String,
    /// Whether this row is today.
    pub today: bool,
    /// Row test id.
    pub test_id: String,
}

/// Community sign-in card and calendar state.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX community sign-in card consumes independent renewal and automatic switch flags together"
)]
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct CommunitySnapshot {
    /// Whether the card is visible for the saved account.
    pub visible: bool,
    /// Status line text.
    pub status_label: String,
    /// Status semantic tone key.
    pub status_tone: String,
    /// Today's reward text.
    pub reward_label: String,
    /// Accumulated signed days value.
    pub total_label: String,
    /// Optional delivery-check notice.
    pub notice: Option<NoticeSnapshot>,
    /// Whether sign-in requires a fresh scan.
    pub needs_renewal: bool,
    /// Manual retry or reward-check button label.
    pub retry_label: Option<String>,
    /// Manual sign-in, retry or reward-check label.
    pub action_label: Option<String>,
    /// Whether today's automatic community sign-in switch is on.
    pub auto_switch_on: bool,
    /// Whether the automatic community sign-in switch can change.
    pub auto_switch_enabled: bool,
    /// Automatic switch state label.
    pub auto_label: String,
    /// Seven Beijing dates, newest first.
    pub days: Vec<CommunityDaySnapshot>,
}

/// One structured row of the game sign-in seven-day history.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct GameDaySnapshot {
    /// Beijing date (`YYYY-MM-DD`).
    pub date: String,
    /// Sign-in status text.
    pub status: String,
    /// Reward text.
    pub reward: String,
    /// Month signed-days text.
    pub month: String,
    /// Visual state key: `complete`, `pending`, `failed` or `unchecked`.
    pub state: String,
    /// Whether this row is today.
    pub today: bool,
    /// Row test id.
    pub test_id: String,
}

/// Game sign-in card and seven-day history state.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX game sign-in card consumes independent visibility, auto-switch and renewal flags together"
)]
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct GameSignInSnapshot {
    /// Whether the card is visible for the saved account.
    pub visible: bool,
    /// Status badge label.
    pub status_label: String,
    /// Status badge tone: `neutral`, `accent`, `warning` or `danger`.
    pub status_tone: String,
    /// Optional persistence error.
    pub save_error: Option<NoticeSnapshot>,
    /// Verified game UID targeted by game sign-in.
    pub character_uid: String,
    /// Month signed days value.
    pub month_value: String,
    /// Today's reward value.
    pub reward_value: String,
    /// Whether today's automatic game sign-in switch is on.
    pub auto_switch_on: bool,
    /// Whether the automatic game sign-in switch can change.
    pub auto_switch_enabled: bool,
    /// Switch state label.
    pub auto_label: String,
    /// Optional manual or retry action label.
    pub action_label: Option<String>,
    /// Whether game sign-in requires a fresh scan.
    pub needs_renewal: bool,
    /// Contextual hint for blocked or disabled automatic sign-in.
    pub hint: Option<String>,
    /// Seven structured day rows, newest first.
    pub days: Vec<GameDaySnapshot>,
}

/// Sidebar account card state derived from the shared account session.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct SidebarSnapshot {
    /// Display name for the saved account or active local space.
    pub title: String,
    /// Verified UID or account prompt line.
    pub subtitle: String,
    /// Semantic status tone key.
    pub tone: String,
    /// Short authorization and sign-in status title.
    pub status_title: String,
    /// Explanatory status subtitle.
    pub status_subtitle: String,
}

/// Complete read model for the TSX account page.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AccountSnapshot {
    /// Sidebar account card projection.
    pub sidebar: SidebarSnapshot,
    /// Header UID switcher and primary action state.
    pub header: HeaderSnapshot,
    /// QR authorization scan state.
    pub scan: ScanSnapshot,
    /// Authorization feedback notice.
    pub message: Option<NoticeSnapshot>,
    /// Saved authorization card state.
    pub authorization: AuthorizationSnapshot,
    /// Overview hero and data summary state.
    pub overview: OverviewSnapshot,
    /// UID space management panel state.
    pub spaces: SpacesSnapshot,
    /// Community sign-in state.
    pub community: CommunitySnapshot,
    /// Game sign-in state.
    pub game: GameSignInSnapshot,
}

#[derive(Clone)]
pub(crate) struct AccountBridge {
    controls: AccountControls,
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    profile: Signal<Profile>,
    revisions: RoleDataRevisions,
    overview: overview::AccountOverviewSession,
    community: CommunitySignIn,
    game: GameSignIn,
    spaces_message: Signal<Option<Notice>>,
    history_managing: Signal<bool>,
}

#[derive(Clone, Default)]
struct BridgeSlot(Option<AccountBridge>);

#[derive(Clone, Default)]
struct ListenerSlot(Vec<(u32, Callback<AccountSnapshot>)>);

thread_local! {
    static NEXT_LISTENER_TOKEN: Cell<u32> = const { Cell::new(1) };
}

/// Result of subscribing a listener; the token releases only this listener.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct AccountSubscription {
    /// Subscription token required by `unsubscribe`.
    pub token: u32,
    /// Snapshot at subscription time.
    pub snapshot: AccountSnapshot,
}

/// Native account service exposed to the TSX account page.
#[module]
pub struct NativeAccount;

impl AccountBridge {
    /// Creates the per-shell account bridge over the shared workbench sessions.
    #[expect(
        clippy::too_many_arguments,
        reason = "one constructor wires the shared workbench account sessions at the shell boundary"
    )]
    pub(crate) fn new(
        controls: AccountControls,
        db: Result<LocalDb, String>,
        miyoushe: Rc<dyn MiyoushePort>,
        profile: Signal<Profile>,
        revisions: RoleDataRevisions,
        overview: overview::AccountOverviewSession,
        community: CommunitySignIn,
        game: GameSignIn,
    ) -> Self {
        Self {
            controls,
            db,
            miyoushe,
            profile,
            revisions,
            overview,
            community,
            game,
            spaces_message: signal(None),
            history_managing: signal(false),
        }
    }

    /// Installs the bridge into the current app surface for module calls.
    pub(crate) fn install(&self) {
        global::<BridgeSlot>().set(BridgeSlot(Some(self.clone())));
    }

    #[expect(
        clippy::too_many_lines,
        reason = "projects the full account snapshot from profile, scan, overview, spaces and both sign-in cards at one boundary"
    )]
    fn snapshot(&self) -> AccountSnapshot {
        let state = self.profile.get();
        let community_renewal = self.community.needs_renewal().get();
        let game_renewal = self.game.needs_renewal().get();
        let needs_renewal = community_renewal || game_renewal;
        let scan = self.controls.scan.get();
        let idle = scan == Scan::Idle;
        let scan_snapshot = scan_snapshot(&scan, &self.controls);
        let cached_profile = self.overview.cached_profile_value();
        let last_sync_label = cached_profile
            .as_ref()
            .filter(|cache| cache.updated_at > 0)
            .map(|cache| format!("上次同步 {}", overview::format_sync_time(cache.updated_at)));
        let show_uid_switcher = state.account.is_some() || !state.uids.is_empty();
        let header = header_snapshot(
            &state,
            &scan,
            needs_renewal,
            self.overview.is_refreshing(),
            last_sync_label,
            show_uid_switcher,
        );
        let authorization = AuthorizationSnapshot {
            account_id: state
                .account
                .as_ref()
                .map(|account| account.account_id.clone()),
            verified_uid: state.account.as_ref().map(|account| account.uid.clone()),
            needs_renewal,
            status_label: if needs_renewal { "需续期" } else { "有效" }.to_owned(),
            can_rescan: idle && state.account.is_some() && !needs_renewal,
            can_manage: idle && state.account.is_some(),
            managing: idle && self.controls.managing.get(),
            checking: self.controls.checking.get(),
        };
        let overview = self.overview_snapshot_with_cache(&state, cached_profile.as_ref());
        let spaces = self.spaces_snapshot(&state);
        let community = self.community.card_state();
        let game = self.game.card_state();
        let (tone, status_title, status_subtitle) =
            overview::sidebar_auth_status(&state, &self.community, &self.game);
        let sidebar = SidebarSnapshot {
            title: overview::account_display_name(
                &state,
                cached_profile.as_ref(),
                self.overview.is_refreshing(),
                "未登录账号",
            ),
            subtitle: state.active_uid.as_deref().map_or_else(
                || {
                    if state.account.is_some() {
                        "未选择 UID".to_owned()
                    } else {
                        "添加账号".to_owned()
                    }
                },
                |uid| format!("UID {uid}"),
            ),
            tone: tone.to_owned(),
            status_title: status_title.to_owned(),
            status_subtitle: status_subtitle.to_owned(),
        };
        AccountSnapshot {
            sidebar,
            header,
            scan: scan_snapshot,
            message: self.controls.message.get().as_ref().map(notice_snapshot),
            authorization,
            overview,
            spaces,
            community: CommunitySnapshot {
                visible: community.visible,
                status_label: community.status_label,
                status_tone: community.status_tone.to_owned(),
                reward_label: community.reward_label,
                total_label: community.total_label,
                notice: community.notice.as_ref().map(notice_snapshot),
                needs_renewal: community.needs_renewal,
                retry_label: community.retry_label,
                action_label: community.action_label,
                auto_switch_on: community.auto_switch_on,
                auto_switch_enabled: community.auto_switch_enabled,
                auto_label: community.auto_label,
                days: community
                    .days
                    .into_iter()
                    .map(|day| CommunityDaySnapshot {
                        test_id: format!("community-sign-in-day-{}", day.date),
                        date: day.date,
                        status: day.status,
                        reward: day.reward,
                        month: day.month,
                        state: day.state.to_owned(),
                        today: day.today,
                    })
                    .collect(),
            },
            game: GameSignInSnapshot {
                visible: game.visible,
                status_label: game.status_label,
                status_tone: game.status_tone.to_owned(),
                save_error: game.save_error.as_ref().map(notice_snapshot),
                character_uid: game.character_uid,
                month_value: game.month_value,
                reward_value: game.reward_value,
                auto_switch_on: game.auto_switch_on,
                auto_switch_enabled: game.auto_switch_enabled,
                auto_label: game.auto_label,
                action_label: game.action_label,
                needs_renewal: game_renewal,
                hint: game.hint,
                days: game
                    .days
                    .into_iter()
                    .map(|day| GameDaySnapshot {
                        test_id: format!("game-sign-in-day-{}", day.date),
                        date: day.date,
                        status: day.status,
                        reward: day.reward,
                        month: day.month,
                        state: day.state.to_owned(),
                        today: day.today,
                    })
                    .collect(),
            },
        }
    }

    fn overview_snapshot_with_cache(
        &self,
        state: &Profile,
        cached: Option<&genshin_go_core::model::AccountProfileCache>,
    ) -> OverviewSnapshot {
        let refresh_notice = self
            .overview
            .refresh_notice_value()
            .as_ref()
            .map(notice_snapshot);
        if state.active_uid.is_none() && state.account.is_none() {
            return OverviewSnapshot {
                empty: true,
                hero: None,
                data_overview: None,
                refresh_notice,
            };
        }
        let metrics = self.overview.metrics_value();
        let refreshing = self.overview.is_refreshing();
        let uid = overview::target_profile_uid(state).unwrap_or_else(|| "—".to_owned());
        let has_cached_stats = cached.is_some_and(|cache| {
            cache.updated_at > 0
                || cache.adventure_rank.is_some()
                || cache.active_days.is_some()
                || cache.achievement_number.is_some()
        });
        let hero = HeroSnapshot {
            display_name: overview::account_display_name(state, cached, refreshing, "本地游戏空间"),
            region_name: cached.and_then(|cache| cache.region_name.clone()),
            show_stats: state.account.is_some() || has_cached_stats,
            uid_full: uid.clone(),
            uid_masked: overview::mask_uid(&uid),
            avatar_src: self.overview.avatar_uri_value(),
            adventure_rank: cached
                .and_then(|cache| cache.adventure_rank)
                .map_or_else(|| "—".to_owned(), |rank| rank.to_string()),
            active_days: cached
                .and_then(|cache| cache.active_days)
                .map_or_else(|| "—".to_owned(), overview::format_grouped_u32),
            achievements: {
                let chronicle = cached.and_then(|cache| cache.achievement_number);
                let local = metrics.local_achievement_count;
                match chronicle {
                    Some(count) => overview::format_grouped_u32(count),
                    None if local > 0 => overview::format_grouped_usize(local),
                    None => "—".to_owned(),
                }
            },
            friendship: cached
                .and_then(|cache| cache.full_fetter_avatar_num)
                .map_or_else(|| "—".to_owned(), |count| count.to_string()),
            abyss: cached
                .and_then(|cache| cache.spiral_abyss.clone())
                .unwrap_or_else(|| "—".to_owned()),
            theater: cached
                .and_then(|cache| cache.role_combat_round)
                .map_or_else(|| "—".to_owned(), |round| format!("第 {round} 幕")),
        };
        let data_overview = (state.active_uid.is_some() || state.account.is_some())
            .then(|| data_overview_snapshot(state, cached, &metrics));
        OverviewSnapshot {
            empty: false,
            hero: Some(hero),
            data_overview,
            refresh_notice,
        }
    }

    fn spaces_snapshot(&self, state: &Profile) -> SpacesSnapshot {
        let bound_uid = state.account.as_ref().map(|account| account.uid.clone());
        let active_uid = state.active_uid.clone();
        let summaries: HashMap<String, crate::local_db::UidSpaceSummary> = if state.uids.is_empty()
        {
            HashMap::new()
        } else {
            self.db
                .as_ref()
                .ok()
                .and_then(|db| db.load_uid_space_summaries().ok())
                .unwrap_or_default()
                .into_iter()
                .map(|summary| (summary.uid.clone(), summary))
                .collect()
        };
        SpacesSnapshot {
            open: self.overview.uid_panel_open_signal().get(),
            active_uid_label: active_uid.as_ref().map_or_else(
                || "尚未选择游戏 UID".to_owned(),
                |uid| format!("当前游戏 UID：{uid}"),
            ),
            uids: state
                .uids
                .iter()
                .map(|uid| {
                    let active = active_uid.as_deref() == Some(uid.as_str());
                    let bound = bound_uid.as_deref() == Some(uid.as_str());
                    let summary = summaries.get(uid.as_str());
                    let nickname = summary.and_then(|summary| summary.nickname.clone());
                    let region_name = summary.and_then(|summary| summary.region_name.clone());
                    let snapshot_count = summary.map_or(0, |summary| summary.snapshot_count);
                    let mut parts = Vec::new();
                    if let Some(nickname) = nickname.clone() {
                        parts.push(nickname);
                    }
                    if let Some(region) = region_name.clone() {
                        parts.push(region);
                    }
                    parts.push(format!("{snapshot_count} 份快照"));
                    UidSpaceSnapshot {
                        uid: uid.clone(),
                        label: if active {
                            format!("切换至 UID：{uid}（当前）")
                        } else {
                            format!("切换至 UID：{uid}")
                        },
                        test_id: format!("account-switch-uid-{uid}"),
                        remove_test_id: format!("account-remove-uid-{uid}"),
                        clear_history_test_id: format!("account-clear-history-uid-{uid}"),
                        active,
                        bound,
                        nickname,
                        region_name,
                        snapshot_count,
                        summary: parts.join(" · "),
                    }
                })
                .collect(),
            history_uid: active_uid,
            history_managing: self.history_managing.get(),
            message: self.spaces_message.get().as_ref().map(notice_snapshot),
        }
    }

    fn remove_uid_space(&self, uid: &str) {
        match self
            .db
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|db| db.delete_uid_space(uid))
        {
            Ok(state) => batch(|| {
                self.history_managing.set(false);
                self.profile.set(state);
                self.revisions.notify(RoleDataChanges::all());
                self.spaces_message.set(Some(Notice::success(format!(
                    "已移除 UID {uid} 的数据空间"
                ))));
            }),
            Err(error) => self
                .spaces_message
                .set(Some(danger(format!("移除 UID 数据空间失败：{error}")))),
        }
    }
}

fn scan_snapshot(scan: &Scan, controls: &AccountControls) -> ScanSnapshot {
    let (kind, qr_svg, qr_error) = match scan {
        Scan::Idle => ("idle".to_owned(), None, None),
        Scan::Creating => ("creating".to_owned(), None, None),
        Scan::Scanned(url) | Scan::Ready(url) | Scan::Retry(Some(url)) => match qr_image(url) {
            Ok(svg) => (
                if matches!(scan, Scan::Scanned(_)) {
                    "scanned"
                } else if matches!(scan, Scan::Retry(_)) {
                    "retry"
                } else {
                    "ready"
                }
                .to_owned(),
                Some(svg),
                None,
            ),
            Err(error) => {
                let kind = if matches!(scan, Scan::Scanned(_)) {
                    "scanned"
                } else if matches!(scan, Scan::Retry(_)) {
                    "retry"
                } else {
                    "ready"
                };
                (kind.to_owned(), None, Some(error))
            }
        },
        Scan::Verifying => ("verifying".to_owned(), None, None),
        Scan::Retry(None) => ("retry".to_owned(), None, None),
    };
    let target_account_id = if *scan == Scan::Idle {
        None
    } else {
        controls.target.get().map(|account| account.account_id)
    };
    ScanSnapshot {
        kind,
        qr_svg,
        qr_error,
        target_account_id,
    }
}

fn header_snapshot(
    state: &Profile,
    scan: &Scan,
    needs_renewal: bool,
    refreshing: bool,
    last_sync_label: Option<String>,
    show_uid_switcher: bool,
) -> HeaderSnapshot {
    let idle = *scan == Scan::Idle;
    let uid_switcher_label = format!("管理 UID 空间（{}）", state.uids.len());
    let uid_switcher_tooltip = "管理 UID 空间".to_owned();
    let primary_action =
        state
            .account
            .as_ref()
            .filter(|_| !needs_renewal)
            .map(|_| PrimaryActionSnapshot {
                kind: "refresh".to_owned(),
                label: if refreshing {
                    "正在刷新资料…".to_owned()
                } else {
                    "刷新米游社资料".to_owned()
                },
                enabled: !refreshing && idle,
            });
    HeaderSnapshot {
        show_uid_switcher,
        uid_switcher_label,
        uid_switcher_tooltip,
        last_sync_label,
        primary_action,
    }
}

fn data_overview_snapshot(
    _state: &Profile,
    cached: Option<&genshin_go_core::model::AccountProfileCache>,
    metrics: &genshin_go_core::model::UidOverviewMetrics,
) -> DataOverviewSnapshot {
    let primogem = DataMetricSnapshot {
        title: "原石".to_owned(),
        value: metrics
            .primogem
            .map_or_else(|| "—".to_owned(), overview::format_primogem_value),
        delta: overview::format_primogem_delta(metrics.primogem_delta),
        card_test_id: "account-metric-primogem-card".to_owned(),
        value_test_id: "account-metric-primogem-value".to_owned(),
        delta_test_id: "account-metric-primogem-delta".to_owned(),
        action_label: None,
        action_target: None,
    };
    let mora = DataMetricSnapshot {
        title: "摩拉".to_owned(),
        value: metrics.mora.map_or_else(
            || "—".to_owned(),
            |value| overview::format_mora_value(u64::from(value)),
        ),
        delta: overview::format_mora_delta(metrics.mora_delta),
        card_test_id: "account-metric-mora-card".to_owned(),
        value_test_id: "account-metric-mora-value".to_owned(),
        delta_test_id: "account-metric-mora-delta".to_owned(),
        action_label: None,
        action_target: None,
    };
    let wishes = DataMetricSnapshot {
        title: "祈愿记录".to_owned(),
        value: overview::format_grouped_usize(metrics.wish_count),
        delta: String::new(),
        card_test_id: "account-metric-wishes-card".to_owned(),
        value_test_id: "account-metric-wishes-value".to_owned(),
        delta_test_id: "account-metric-wishes-delta".to_owned(),
        action_label: Some("查看祈愿记录".to_owned()),
        action_target: Some("wishes".to_owned()),
    };
    let characters_value = metrics
        .local_character_count
        .filter(|&count| count > 0)
        .or(cached.and_then(|cache| cache.avatar_number.map(|count| count as usize)))
        .or(metrics.local_character_count)
        .map_or_else(|| "—".to_owned(), overview::format_grouped_usize);
    let characters_delta = cached
        .and_then(|cache| cache.full_fetter_avatar_num)
        .map_or_default(|count| format!("满好感 {count}"));
    let characters = DataMetricSnapshot {
        title: "已拥有角色".to_owned(),
        value: characters_value,
        delta: characters_delta,
        card_test_id: "account-metric-characters-card".to_owned(),
        value_test_id: "account-metric-characters-value".to_owned(),
        delta_test_id: "account-metric-characters-delta".to_owned(),
        action_label: Some("查看已拥有角色".to_owned()),
        action_target: Some("profile".to_owned()),
    };
    let weapons = DataMetricSnapshot {
        title: "武器".to_owned(),
        value: metrics
            .weapon_count
            .map_or_else(|| "—".to_owned(), overview::format_grouped_usize),
        delta: overview::format_count_delta(metrics.weapon_delta),
        card_test_id: "account-metric-weapons-card".to_owned(),
        value_test_id: "account-metric-weapons-value".to_owned(),
        delta_test_id: "account-metric-weapons-delta".to_owned(),
        action_label: Some("查看背包仓库".to_owned()),
        action_target: Some("inventory".to_owned()),
    };
    let artifacts = DataMetricSnapshot {
        title: "圣遗物".to_owned(),
        value: metrics
            .artifact_total
            .map_or_else(|| "—".to_owned(), overview::format_grouped_usize),
        delta: overview::format_count_delta(metrics.artifact_delta),
        card_test_id: "account-metric-artifacts-card".to_owned(),
        value_test_id: "account-metric-artifacts-value".to_owned(),
        delta_test_id: "account-metric-artifacts-delta".to_owned(),
        action_label: Some("查看背包仓库".to_owned()),
        action_target: Some("inventory".to_owned()),
    };
    DataOverviewSnapshot {
        snapshot_label: format!(
            "{} 份快照",
            overview::format_grouped_usize(metrics.snapshot_count)
        ),
        metrics: vec![primogem, mora, wishes, characters, weapons, artifacts],
    }
}

fn notice_snapshot(notice: &Notice) -> NoticeSnapshot {
    NoticeSnapshot {
        tone: tone_key(notice.tone()).to_owned(),
        message: notice.message().to_owned(),
    }
}

const fn tone_key(tone: Tone) -> &'static str {
    match tone {
        Tone::Neutral => "neutral",
        Tone::Accent => "accent",
        Tone::Warning => "warning",
        Tone::Danger => "danger",
    }
}

/// Installs the effect that forwards asynchronous account changes to the TSX
/// listener. Call once while the native bridge host mounts.
pub(crate) fn mount_notifications() {
    let last = stored(Option::<AccountSnapshot>::None);
    effect(move || {
        let listeners = global::<ListenerSlot>().get().0;
        let Some(bridge) = global::<BridgeSlot>().get_untracked().0 else {
            return;
        };
        let snapshot = bridge.snapshot();
        let changed = last.with(|previous| {
            if previous.as_ref() == Some(&snapshot) {
                false
            } else {
                *previous = Some(snapshot.clone());
                true
            }
        });
        if changed {
            for (_, listener) in &listeners {
                listener.post(snapshot.clone());
            }
        }
    });
}

fn current_snapshot() -> AccountSnapshot {
    global::<BridgeSlot>()
        .get_untracked()
        .0
        .map_or_else(AccountSnapshot::default, |bridge| bridge.snapshot())
}

fn with_bridge(change: impl FnOnce(&AccountBridge)) -> AccountSnapshot {
    let Some(bridge) = global::<BridgeSlot>().get_untracked().0 else {
        return AccountSnapshot::default();
    };
    change(&bridge);
    bridge.snapshot()
}

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module actions receive string arguments by value from TSX"
)]
impl NativeAccount {
    /// Subscribes to asynchronous account state changes and returns the current snapshot.
    pub(crate) fn subscribe(
        listener: Callback<AccountSnapshot>,
        _cx: &mut ModuleCx,
    ) -> AccountSubscription {
        let token = NEXT_LISTENER_TOKEN.with(|next| {
            let token = next.get();
            next.set(token.wrapping_add(1).max(1));
            token
        });
        let mut slot = global::<ListenerSlot>().get_untracked();
        slot.0.push((token, listener));
        global::<ListenerSlot>().set(slot);
        AccountSubscription {
            token,
            snapshot: current_snapshot(),
        }
    }

    /// Releases the listener registered under `token`.
    pub(crate) fn unsubscribe(token: u32, _cx: &mut ModuleCx) {
        let mut slot = global::<ListenerSlot>().get_untracked();
        slot.0.retain(|(id, _)| *id != token);
        global::<ListenerSlot>().set(slot);
    }

    /// Toggles the inline UID management drawer.
    pub(crate) fn toggle_uid_panel(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| bridge.overview.toggle_uid_panel())
    }

    /// Opens the inline UID management drawer.
    pub(crate) fn open_uid_panel(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| bridge.overview.uid_panel_open_signal().set(true))
    }

    /// Closes the UID space dropdown without changing the active space.
    pub(crate) fn close_uid_panel(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| bridge.overview.uid_panel_open_signal().set(false))
    }

    /// Starts QR authorization for a new account or renews the saved account.
    pub(crate) fn start_scan(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| {
            let db = bridge.db.clone();
            let miyoushe = Rc::clone(&bridge.miyoushe);
            let overview = bridge.overview.clone();
            bridge
                .controls
                .start_with_overview(db, miyoushe, Some(overview));
        })
    }

    /// Cancels an in-flight QR authorization session.
    pub(crate) fn cancel_scan(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| bridge.controls.cancel_scan())
    }

    /// Refreshes the `MiYouShe` account overview and battle chronicle profile.
    pub(crate) fn refresh_profile(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| bridge.overview.refresh_profile(true))
    }

    /// Toggles the inline authorization management row.
    pub(crate) fn toggle_management(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| {
            if bridge.controls.scan.get_untracked() == Scan::Idle {
                bridge.controls.managing.update(|open| *open = !*open);
            }
        })
    }

    /// Checks the saved authorization with the remote `MiYouShe` service.
    pub(crate) fn check_authorization(account_id: String, _cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| {
            let db = bridge.db.clone();
            let miyoushe = Rc::clone(&bridge.miyoushe);
            bridge.controls.check(db, miyoushe, account_id);
        })
    }

    /// Removes the saved `MiYouShe` authorization while keeping local UID spaces.
    pub(crate) fn remove_account(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| {
            if let Some(account) = bridge.profile.get_untracked().account {
                bridge.controls.perform_removal(&bridge.db, &account);
            }
        })
    }

    /// Selects an existing UID data space.
    pub(crate) fn select_uid(uid: String, _cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| {
            match bridge
                .db
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|db| db.select_uid(&uid, false))
            {
                Ok(next) => {
                    bridge.profile.set(next);
                    bridge.history_managing.set(false);
                    bridge.spaces_message.set(None);
                    bridge.overview.uid_panel_open_signal().set(false);
                }
                Err(error) => bridge.spaces_message.set(Some(danger(error))),
            }
        })
    }

    /// Creates or selects a 9- or 10-digit local game UID data space.
    pub(crate) fn create_uid(raw_uid: String, _cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| {
            let uid = raw_uid.trim();
            if uid.is_empty()
                && let Some(account) = bridge.profile.get_untracked().account
            {
                bridge
                    .spaces_message
                    .set(Some(Notice::info(format!("UID {} 已存在", account.uid))));
                return;
            }
            match validate_uid(uid).and_then(|()| {
                bridge
                    .db
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|db| db.select_uid(uid, true))
            }) {
                Ok(state) => {
                    bridge.profile.set(state);
                    bridge.history_managing.set(false);
                    bridge.spaces_message.set(Some(Notice::success(format!(
                        "已打开 UID {uid} 的数据空间"
                    ))));
                    bridge.overview.uid_panel_open_signal().set(false);
                    bridge.revisions.notify(RoleDataChanges::all());
                }
                Err(error) => bridge.spaces_message.set(Some(danger(error))),
            }
        })
    }

    /// Toggles the inline history-management row for the active UID.
    pub(crate) fn toggle_history_management(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| {
            if bridge.profile.get_untracked().active_uid.is_some() {
                bridge
                    .history_managing
                    .update(|managing| *managing = !*managing);
            }
        })
    }

    /// Clears the UID space and history management notice.
    pub(crate) fn clear_spaces_message(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| bridge.spaces_message.set(None))
    }

    /// Deletes local role-data history for one UID while keeping its space.
    pub(crate) fn delete_history(uid: String, _cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| {
            match bridge
                .db
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|db| db.delete_uid_history(&uid))
            {
                Ok(state) => {
                    bridge.history_managing.set(false);
                    bridge.profile.set(state);
                    bridge.revisions.notify(RoleDataChanges::all());
                    bridge.spaces_message.set(Some(Notice::success(format!(
                        "已清除 UID {uid} 的本机历史记录"
                    ))));
                }
                Err(error) => bridge
                    .spaces_message
                    .set(Some(danger(format!("删除历史记录失败：{error}")))),
            }
        })
    }

    /// Atomically removes one UID data space and refreshes shared account and UID state.
    pub(crate) fn delete_uid_space(uid: String, _cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| bridge.remove_uid_space(&uid))
    }

    /// Requests a retry or reward-delivery check for today's community sign-in.
    pub(crate) fn retry_community_sign_in(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| bridge.community.retry())
    }

    /// Toggles today's persisted automatic community sign-in switch.
    pub(crate) fn toggle_community_sign_in_auto(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| bridge.community.toggle_auto_enabled())
    }

    /// Starts one manual community sign-in, retry or reward-check request.
    pub(crate) fn request_manual_community_sign_in(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| bridge.community.request_manual())
    }

    /// Toggles today's persisted automatic game sign-in switch.
    pub(crate) fn toggle_game_sign_in_auto(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| bridge.game.toggle_auto_enabled())
    }

    /// Starts one manual game sign-in or retry request.
    pub(crate) fn request_manual_game_sign_in(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| bridge.game.request_manual())
    }
}

#[cfg(all(test, target_os = "windows"))]
mod issue_311_tests {
    use super::*;
    use crate::accounts::AccountOverviewSession;
    use crate::community_sign_in::CommunitySignIn;
    use crate::game_sign_in::GameSignIn;
    use crate::launcher::NoopMiyoushePort;
    use crate::local_db::TempDb;
    use crate::role_data::RoleDataRevisions;
    use nsh_core::{ApproxTextEngine, Core, element::Root};
    use std::{cell::RefCell, time::Instant};

    thread_local! {
        static RESULT: RefCell<Option<Result<(), String>>> = const { RefCell::new(None) };
    }

    fn seed_fixture(
        temp: &TempDb,
        artifact_count: usize,
        material_keys_per_snapshot: usize,
    ) -> Result<(String, Vec<String>), String> {
        use std::fmt::Write as _;
        const ACTIVE: &str = "249917230";
        let mut uids = Vec::new();
        for index in 0..16 {
            let uid = format!("{}", 249_917_230_u64 + index);
            temp.select_uid(&uid, true)?;
            uids.push(uid);
        }
        temp.select_uid(ACTIVE, false)?;
        let mut artifacts = String::with_capacity(artifact_count * 380);
        artifacts.push('[');
        for index in 0..artifact_count {
            if index > 0 {
                artifacts.push(',');
            }
            let rarity = if index % 30 == 0 {
                3
            } else if index % 10 == 0 {
                4
            } else {
                5
            };
            let _ = write!(
                artifacts,
                r#"{{"setKey":"Set{index}","slotKey":"flower","rarity":{rarity},"mainStatKey":"hp","level":20,"substats":[{{"key":"critRate","value":3.1}},{{"key":"critDMG","value":6.2}},{{"key":"atkPercent","value":4.1}},{{"key":"hpPercent","value":4.7}}],"unactivatedSubstats":[],"location":null,"lock":false}}"#
            );
        }
        artifacts.push(']');
        let mut keys = vec!["Primogem".to_owned(), "Mora".to_owned()];
        for index in 0..material_keys_per_snapshot.saturating_sub(2) {
            keys.push(format!("Material{index}"));
        }
        temp.write(|tx| {
            for key in &keys {
                tx.execute("INSERT INTO material_catalog (good_key) VALUES (?1)", [key])?;
            }
            for uid in &uids {
                tx.execute(
                    "INSERT INTO account_profile_cache
                        (uid, nickname, region_name, updated_at)
                     VALUES (?1, ?2, '天空岛', 1)",
                    rusqlite::params![uid, format!("玩家{uid}")],
                )?;
            }
            let mut snapshot = tx.prepare(
                "INSERT INTO inventory_snapshots
                    (uid, captured_at, captured_nanos, source, good_version,
                     weapons_json, artifacts_json, coverage)
                 VALUES (?1, ?2, ?3, 'Genshin-Go', 3, '[]', ?4, 7)",
            )?;
            let mut material = tx.prepare(
                "INSERT INTO inventory_materials (snapshot_id, good_key, quantity)
                 VALUES (?1, ?2, ?3)",
            )?;
            for index in 0..57_i64 {
                let uid = &uids[if index < 12 {
                    0
                } else {
                    1 + usize::try_from((index - 12) / 3).unwrap_or(0)
                }];
                snapshot.execute(rusqlite::params![
                    uid,
                    format!("2026-12-{:02}T00:00:00Z", 1 + index % 28),
                    index * 1_000_000,
                    artifacts
                ])?;
                let id = tx.last_insert_rowid();
                for (position, key) in keys.iter().enumerate() {
                    let quantity = if key == "Primogem" {
                        u32::try_from(10_000 + index * 10).unwrap_or(0)
                    } else if key == "Mora" {
                        u32::try_from(1_000_000 + index * 1_000).unwrap_or(0)
                    } else {
                        let position = i64::try_from(position).unwrap_or(0);
                        u32::try_from(index * 100 + position % 100).unwrap_or(0)
                    };
                    material.execute(rusqlite::params![id, key, quantity])?;
                }
            }
            Ok(())
        })?;
        Ok((ACTIVE.to_owned(), uids))
    }

    fn build_bridge(temp: &TempDb) -> Result<(AccountBridge, Signal<Profile>), String> {
        let db = Ok((*temp).clone());
        let profile = signal(temp.load_profile()?);
        let revisions = RoleDataRevisions::new();
        let miyoushe: Rc<dyn MiyoushePort> = Rc::new(NoopMiyoushePort);
        let overview =
            AccountOverviewSession::new(db.clone(), Rc::clone(&miyoushe), profile, revisions, None);
        let controls = AccountControls::new(profile);
        let community = CommunitySignIn::new(db.clone(), &miyoushe, profile);
        let game = GameSignIn::new(db.clone(), &miyoushe, profile);
        let bridge = AccountBridge::new(
            controls,
            db,
            Rc::clone(&miyoushe),
            profile,
            revisions,
            overview,
            community,
            game,
        );
        Ok((bridge, profile))
    }

    fn run_regression() -> Result<(), String> {
        const ARTIFACTS: usize = 240;
        let temp = TempDb::open("genshin-go-311-bridge")?;
        let (active, uids) = seed_fixture(&temp, ARTIFACTS, 16)?;
        let (bridge, profile) = build_bridge(&temp)?;
        let target = uids
            .iter()
            .find(|uid| *uid != &active)
            .ok_or("missing non-active uid")?
            .clone();

        genshin_go_core::local_db::reset_overview_metrics_read_count();
        genshin_go_core::local_db::reset_space_summary_read_count();
        genshin_go_core::inventory::store::reset_inventory_decode_count();
        let snapshot = bridge.snapshot();
        assert_eq!(snapshot.spaces.uids.len(), 16);
        let active_row = snapshot
            .spaces
            .uids
            .iter()
            .find(|row| row.uid == active)
            .ok_or("missing active row")?;
        assert_eq!(active_row.snapshot_count, 12);
        assert!(active_row.summary.contains(&format!("玩家{active}")));
        assert!(active_row.summary.contains("天空岛"));
        assert!(active_row.summary.contains("12 份快照"));
        assert_eq!(genshin_go_core::local_db::overview_metrics_read_count(), 0);
        assert_eq!(genshin_go_core::local_db::space_summary_read_count(), 1);
        assert_eq!(
            genshin_go_core::inventory::store::inventory_decode_count(),
            0
        );

        bridge.overview.reload_now();
        assert_eq!(genshin_go_core::local_db::overview_metrics_read_count(), 1);
        assert_eq!(
            genshin_go_core::inventory::store::inventory_decode_count(),
            0
        );
        let metrics = bridge.overview.metrics_value();
        assert_eq!(metrics.snapshot_count, 12);
        assert_eq!(metrics.artifact_total, Some(ARTIFACTS));

        let started = Instant::now();
        bridge.remove_uid_space(&target);
        let elapsed = started.elapsed();
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "removing non-active UID space took {elapsed:?}"
        );
        assert_eq!(
            profile.get_untracked().active_uid.as_deref(),
            Some(active.as_str())
        );
        assert!(!profile.get_untracked().uids.contains(&target));
        let snapshot = bridge.snapshot();
        assert_eq!(snapshot.spaces.uids.len(), 15);
        assert!(!snapshot.spaces.uids.iter().any(|row| row.uid == target));
        let message = snapshot
            .spaces
            .message
            .as_ref()
            .ok_or("missing success message")?;
        assert_eq!(message.message, format!("已移除 UID {target} 的数据空间"));
        bridge.overview.reload_now();
        let metrics = bridge.overview.metrics_value();
        assert_eq!(metrics.snapshot_count, 12);
        assert_eq!(metrics.artifact_total, Some(ARTIFACTS));
        assert_eq!(
            genshin_go_core::inventory::store::inventory_decode_count(),
            0
        );
        assert_eq!(temp.load_uid_space_summaries()?.len(), 15);
        assert_eq!(temp.load_account_profile_cache(&target)?, None);
        assert!(temp.load_account_profile_cache(&active)?.is_some());
        Ok(())
    }

    fn run_benchmark() -> Result<(), String> {
        let temp = TempDb::open("genshin-go-311-bridge-bench")?;
        let seed_started = Instant::now();
        let (active, uids) = seed_fixture(&temp, 2_800, 1_385)?;
        eprintln!("bridge seed fixture: {:?}", seed_started.elapsed());
        let (bridge, _profile) = build_bridge(&temp)?;
        genshin_go_core::local_db::reset_overview_metrics_read_count();
        genshin_go_core::local_db::reset_space_summary_read_count();
        genshin_go_core::inventory::store::reset_inventory_decode_count();
        let started = Instant::now();
        let snapshot = bridge.snapshot();
        eprintln!(
            "bridge snapshot once: {:?} spaces={}",
            started.elapsed(),
            snapshot.spaces.uids.len()
        );
        let started = Instant::now();
        bridge.overview.reload_now();
        eprintln!("overview reload_now: {:?}", started.elapsed());
        let target = uids
            .iter()
            .find(|uid| *uid != &active)
            .ok_or("missing target")?;
        let started = Instant::now();
        bridge.remove_uid_space(target);
        let snapshot = bridge.snapshot();
        eprintln!(
            "delete uid space + snapshot: {:?} spaces={}",
            started.elapsed(),
            snapshot.spaces.uids.len()
        );
        eprintln!(
            "reads after delete chain: overview={} summaries={} inventory_decodes={}",
            genshin_go_core::local_db::overview_metrics_read_count(),
            genshin_go_core::local_db::space_summary_read_count(),
            genshin_go_core::inventory::store::inventory_decode_count()
        );
        Ok(())
    }

    #[component]
    fn BridgeRegression311() -> impl IntoElement {
        let result = run_regression();
        RESULT.with(|slot| *slot.borrow_mut() = Some(result));
        view()
    }

    #[component]
    fn BridgeBenchmark311() -> impl IntoElement {
        let result = run_benchmark();
        RESULT.with(|slot| *slot.borrow_mut() = Some(result));
        view()
    }

    #[test]
    fn removing_non_active_uid_space_keeps_active_metrics_light_and_isolated() {
        let mut core = Core::new(ApproxTextEngine, size(px(200.0), px(200.0)));
        core.mount_root(&Root::of::<BridgeRegression311>());
        let _ = core.commit();
        let result = RESULT.with(|slot| slot.borrow_mut().take());
        assert_eq!(result, Some(Ok(())));
    }

    #[test]
    #[ignore = "manual #311 performance benchmark"]
    fn benchmark_bridge_311() {
        let mut core = Core::new(ApproxTextEngine, size(px(200.0), px(200.0)));
        core.mount_root(&Root::of::<BridgeBenchmark311>());
        let _ = core.commit();
        let result = RESULT.with(|slot| slot.borrow_mut().take());
        assert_eq!(result, Some(Ok(())));
    }

    fn run_large_311() -> Result<(), String> {
        const ACTIVE: &str = "123456789";
        const REMOVED: &str = "987654321";
        let temp = TempDb::with_uids("genshin-go-311-large-profile", &[ACTIVE, REMOVED])?;
        let data = crate::encyclopedia::Data::parse(&crate::encyclopedia::bundled_bytes()?)?;
        let active_fixture = crate::profile_fixture_seed::seed_large_profile(&temp, ACTIVE, &data)?;
        let removed_fixture =
            crate::profile_fixture_seed::seed_large_profile(&temp, REMOVED, &data)?;
        assert_eq!(active_fixture.characters.len(), 90);
        assert_eq!(removed_fixture.characters.len(), 90);
        assert!(active_fixture.artifacts >= 800);
        assert!(active_fixture.materials >= 1200);
        temp.select_uid(ACTIVE, false)?;
        let (bridge, profile) = build_bridge(&temp)?;

        genshin_go_core::local_db::reset_overview_metrics_read_count();
        genshin_go_core::local_db::reset_space_summary_read_count();
        genshin_go_core::inventory::store::reset_inventory_decode_count();
        let snapshot = bridge.snapshot();
        assert_eq!(snapshot.spaces.uids.len(), 2);
        assert_eq!(genshin_go_core::local_db::overview_metrics_read_count(), 0);
        assert_eq!(
            genshin_go_core::local_db::space_summary_read_count(),
            1,
            "UID spaces summary should use one lightweight SQL query"
        );
        assert_eq!(
            genshin_go_core::inventory::store::inventory_decode_count(),
            0,
            "opening account spaces must not decode large inventory JSON"
        );

        let started = Instant::now();
        bridge.remove_uid_space(REMOVED);
        let elapsed = started.elapsed();
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "removing a non-active 90-character UID space took {elapsed:?}"
        );
        assert_eq!(profile.get_untracked().active_uid.as_deref(), Some(ACTIVE));
        assert!(!profile.get_untracked().uids.contains(&REMOVED.to_owned()));
        assert_eq!(
            genshin_go_core::inventory::store::inventory_decode_count(),
            0
        );
        let after = bridge.snapshot();
        assert_eq!(after.spaces.uids.len(), 1);
        assert_eq!(after.spaces.uids[0].uid, ACTIVE);
        assert!(temp.load_account_profile_cache(REMOVED)?.is_none());
        Ok(())
    }

    #[component]
    fn BridgeLarge311() -> impl IntoElement {
        let result = run_large_311();
        RESULT.with(|slot| *slot.borrow_mut() = Some(result));
        view()
    }

    #[test]
    fn removing_non_active_large_90_character_space_stays_light() {
        let mut core = Core::new(ApproxTextEngine, size(px(200.0), px(200.0)));
        core.mount_root(&Root::of::<BridgeLarge311>());
        let _ = core.commit();
        let result = RESULT.with(|slot| slot.borrow_mut().take());
        assert_eq!(result, Some(Ok(())));
    }
}
