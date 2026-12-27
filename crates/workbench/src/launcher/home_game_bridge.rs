//! Strongly typed native bridge for the TSX Home and Game Management pages.
//!
//! The workbench keeps ownership of every directory, install, launch, capture,
//! playtime and preset state machine. This module projects their current state
//! into one typed snapshot and exposes fire-and-forget actions over
//! `genshin-go/native`. A single mounted effect posts changed snapshots to the
//! active page listener; page switches or component teardown unsubscribe with
//! a matching token so stale callbacks never leak or overwrite newer state.

use super::{DirectoryControls, SignInOutcome, bump_receipt, sign_in_badge};
use super::{DirectoryPurpose, SavedDirectory, find_installations, select};
use crate::accounts::{AccountOverviewSession, overview};
use crate::daily_note::{DailyNoteSession, HomeDailyNoteSnapshot};
use crate::error_text::{Notice, NoticeSnapshot, danger, tone_key};
#[cfg(not(target_os = "windows"))]
use crate::game_install::GameInstallSnapshot;
#[cfg(target_os = "windows")]
use crate::game_install::{DirectoryTaskKind, GameInstallSnapshot};
use crate::game_proxy::GameProxyAccess;
#[cfg(target_os = "windows")]
use crate::playtime::PlaytimeSession;
#[cfg(target_os = "windows")]
use crate::presets::auto_wear::AutoWearSession;
use crate::profile::Profile;
#[cfg(target_os = "windows")]
use crate::{community_sign_in::CommunitySignIn, game_sign_in::GameSignIn};
use genshin_go_core::model::UidOverviewMetrics;
use nsh_core::prelude::*;
use serde_json::Value;
use std::{cell::Cell, path::Path, rc::Rc};

/// One discovered official installation candidate and its config version.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct InstallationCandidateSnapshot {
    /// Discovered installation directory path.
    pub path: String,
    /// `config.ini` client version, or empty when unavailable.
    pub version: String,
}

/// Current directory discovery and default-installation projection.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX page consumes independent capability and state flags together"
)]
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct InstallationSnapshot {
    /// Every discovered official installation path.
    pub directories: Vec<String>,
    /// Discovered candidates with their client versions.
    pub candidates: Vec<InstallationCandidateSnapshot>,
    /// The explicitly chosen candidate among multiple discoveries.
    pub candidate: Option<String>,
    /// The candidate the confirm action would save right now.
    pub selected_candidate: Option<String>,
    /// Whether confirming the selected candidate is currently allowed.
    pub can_confirm_candidate: bool,
    /// Player-facing default directory text shared by Home and Game Management.
    pub saved_text: String,
    /// Saved default state key: `none`, `valid` or `invalid`.
    pub saved_state: String,
    /// Raw saved default directory path, or empty when none is saved.
    pub saved_path: String,
    /// Installed client version read from `config.ini`.
    pub client_version: String,
    /// Formatted free space of the saved directory volume.
    pub free_space_label: String,
    /// Whether a valid default directory is ready for launch.
    pub ready: bool,
    /// Whether the Game Management directory form is open.
    pub editing: bool,
    /// Whether a native directory picker is open.
    pub picking: bool,
    /// Current directory notice banner.
    pub message: Option<NoticeSnapshot>,
    /// Dedicated warning for an invalid saved default directory.
    pub saved_error: Option<NoticeSnapshot>,
    /// Dedicated validation error for a manually entered directory.
    pub manual_error: Option<NoticeSnapshot>,
    /// Latest one-shot directory operation receipt.
    pub receipt: Option<NoticeSnapshot>,
    /// Monotonic receipt sequence for notification center delivery.
    pub receipt_seq: u32,
    /// Whether Home should offer the empty-state existing-directory picker.
    pub empty_home: bool,
    /// Whether the desktop host can install the game.
    pub supports_install: bool,
    /// Whether the install session may start a fresh download picker now.
    pub can_offer_install: bool,
}

/// Ordinary game launch button state.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct LaunchSnapshot {
    /// Whether a valid default directory makes the launch button visible.
    pub ready: bool,
    /// Launch label reflecting whether plugin injection is ready.
    pub label: String,
    /// Whether one launch request is already running.
    pub launching: bool,
}

/// Built-in capture received-category progress.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX sync chips consume the four independent category flags together"
)]
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct CaptureProgressSnapshot {
    /// Whether the login UID has been recognized.
    pub uid: bool,
    /// Whether the owned-roster category arrived.
    pub roster: bool,
    /// Whether inventory items arrived.
    pub inventory: bool,
    /// Whether achievement progress arrived.
    pub achievements: bool,
}

impl From<super::CaptureProgress> for CaptureProgressSnapshot {
    fn from(progress: super::CaptureProgress) -> Self {
        Self {
            uid: progress.uid,
            roster: progress.roster,
            inventory: progress.inventory,
            achievements: progress.achievements,
        }
    }
}

