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
    /// Label of the UID space switcher button.
    pub uid_switcher_label: String,
    /// Tooltip of the UID space switcher button.
    pub uid_switcher_tooltip: String,
    /// Optional single primary call to action.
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
    /// Relationship between the active UID and the `MiYouShe` account.
    pub relation: String,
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
    /// Source summary line.
    pub source_text: String,
    /// Tooltip of the source summary line.
    pub source_tooltip: String,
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

/// One UID space switch button.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct UidSpaceSnapshot {
    /// Game UID of the space.
    pub uid: String,
    /// Button label.
    pub label: String,
    /// Switch button test id.
    pub test_id: String,
    /// Remove-space button test id.
    pub remove_test_id: String,
    /// Whether this is the active space.
    pub active: bool,
    /// Whether this UID is bound to the saved `MiYouShe` account.
    pub bound: bool,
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
    /// Whether this row is today.
    pub today: bool,
    /// Row test id.
    pub test_id: String,
}

/// Community sign-in card and calendar state.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct CommunitySnapshot {
    /// Whether the card is visible for the saved account.
    pub visible: bool,
    /// Status line text.
    pub status_label: String,
    /// Today's reward text.
    pub reward_label: String,
    /// Optional delivery-check notice.
    pub notice: Option<NoticeSnapshot>,
    /// Whether sign-in requires a fresh scan.
    pub needs_renewal: bool,
    /// Manual retry or reward-check button label.
    pub retry_label: Option<String>,
    /// Seven Beijing dates, newest first.
    pub days: Vec<CommunityDaySnapshot>,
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
    /// Seven day history rows, newest first.
    pub rows: Vec<String>,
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

    fn snapshot(&self) -> AccountSnapshot {
        let state = self.profile.get();
        let community_renewal = self.community.needs_renewal().get();
        let game_renewal = self.game.needs_renewal().get();
        let needs_renewal = community_renewal || game_renewal;
        let scan = self.controls.scan.get();
        let idle = scan == Scan::Idle;
        let scan_snapshot = scan_snapshot(&scan, &self.controls);
        let header = header_snapshot(&state, &scan, needs_renewal, self.overview.is_refreshing());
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
        let overview = self.overview_snapshot(&state);
        let spaces = self.spaces_snapshot(&state);
        let community = self.community.card_state();
        let game = self.game.card_state();
        let (tone, status_title, status_subtitle) =
            overview::sidebar_auth_status(&state, &self.community, &self.game);
        let cached_profile = self.overview.cached_profile_value();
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
                reward_label: community.reward_label,
                notice: community.notice.as_ref().map(notice_snapshot),
                needs_renewal: community.needs_renewal,
                retry_label: community.retry_label,
                days: community
                    .days
                    .into_iter()
                    .map(|day| CommunityDaySnapshot {
                        test_id: format!("community-sign-in-day-{}", day.date),
                        date: day.date,
                        status: day.status,
                        reward: day.reward,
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
                rows: game.rows,
            },
        }
    }

    fn overview_snapshot(&self, state: &Profile) -> OverviewSnapshot {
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
        let cached = self.overview.cached_profile_value();
        let metrics = self.overview.metrics_value();
        let refreshing = self.overview.is_refreshing();
        let uid = overview::target_profile_uid(state).unwrap_or_else(|| "—".to_owned());
        let relation = match state.account.as_ref() {
            Some(_) if overview::is_bound_uid(state) => "已关联米哈游账号",
            Some(_) => "未绑定米哈游账号",
            None => "本地游戏数据",
        };
        let hero = HeroSnapshot {
            display_name: overview::account_display_name(
                state,
                cached.as_ref(),
                refreshing,
                "本地游戏空间",
            ),
            region_name: cached.as_ref().and_then(|cache| cache.region_name.clone()),
            relation: relation.to_owned(),
            uid_full: uid.clone(),
            uid_masked: overview::mask_uid(&uid),
            avatar_src: self.overview.avatar_uri_value(),
            adventure_rank: cached
                .as_ref()
                .and_then(|cache| cache.adventure_rank)
                .map_or_else(|| "—".to_owned(), |rank| rank.to_string()),
            active_days: cached
                .as_ref()
                .and_then(|cache| cache.active_days)
                .map_or_else(|| "—".to_owned(), overview::format_grouped_u32),
            achievements: {
                let chronicle = cached.as_ref().and_then(|cache| cache.achievement_number);
                let local = metrics.local_achievement_count;
                match chronicle {
                    Some(count) => overview::format_grouped_u32(count),
                    None if local > 0 => overview::format_grouped_usize(local),
                    None => "—".to_owned(),
                }
            },
            friendship: cached
                .as_ref()
                .and_then(|cache| cache.full_fetter_avatar_num)
                .map_or_else(|| "—".to_owned(), |count| count.to_string()),
            abyss: cached
                .as_ref()
                .and_then(|cache| cache.spiral_abyss.clone())
                .unwrap_or_else(|| "—".to_owned()),
            theater: cached
                .as_ref()
                .and_then(|cache| cache.role_combat_round)
                .map_or_else(|| "—".to_owned(), |round| format!("第 {round} 幕")),
        };
        let data_overview = (state.active_uid.is_some() || state.account.is_some())
            .then(|| data_overview_snapshot(state, cached.as_ref(), &metrics));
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
                    UidSpaceSnapshot {
                        uid: uid.clone(),
                        label: if active {
                            format!("UID {uid}（当前）")
                        } else {
                            format!("切换至 UID：{uid}")
                        },
                        test_id: format!("account-switch-uid-{uid}"),
                        remove_test_id: format!("account-remove-uid-{uid}"),
                        active,
                        bound,
                    }
                })
                .collect(),
            history_uid: active_uid,
            history_managing: self.history_managing.get(),
            message: self.spaces_message.get().as_ref().map(notice_snapshot),
        }
    }
}