/// Built-in capture preparation and synchronization status.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct CaptureSnapshot {
    /// Current capture notice, kept after a sync ends.
    pub message: Option<NoticeSnapshot>,
    /// Phase key: `idle`, `preparing`, `launching` or `synchronizing`.
    pub phase: String,
    /// Received category progress for the four live sync chips.
    pub progress: CaptureProgressSnapshot,
}

/// Home daily sign-in card projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct HomeSignInSnapshot {
    /// Whether a `MiYouShe` account is authorized.
    pub account_bound: bool,
    /// Badge text derived from both sign-in outcomes.
    pub badge_label: String,
    /// Badge tone key.
    pub badge_tone: String,
    /// Authorized `MiYouShe` account identifier.
    pub account_id: String,
    /// Verified game role line (`UID ...`).
    pub role_label: String,
    /// Community sign-in row value.
    pub community_value: String,
    /// Whether community sign-in is failed or blocked.
    pub community_failed: bool,
    /// Game sign-in row value.
    pub game_value: String,
    /// Whether game sign-in is failed or blocked.
    pub game_failed: bool,
    /// One-click community retry or reward-check label when available.
    pub community_action_label: Option<String>,
    /// One-click game manual sign-in or retry label when available.
    pub game_action_label: Option<String>,
}

/// Home current data space card projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct CurrentSpaceSnapshot {
    /// Number of local UID spaces as a label.
    pub spaces_label: String,
    /// Active UID or the not-selected fallback label.
    pub uid_label: String,
    /// Whether a game UID is currently selected.
    pub has_uid: bool,
    /// Owned character count label.
    pub character_count: String,
    /// Saved wish draw count label.
    pub wish_count: String,
    /// Inventory weapon and artifact count label.
    pub inventory_count: String,
    /// Completed local achievement count label.
    pub achievement_count: String,
}

/// Home artifact preset and in-game agent card projection.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX preset card consumes independent capability and state flags together"
)]
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PresetSnapshot {
    /// Proxy connection status label.
    pub label: String,
    /// Proxy connection status detail.
    pub detail: String,
    /// Whether preset editing and wearing are writable now.
    pub writable: bool,
    /// Badge tone key.
    pub tone: String,
    /// Read-only explanation while writes are unavailable.
    pub read_only_hint: Option<String>,
    /// Whether global automatic wear is supported on this platform.
    pub auto_wear_supported: bool,
    /// Whether the global automatic wear switch is enabled.
    pub auto_wear_enabled: bool,
    /// Whether the game proxy can apply automatic wear right now.
    pub auto_wear_available: bool,
    /// Whether the switch may be toggled now.
    pub auto_wear_switch_enabled: bool,
    /// Player-facing automatic wear state label.
    pub auto_wear_state: String,
    /// Latest automatic wear summary, when recorded.
    pub auto_wear_result: Option<String>,
    /// Latest automatic wear error or offline hint.
    pub auto_wear_error: Option<String>,
    /// Whether the first-time risk confirmation dialog is open.
    pub auto_wear_confirming: bool,
}

/// One day row of the playtime history chart.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlaytimeDaySnapshot {
    /// Local date label, with `（今天）` for today.
    pub label: String,
    /// Formatted duration.
    pub duration: String,
    /// Fraction of the largest day, from 0 to 1.
    pub fraction: f32,
    /// Whether this row is today.
    pub today: bool,
    /// Whether any time was recorded this day.
    pub has_time: bool,
}

/// One recent playtime session row.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlaytimeSessionSnapshot {
    /// Stable key for the row.
    pub key: String,
    /// Local start timestamp.
    pub start_label: String,
    /// Local end timestamp or live-state label.
    pub end_label: String,
    /// Formatted effective duration.
    pub duration_label: String,
    /// Whether this session is still running.
    pub running: bool,
    /// Whether this session crossed local midnight.
    pub cross_day: bool,
    /// Whether this session started within the recent seven-day window.
    pub recent: bool,
}

/// Playtime summary, metrics, seven-day history and recent sessions.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PlaytimeSnapshot {
    /// Whether playtime tracking is available on this platform.
    pub supported: bool,
    /// Optional playtime error notice.
    pub error: Option<NoticeSnapshot>,
    /// Whether there are no live or stored sessions.
    pub empty: bool,
    /// Whether the game process is currently running.
    pub running: bool,
    /// Status badge text.
    pub badge_label: String,
    /// First home summary fragment.
    pub summary_first: String,
    /// Optional second home summary fragment.
    pub summary_second: Option<String>,
    /// Total effective duration.
    pub total_label: String,
    /// Today's effective duration.
    pub today_label: String,
    /// Last seven days' effective duration.
    pub week_label: String,
    /// Current month's effective duration.
    pub month_label: String,
    /// Total effective session count.
    pub count_label: String,
    /// Total effective duration in seconds for front-end averages.
    pub total_seconds: u64,
    /// Effective session count as a number for front-end averages.
    pub session_count: u64,
    /// Seven daily rows, today first.
    pub days: Vec<PlaytimeDaySnapshot>,
    /// Recent sessions, newest first.
    pub sessions: Vec<PlaytimeSessionSnapshot>,
}