fn scan_snapshot(scan: &Scan, controls: &AccountControls) -> ScanSnapshot {
    let (kind, qr_svg, qr_error) = match scan {
        Scan::Idle => ("idle".to_owned(), None, None),
        Scan::Creating => ("creating".to_owned(), None, None),
        Scan::Ready(url) => match qr_image(url) {
            Ok(svg) => ("ready".to_owned(), Some(svg), None),
            Err(error) => ("ready".to_owned(), None, Some(error)),
        },
        Scan::Verifying => ("verifying".to_owned(), None, None),
        Scan::Retry => ("retry".to_owned(), None, None),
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
) -> HeaderSnapshot {
    let idle = *scan == Scan::Idle;
    let uid_switcher_label = state
        .active_uid
        .as_ref()
        .map_or_else(|| "切换 UID".to_owned(), |uid| format!("切换 UID · {uid}"));
    let uid_switcher_tooltip = state.active_uid.as_ref().map_or_else(
        || "打开 UID 空间管理，切换或创建游戏 UID 数据空间".to_owned(),
        |uid| format!("打开 UID 空间管理，切换或创建游戏 UID 数据空间（当前 UID {uid}）"),
    );
    let primary_action = state.account.as_ref().map_or_else(
        || {
            (state.active_uid.is_some() && idle).then(|| PrimaryActionSnapshot {
                kind: "add".to_owned(),
                label: "扫码添加米哈游账号".to_owned(),
                enabled: true,
            })
        },
        |_| {
            if needs_renewal {
                idle.then(|| PrimaryActionSnapshot {
                    kind: "renew".to_owned(),
                    label: "重新扫码续期".to_owned(),
                    enabled: true,
                })
            } else {
                Some(PrimaryActionSnapshot {
                    kind: "refresh".to_owned(),
                    label: if refreshing {
                        "正在刷新资料…".to_owned()
                    } else {
                        "刷新米游社资料".to_owned()
                    },
                    enabled: !refreshing && idle,
                })
            }
        },
    );
    HeaderSnapshot {
        uid_switcher_label,
        uid_switcher_tooltip,
        primary_action,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "maps the six compact data overview metric cards at one shared projection site"
)]
fn data_overview_snapshot(
    state: &Profile,
    cached: Option<&genshin_go_core::model::AccountProfileCache>,
    metrics: &genshin_go_core::model::UidOverviewMetrics,
) -> DataOverviewSnapshot {
    let has_chronicle = state.account.is_some() || cached.is_some_and(|cache| cache.updated_at > 0);
    let source = match (has_chronicle, state.active_uid.is_some()) {
        (true, true) => "米游社资料 + 本地记录",
        (true, false) => "米游社资料",
        (false, true) => "本地记录",
        (false, false) => "尚未选择游戏 UID",
    };
    let mora = DataMetricSnapshot {
        title: "摩拉".to_owned(),
        value: metrics
            .mora
            .map(u64::from)
            .map_or_else(|| "—".to_owned(), overview::format_mora_value),
        delta: overview::format_mora_delta(metrics.mora_delta, metrics.snapshot_count),
        card_test_id: "account-metric-mora-card".to_owned(),
        value_test_id: "account-metric-mora-value".to_owned(),
        delta_test_id: "account-metric-mora-delta".to_owned(),
        action_label: None,
        action_target: None,
    };
    let wishes = DataMetricSnapshot {
        title: "祈愿记录".to_owned(),
        value: overview::format_grouped_usize(metrics.wish_count),
        delta: if metrics.wish_count > 0 {
            "已保存".to_owned()
        } else {
            "导入 UIGF 记录".to_owned()
        },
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
    let characters_delta = if metrics.local_character_count.is_some_and(|count| count > 0) {
        "查看已拥有角色"
    } else if cached.and_then(|cache| cache.avatar_number).is_some() {
        "米游社资料"
    } else {
        "查看已拥有角色"
    };
    let characters = DataMetricSnapshot {
        title: "已拥有角色".to_owned(),
        value: characters_value,
        delta: characters_delta.to_owned(),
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
        delta: overview::format_count_delta(
            metrics.weapon_delta,
            metrics.snapshot_count,
            "暂无快照",
        ),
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
        delta: overview::format_count_delta(
            metrics.artifact_delta,
            metrics.snapshot_count,
            "暂无快照",
        ),
        card_test_id: "account-metric-artifacts-card".to_owned(),
        value_test_id: "account-metric-artifacts-value".to_owned(),
        delta_test_id: "account-metric-artifacts-delta".to_owned(),
        action_label: Some("查看背包仓库".to_owned()),
        action_target: Some("inventory".to_owned()),
    };
    let low_artifacts = DataMetricSnapshot {
        title: "4 星 / 3 星圣遗物".to_owned(),
        value: overview::low_artifact_display(metrics),
        delta: overview::format_pair_delta(
            metrics.artifact_four_delta,
            metrics.artifact_three_delta,
            metrics.snapshot_count,
        ),
        card_test_id: "account-metric-low-artifacts-card".to_owned(),
        value_test_id: "account-metric-low-artifacts-value".to_owned(),
        delta_test_id: "account-metric-low-artifacts-delta".to_owned(),
        action_label: Some("查看圣遗物".to_owned()),
        action_target: Some("inventory".to_owned()),
    };
    DataOverviewSnapshot {
        source_text: format!("来源：{source} · 已存 {} 份快照", metrics.snapshot_count),
        source_tooltip: "米游社资料与本机记录".to_owned(),
        metrics: vec![mora, wishes, characters, weapons, artifacts, low_artifacts],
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
        with_bridge(|bridge| {
            match bridge
                .db
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|db| db.delete_uid_space(&uid))
            {
                Ok(state) => {
                    bridge.history_managing.set(false);
                    bridge.profile.set(state);
                    bridge.overview.reload_now();
                    bridge.revisions.notify(RoleDataChanges::all());
                    bridge.spaces_message.set(Some(Notice::success(format!(
                        "已移除 UID {uid} 的数据空间"
                    ))));
                }
                Err(error) => bridge
                    .spaces_message
                    .set(Some(danger(format!("移除 UID 数据空间失败：{error}")))),
            }
        })
    }

    /// Requests a retry or reward-delivery check for today's community sign-in.
    pub(crate) fn retry_community_sign_in(_cx: &mut ModuleCx) -> AccountSnapshot {
        with_bridge(|bridge| bridge.community.retry())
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