/// Complete Home and Game Management page projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct HomeGameSnapshot {
    /// Directory discovery and default directory state.
    pub installation: InstallationSnapshot,
    /// Ordinary game launch state.
    pub launch: LaunchSnapshot,
    /// Built-in capture status.
    pub capture: CaptureSnapshot,
    /// Home daily sign-in card.
    pub sign_in: HomeSignInSnapshot,
    /// Home real-time daily note card.
    pub daily_note: HomeDailyNoteSnapshot,
    /// Home current data space card.
    pub current_space: CurrentSpaceSnapshot,
    /// Home preset and in-game agent card.
    pub preset: PresetSnapshot,
    /// Game Management install, update, verify and preload task card.
    pub install: GameInstallSnapshot,
    /// Machine-wide playtime state.
    pub playtime: PlaytimeSnapshot,
}

struct HomeSpaceCounts {
    characters: String,
    wishes: String,
    inventory: String,
    achievements: String,
}

fn home_space_counts(
    has_uid: bool,
    metrics: &UidOverviewMetrics,
    cached_avatar_number: Option<u32>,
) -> HomeSpaceCounts {
    if !has_uid {
        return HomeSpaceCounts {
            characters: "—".into(),
            wishes: "—".into(),
            inventory: "—".into(),
            achievements: "—".into(),
        };
    }
    let characters = metrics
        .local_character_count
        .filter(|&count| count > 0)
        .or_else(|| cached_avatar_number.and_then(|count| usize::try_from(count).ok()))
        .or(metrics.local_character_count)
        .map_or_else(
            || "—".into(),
            |count| format!("{} 名", overview::format_grouped_usize(count)),
        );
    let wishes = format!("{} 抽", overview::format_grouped_usize(metrics.wish_count));
    let inventory = match (metrics.weapon_count, metrics.artifact_total) {
        (None, None) => "—".into(),
        (weapons, artifacts) => format!(
            "{} 件",
            overview::format_grouped_usize(
                weapons.unwrap_or(0).saturating_add(artifacts.unwrap_or(0))
            )
        ),
    };
    let achievements = format!(
        "{} 项",
        overview::format_grouped_usize(metrics.local_achievement_count)
    );
    HomeSpaceCounts {
        characters,
        wishes,
        inventory,
        achievements,
    }
}

/// Result of subscribing a page listener; the token releases only this listener.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct HomeGameSubscription {
    /// Subscription token required by `unsubscribe`.
    pub token: u32,
    /// Snapshot at subscription time.
    pub snapshot: HomeGameSnapshot,
}

#[derive(Clone)]
pub(crate) struct HomeGameBridge {
    owner: Owner,
    directory: Option<DirectoryControls>,
    profile: Signal<Profile>,
    overview: AccountOverviewSession,
    #[cfg(target_os = "windows")]
    community_sign_in: CommunitySignIn,
    #[cfg(target_os = "windows")]
    game_sign_in: GameSignIn,
    game_proxy: GameProxyAccess,
    install: Option<Rc<crate::game_install::InstallSession>>,
    #[cfg(target_os = "windows")]
    playtime: Option<PlaytimeSession>,
    #[cfg(target_os = "windows")]
    auto_wear: Option<AutoWearSession>,
    daily_note: DailyNoteSession,
    #[cfg(target_os = "windows")]
    encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    #[cfg(target_os = "windows")]
    image_cache: Option<crate::image_cache::ImageCache>,
}

#[derive(Clone, Default)]
struct BridgeSlot(Option<HomeGameBridge>);

#[derive(Clone, Default)]
struct ListenerSlot(Vec<(u32, Callback<HomeGameSnapshot>)>);

thread_local! {
    static NEXT_TOKEN: Cell<u32> = const { Cell::new(1) };
}

impl HomeGameBridge {
    /// Creates a bridge over the shared workbench services.
    #[cfg(target_os = "windows")]
    #[expect(
        clippy::too_many_arguments,
        reason = "the bridge connects the shared workbench services once at shell mount"
    )]
    pub(super) fn new(
        directory: Option<DirectoryControls>,
        install: Option<Rc<crate::game_install::InstallSession>>,
        profile: Signal<Profile>,
        overview: AccountOverviewSession,
        community_sign_in: CommunitySignIn,
        game_sign_in: GameSignIn,
        game_proxy: GameProxyAccess,
        playtime: Option<PlaytimeSession>,
        auto_wear: Option<AutoWearSession>,
        daily_note: DailyNoteSession,
        encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
        image_cache: Option<crate::image_cache::ImageCache>,
    ) -> Self {
        Self {
            owner: Owner::current(),
            directory,
            profile,
            overview,
            community_sign_in,
            game_sign_in,
            game_proxy,
            install,
            playtime,
            auto_wear,
            daily_note,
            encyclopedia,
            image_cache,
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub(super) fn new(
        directory: Option<DirectoryControls>,
        install: Option<Rc<crate::game_install::InstallSession>>,
        profile: Signal<Profile>,
        overview: AccountOverviewSession,
        game_proxy: GameProxyAccess,
        daily_note: DailyNoteSession,
    ) -> Self {
        Self {
            owner: Owner::current(),
            directory,
            profile,
            overview,
            game_proxy,
            install,
            daily_note,
        }
    }

    /// Installs this bridge into the ambient native module slot.
    pub(crate) fn install(&self) {
        global::<BridgeSlot>().set(BridgeSlot(Some(self.clone())));
    }

    fn snapshot(&self) -> HomeGameSnapshot {
        let (installation, launch, capture) = self.directory_snapshot();
        let sign_in = self.sign_in_snapshot();
        let daily_note = self.daily_note.snapshot();
        let current_space = self.current_space_snapshot();
        let preset = self.preset_snapshot();
        let install = self
            .install
            .as_ref()
            .map_or_else(GameInstallSnapshot::default, |session| {
                session.bridge_snapshot()
            });
        #[cfg(target_os = "windows")]
        let playtime = self.playtime.as_ref().map_or_else(
            || PlaytimeSnapshot {
                supported: true,
                ..PlaytimeSnapshot::default()
            },
            PlaytimeSession::bridge_snapshot,
        );
        #[cfg(not(target_os = "windows"))]
        let playtime = PlaytimeSnapshot::default();
        HomeGameSnapshot {
            installation,
            launch,
            capture,
            sign_in,
            daily_note,
            current_space,
            preset,
            install,
            playtime,
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one snapshot collects discovery, saved state, versions, free space and receipts for the directory overview"
    )]
    fn directory_snapshot(&self) -> (InstallationSnapshot, LaunchSnapshot, CaptureSnapshot) {
        let Some(directory) = self.directory.as_ref() else {
            return (
                InstallationSnapshot::default(),
                LaunchSnapshot {
                    label: "启动游戏".into(),
                    ..LaunchSnapshot::default()
                },
                CaptureSnapshot::default(),
            );
        };
        let state = directory.state.get();
        let ready = state.launch_directory().is_some();
        let saved_text = match &state.saved {
            Some(SavedDirectory::Valid(path)) => format!("默认目录：{}", path.display()),
            Some(SavedDirectory::Invalid(path)) => {
                format!("已失效的默认目录：{}", path.display())
            }
            None => "尚未选择默认目录".into(),
        };
        let (saved_state, saved_path) = match &state.saved {
            Some(SavedDirectory::Valid(path)) => ("valid", path.display().to_string()),
            Some(SavedDirectory::Invalid(path)) => ("invalid", path.display().to_string()),
            None => ("none", String::new()),
        };
        let saved_path_ref = std::path::Path::new(&saved_path);
        let client_version = if saved_path.is_empty() {
            String::new()
        } else {
            directory
                .desktop
                .client_version(saved_path_ref)
                .unwrap_or_default()
        };
        let free_space_label = if saved_path.is_empty() {
            String::new()
        } else {
            directory
                .desktop
                .available_space(saved_path_ref)
                .map_or_else(String::new, crate::game_install::format_bytes)
        };
        let selected_candidate = state
            .chosen_candidate()
            .map(|path| path.display().to_string());
        let candidate = state
            .candidate
            .as_ref()
            .map(|path| path.display().to_string());
        let directories: Vec<String> = state
            .directories
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        let candidates = state
            .directories
            .iter()
            .map(|path| InstallationCandidateSnapshot {
                path: path.display().to_string(),
                version: directory.desktop.client_version(path).unwrap_or_default(),
            })
            .collect();
        let supports_install = directory.desktop.installer().is_some();
        let can_offer_install = self
            .install
            .as_ref()
            .is_some_and(|install| install.can_offer_install());
        let picking = directory.picking.get();
        let installation = InstallationSnapshot {
            directories,
            candidates,
            candidate,
            selected_candidate,
            can_confirm_candidate: state.chosen_candidate().is_some(),
            saved_text,
            saved_state: saved_state.to_owned(),
            saved_path,
            client_version,
            free_space_label,
            ready,
            editing: state.editing,
            picking,
            message: state.message.as_ref().map(Notice::snapshot),
            saved_error: state.saved_error.as_ref().map(Notice::snapshot),
            manual_error: state.manual_error.as_ref().map(Notice::snapshot),
            receipt: state.receipt.as_ref().map(Notice::snapshot),
            receipt_seq: state.receipt_seq,
            empty_home: !ready && state.directories.is_empty(),
            supports_install,
            can_offer_install,
        };
        let launch = LaunchSnapshot {
            ready,
            label: directory.launcher.label().to_owned(),
            launching: directory.launcher.launching().get(),
        };
        let (capture_message, capture_phase, capture_progress) =
            directory.launcher.capture_snapshot();
        let capture = CaptureSnapshot {
            message: capture_message.as_ref().map(Notice::snapshot),
            phase: capture_phase.to_owned(),
            progress: capture_progress.into(),
        };
        (installation, launch, capture)
    }

    #[cfg(target_os = "windows")]
    fn sign_in_snapshot(&self) -> HomeSignInSnapshot {
        let profile = self.profile.get();
        let account_bound = profile.account.is_some();
        let community = SignInOutcome::from_flags(
            self.community_sign_in.signed(),
            self.community_sign_in.failed(),
        );
        let game =
            SignInOutcome::from_flags(self.game_sign_in.signed(), self.game_sign_in.failed());
        let (badge_label, tone) = sign_in_badge(account_bound, community, game);
        let community_failed = self.community_sign_in.failed();
        let game_failed = self.game_sign_in.failed();
        HomeSignInSnapshot {
            account_bound,
            badge_label: badge_label.to_owned(),
            badge_tone: tone_key(tone).to_owned(),
            account_id: profile
                .account
                .as_ref()
                .map_or_else(String::new, |account| account.account_id.clone()),
            role_label: profile
                .account
                .as_ref()
                .map_or_else(String::new, |account| format!("UID {}", account.uid)),
            community_value: self.community_sign_in.card_value(),
            community_failed,
            game_value: self.game_sign_in.card_value(),
            game_failed,
            community_action_label: self.community_sign_in.action_label(),
            game_action_label: self.game_sign_in.action_label(),
        }
    }

    #[cfg(not(target_os = "windows"))]
    fn sign_in_snapshot(&self) -> HomeSignInSnapshot {
        let profile = self.profile.get();
        HomeSignInSnapshot {
            account_bound: profile.account.is_some(),
            ..HomeSignInSnapshot::default()
        }
    }

    fn current_space_snapshot(&self) -> CurrentSpaceSnapshot {
        let profile = self.profile.get();
        let has_uid = profile.active_uid.is_some();
        let metrics = self.overview.metrics_value();
        let cached_avatar_number = self
            .overview
            .cached_profile_value()
            .and_then(|cache| cache.avatar_number);
        let counts = home_space_counts(has_uid, &metrics, cached_avatar_number);
        CurrentSpaceSnapshot {
            spaces_label: format!("{} 个本地空间", profile.uids.len()),
            uid_label: profile
                .active_uid
                .as_ref()
                .map_or_else(|| "尚未选择游戏 UID".into(), |uid| format!("UID {uid}")),
            has_uid,
            character_count: counts.characters,
            wish_count: counts.wishes,
            inventory_count: counts.inventory,
            achievement_count: counts.achievements,
        }
    }

    fn preset_snapshot(&self) -> PresetSnapshot {
        let status = self.game_proxy.status();
        let _ = self.game_proxy.event_revision();
        let writable = status.writable();
        let mut snapshot = PresetSnapshot {
            label: status.label().to_owned(),
            detail: status.detail(),
            writable,
            tone: if writable { "accent" } else { "neutral" }.into(),
            read_only_hint: status.read_only_hint().map(str::to_owned),
            ..PresetSnapshot::default()
        };
        #[cfg(target_os = "windows")]
        if let Some(auto_wear) = self.auto_wear.as_ref() {
            let enabled = auto_wear.is_enabled();
            let available = auto_wear.is_available();
            snapshot.auto_wear_supported = true;
            snapshot.auto_wear_enabled = enabled;
            snapshot.auto_wear_available = available;
            snapshot.auto_wear_switch_enabled = enabled || available;
            snapshot.auto_wear_state = match (enabled, writable) {
                (true, true) => "已开启".into(),
                (true, false) => "已开启（等待代理连接）".into(),
                (false, true) => "已关闭".into(),
                (false, false) => "已关闭（代理离线）".into(),
            };
            snapshot.auto_wear_result = auto_wear
                .last_summary()
                .map(|summary| summary.display_text());
            snapshot.auto_wear_error = auto_wear.error();
            snapshot.auto_wear_confirming = auto_wear.is_confirming();
        }
        snapshot
    }
}

fn daily_note_icon_missing(reason: &'static str) -> Value {
    serde_json::json!({
        "status": "missing",
        "path": Value::Null,
        "reason": reason,
    })
}

#[cfg(target_os = "windows")]
fn resolve_daily_note_icon(
    bridge: &HomeGameBridge,
    request: &Value,
) -> Option<(String, crate::image_cache::Placeholder)> {
    use crate::encyclopedia::Category;
    use crate::image_cache::{ImageCategory, Placeholder};
    let kind = request
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match kind {
        "slot" => {
            let slot = request.get("slot").and_then(Value::as_str)?;
            let key = match slot {
                "resin" => "OriginalResin",
                "expedition" => "CompanionshipEXP",
                "home_coin" => "RealmCurrency",
                "commission" => "AdventureEXP",
                "lixing" => "DustOfEnlightenment",
                _ => return None,
            };
            let encyclopedia = bridge.encyclopedia.as_ref()?;
            let data = encyclopedia.data().ok()?;
            let entry = crate::item_icon::resolve_item_entry(&data, Category::Materials, key)?;
            let url = crate::item_icon::entry_icon_url(&data, entry)?;
            let placeholder = crate::item_icon::placeholder_for_entry(&data, entry);
            Some((url, placeholder))
        }
        "expedition_avatar" => {
            let url = request
                .get("url")
                .and_then(Value::as_str)
                .and_then(crate::item_icon::trusted_https_url)?;
            Some((url, Placeholder::new(ImageCategory::Character)))
        }
        _ => None,
    }
}

/// Forwards changed snapshots to the active page listener.
///
/// Called once from the native bridge host so the effect is owned by
/// the mounted workbench and disposed with it.
pub(crate) fn mount_notifications() {
    let last = stored(Option::<HomeGameSnapshot>::None);
    effect(move || {
        let listeners = global::<ListenerSlot>().get().0;
        if listeners.is_empty() {
            return;
        }
        let Some(bridge) = global::<BridgeSlot>().get().0 else {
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

fn current_snapshot() -> HomeGameSnapshot {
    global::<BridgeSlot>()
        .get_untracked()
        .0
        .map_or_else(HomeGameSnapshot::default, |bridge| bridge.snapshot())
}

fn with_bridge(change: impl FnOnce(&HomeGameBridge)) -> HomeGameSnapshot {
    let Some(bridge) = global::<BridgeSlot>().get_untracked().0 else {
        return HomeGameSnapshot::default();
    };
    change(&bridge);
    bridge.snapshot()
}

fn pick_directory_flow(directory: &DirectoryControls, owner: Owner) {
    if directory.picking.get_untracked() {
        return;
    }
    directory.picking.set(true);
    let DirectoryControls {
        desktop,
        settings,
        state,
        picking,
        ..
    } = directory.clone();
    owner.run(move || {
        spawn(async move {
            match desktop
                .pick_directory(DirectoryPurpose::GameInstallation)
                .await
            {
                Ok(Some(path)) => select(desktop.as_ref(), &settings, state, &path),
                Ok(None) => {}
                Err(error) => {
                    log::warn!("选择游戏目录失败：{error}");
                    state.update(|state| {
                        let notice = danger("目录选择失败。可在游戏管理页手动输入路径。");
                        state.message = Some(notice.clone());
                        state.manual_error = Some(notice.clone());
                        bump_receipt(state, notice);
                    });
                }
            }
            picking.set(false);
        });
    });
}

/// Native Home and Game Management page service.
#[module]
pub struct NativeHomeGame;

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module actions receive string arguments by value from TSX"
)]
impl NativeHomeGame {
    /// Returns an empty snapshot for first render before subscription lands.
    #[must_use]
    pub(crate) fn empty_snapshot() -> HomeGameSnapshot {
        HomeGameSnapshot::default()
    }

    /// Subscribes the active page listener and returns its initial snapshot.
    pub(crate) fn subscribe(
        listener: Callback<HomeGameSnapshot>,
        _cx: &mut ModuleCx,
    ) -> HomeGameSubscription {
        let token = NEXT_TOKEN.with(|next| {
            let token = next.get();
            next.set(token.wrapping_add(1).max(1));
            token
        });
        let mut slot = global::<ListenerSlot>().get_untracked();
        slot.0.push((token, listener));
        global::<ListenerSlot>().set(slot);
        HomeGameSubscription {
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

    /// Requests one community sign-in retry or reward-delivery check from Home.
    pub(crate) fn retry_community_sign_in(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            bridge.community_sign_in.retry();
        })
    }

    /// Requests one manual game sign-in or retry from Home.
    pub(crate) fn request_manual_game_sign_in(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            bridge.game_sign_in.request_manual();
        })
    }

    /// Requests one manual real-time daily note refresh from Home.
    pub(crate) fn refresh_daily_note(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            bridge.daily_note.refresh();
        })
    }

    /// Loads one cached official icon for the Home daily note card or dialog.
    #[cfg(target_os = "windows")]
    pub(crate) async fn daily_note_icon(request: Value) -> Value {
        let Some(bridge) = global::<BridgeSlot>().get_untracked().0 else {
            return daily_note_icon_missing("unavailable");
        };
        let Some(cache) = bridge.image_cache.clone() else {
            return daily_note_icon_missing("unavailable");
        };
        let Some((url, placeholder)) = resolve_daily_note_icon(&bridge, &request) else {
            return daily_note_icon_missing("unresolved");
        };
        if let Some(path) = cache.cached_path_if_present(&url) {
            return serde_json::json!({
                "status": "ready",
                "path": path.to_string_lossy().into_owned(),
                "reason": Value::Null,
            });
        }
        match cache.load(&url, placeholder).await {
            crate::image_cache::ImageOutcome::Cached(path) => serde_json::json!({
                "status": "ready",
                "path": path.to_string_lossy().into_owned(),
                "reason": Value::Null,
            }),
            crate::image_cache::ImageOutcome::Placeholder { failure, .. } => serde_json::json!({
                "status": "failed",
                "path": Value::Null,
                "reason": failure.code(),
            }),
        }
    }

    /// Returns an unavailable daily note icon result on unsupported platforms.
    #[cfg(not(target_os = "windows"))]
    pub(crate) async fn daily_note_icon(_request: Value) -> Value {
        daily_note_icon_missing("unavailable")
    }

    /// Selects one discovered directory candidate.
    pub(crate) fn select_candidate(path: String, _cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            let Some(directory) = bridge.directory.as_ref() else {
                return;
            };
            let candidate = std::path::PathBuf::from(path);
            directory.state.update(|state| {
                if state.directories.contains(&candidate) {
                    state.candidate = Some(candidate);
                }
            });
        })
    }

    /// Saves the currently chosen discovered directory candidate as default.
    pub(crate) fn confirm_candidate(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            let Some(directory) = bridge.directory.as_ref() else {
                return;
            };
            if let Some(path) = directory
                .state
                .with_untracked(|state| state.chosen_candidate().map(Path::to_path_buf))
            {
                select(
                    directory.desktop.as_ref(),
                    &directory.settings,
                    directory.state,
                    &path,
                );
            }
        })
    }

    /// Opens or closes the Game Management directory form.
    pub(crate) fn toggle_directory_editing(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(directory) = bridge.directory.as_ref() {
                directory.state.update(|state| {
                    state.editing = !state.editing;
                    state.manual_error = None;
                });
            }
        })
    }

    /// Rediscovers local game installations and keeps the directory form open.
    pub(crate) fn rediscover_directories(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            let Some(directory) = bridge.directory.as_ref() else {
                return;
            };
            let previous_seq = directory.state.with_untracked(|state| state.receipt_seq);
            let mut refreshed = find_installations(directory.desktop.as_ref(), &directory.settings);
            refreshed.editing = true;
            refreshed.receipt_seq = previous_seq;
            refreshed.manual_error = None;
            let notice = Notice::success("已重新查找本机游戏目录");
            refreshed.message = Some(notice.clone());
            bump_receipt(&mut refreshed, notice);
            directory.state.set(refreshed);
        })
    }

    /// Opens the native folder picker to select an existing game directory.
    pub(crate) fn pick_game_directory(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(directory) = bridge.directory.as_ref() {
                pick_directory_flow(directory, bridge.owner);
            }
        })
    }

    /// Opens the saved valid game directory in the system file manager.
    pub(crate) fn open_directory(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            let Some(directory) = bridge.directory.as_ref() else {
                return;
            };
            let path = directory
                .state
                .with_untracked(|state| state.launch_directory().map(Path::to_path_buf));
            let Some(path) = path else {
                directory.state.update(|state| {
                    let notice = danger("没有可打开的有效游戏目录");
                    state.message = Some(notice.clone());
                    bump_receipt(state, notice);
                });
                return;
            };
            match directory.desktop.open_directory(&path) {
                Ok(()) => directory.state.update(|state| {
                    let notice = Notice::success("已打开游戏目录");
                    state.message = Some(notice.clone());
                    bump_receipt(state, notice);
                }),
                Err(error) => {
                    log::warn!("打开游戏目录失败：{error}");
                    directory.state.update(|state| {
                        let notice = danger(format!("打开目录失败：{error}"));
                        state.message = Some(notice.clone());
                        bump_receipt(state, notice);
                    });
                }
            }
        })
    }

    /// Validates and saves a manually entered game directory.
    pub(crate) fn use_directory(path: String, _cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            let Some(directory) = bridge.directory.as_ref() else {
                return;
            };
            select(
                directory.desktop.as_ref(),
                &directory.settings,
                directory.state,
                Path::new(path.trim().trim_matches('"')),
            );
        })
    }

    /// Requests an ordinary game launch from the saved default directory.
    pub(crate) fn request_launch(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(directory) = bridge.directory.as_ref() {
                directory.launcher.request();
            }
        })
    }

    /// Skips built-in capture preparation during the preparation window.
    pub(crate) fn skip_capture(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(directory) = bridge.directory.as_ref() {
                directory.launcher.skip_capture();
            }
        })
    }

    /// Cancels the active capture synchronization while preserving saved data.
    pub(crate) fn cancel_sync(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(directory) = bridge.directory.as_ref() {
                directory.launcher.cancel_sync();
            }
        })
    }

    /// Opens the install parent directory picker.
    pub(crate) fn pick_install(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.pick();
            }
        })
    }

    /// Starts or resumes a full game download and installation.
    pub(crate) fn start_install(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.start();
            }
        })
    }

    /// Pauses the active full download and installation.
    pub(crate) fn pause_install(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.pause();
            }
        })
    }

    /// Checks for and applies (or resumes) an incremental update.
    pub(crate) fn start_update(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.start_update();
            }
        })
    }

    /// Pauses the active incremental update.
    pub(crate) fn pause_update(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.pause_update();
            }
        })
    }

    /// Starts a read-only game file verification scan.
    pub(crate) fn start_verify(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.start_verify();
            }
        })
    }

    /// Pauses the active verification scan at the next file boundary.
    pub(crate) fn pause_verify(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.pause_verify();
            }
        })
    }

    /// Cancels the active verification scan without touching game files.
    pub(crate) fn cancel_verify(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.cancel_verify();
            }
        })
    }

    /// Starts or resumes repairing the problem files from the last scan.
    pub(crate) fn start_repair(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.start_repair();
            }
        })
    }

    /// Pauses the active repair download at the next boundary.
    pub(crate) fn pause_repair(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.pause_repair();
            }
        })
    }

    /// Cancels the active repair before it writes game files.
    pub(crate) fn cancel_repair(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.cancel_repair();
            }
        })
    }

    /// Checks whether an ahead-of-release preload target is available.
    pub(crate) fn start_preload_check(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.start_preload_check();
            }
        })
    }

    /// Starts downloading preload bundles into staging.
    pub(crate) fn start_preload_download(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.start_preload_download();
            }
        })
    }

    /// Installs staged preload bundles after the target version is released.
    pub(crate) fn start_preload_install(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.start_preload_install();
            }
        })
    }

    /// Resumes a paused, failed or waiting preload operation.
    pub(crate) fn start_preload_continue(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.start_preload_continue();
            }
        })
    }

    /// Pauses the active preload check or download.
    pub(crate) fn pause_preload(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.pause_preload();
            }
        })
    }

    /// Confirms clearing staged preload resources after the dialog.
    pub(crate) fn confirm_clear_preload(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.perform_clear_preload();
            }
        })
    }

    /// Requests an administrator restart for the pending directory task.
    pub(crate) fn restart_elevated(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            if let Some(install) = bridge.install.as_ref() {
                install.restart_elevated();
            }
        })
    }

    /// Cancels a pending elevation prompt and discards its saved waiting task.
    pub(crate) fn cancel_pending_elevation(kind: String, _cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            let Some(install) = bridge.install.as_ref() else {
                return;
            };
            #[cfg(target_os = "windows")]
            let task_kind = match kind.as_str() {
                "update" => DirectoryTaskKind::Update,
                "repair" => DirectoryTaskKind::Repair,
                "preload" => DirectoryTaskKind::Preload,
                _ => return,
            };
            #[cfg(not(target_os = "windows"))]
            let task_kind = {
                let _ = kind;
                return;
            };
            install.cancel_pending_elevation(task_kind);
        })
    }

    /// Toggles the global automatic wear switch or opens its risk dialog.
    pub(crate) fn toggle_auto_wear(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(auto_wear) = bridge.auto_wear.as_ref() {
                auto_wear.toggle_global();
            }
        })
    }

    /// Confirms the global automatic wear risk dialog.
    pub(crate) fn confirm_auto_wear(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(auto_wear) = bridge.auto_wear.as_ref() {
                auto_wear.confirm_risk();
            }
        })
    }

    /// Cancels the global automatic wear risk dialog.
    pub(crate) fn cancel_auto_wear(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(auto_wear) = bridge.auto_wear.as_ref() {
                auto_wear.cancel_risk();
            }
        })
    }

    /// Clears all stored playtime history after confirmation.
    pub(crate) fn clear_playtime(_cx: &mut ModuleCx) -> HomeGameSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(playtime) = bridge.playtime.as_ref() {
                playtime.bridge_clear();
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_space_counts_project_metrics_without_fake_zeroes() {
        let empty = home_space_counts(false, &UidOverviewMetrics::default(), Some(70));
        assert_eq!(empty.characters, "—");
        assert_eq!(empty.wishes, "—");
        assert_eq!(empty.inventory, "—");
        assert_eq!(empty.achievements, "—");

        let metrics = UidOverviewMetrics {
            wish_count: 1_286,
            local_character_count: None,
            weapon_count: Some(12),
            artifact_total: Some(400),
            local_achievement_count: 1_380,
            ..UidOverviewMetrics::default()
        };
        let cached = home_space_counts(true, &metrics, Some(70));
        assert_eq!(cached.characters, "70 名");
        assert_eq!(cached.wishes, "1,286 抽");
        assert_eq!(cached.inventory, "412 件");
        assert_eq!(cached.achievements, "1,380 项");

        let local = UidOverviewMetrics {
            local_character_count: Some(3),
            ..metrics
        };
        assert_eq!(home_space_counts(true, &local, Some(70)).characters, "3 名");
        let missing = home_space_counts(true, &UidOverviewMetrics::default(), None);
        assert_eq!(missing.characters, "—");
        assert_eq!(missing.wishes, "0 抽");
        assert_eq!(missing.inventory, "—");
        assert_eq!(missing.achievements, "0 项");
    }

    #[test]
    fn capture_progress_snapshot_maps_all_four_live_categories() {
        let snapshot: CaptureProgressSnapshot = super::super::CaptureProgress {
            uid: true,
            roster: true,
            inventory: false,
            achievements: true,
        }
        .into();
        assert!(snapshot.uid);
        assert!(snapshot.roster);
        assert!(!snapshot.inventory);
        assert!(snapshot.achievements);
    }
}
