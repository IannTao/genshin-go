//! Native settings service bridge consumed by the TSX Settings page.
//!
//! The bridge exposes one read model (`SettingsSnapshot`) and fire-and-forget
//! actions over `genshin-go/native`. Actions return the resulting snapshot so
//! presses render the persisted state at once, while the mounted workbench
//! effect posts later asynchronous changes (updates, downloads, login item,
//! diagnostics export) to the subscribed TSX listener.

use super::super::{DesktopHost, ElevationStatus};
use super::SettingsRuntime;
#[cfg(target_os = "windows")]
use super::app_update::update_skip_version;
use super::format_megabytes;
#[cfg(target_os = "windows")]
use super::{format_time, megabyte, progress_percent};
#[cfg(target_os = "windows")]
use crate::app_update::UpdatePhase;
use crate::error_text::Notice;
#[cfg(target_os = "windows")]
use crate::image_cache::CacheLimit;
use crate::tone::Tone;
use genshin_go_core::settings::{
    LogLevel, OnCloseBehavior, ThemePreference, UpdateChannel, WindowSettings,
};
use nsh_core::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// Player-facing notice crossed to the TSX settings page.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct BridgeNotice {
    /// Semantic tone: `neutral`, `accent`, `warning` or `danger`.
    pub tone: String,
    /// Player-facing message.
    pub message: String,
}

/// Login-item state shown in the startup card.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct LoginItemSnapshot {
    /// Whether the system login item is enabled.
    pub enabled: bool,
    /// Whether a login-item read or write is in flight.
    pub busy: bool,
    /// Player-facing explanation of the current login-item state.
    pub status_text: String,
    /// Optional operation error or progress notice.
    pub message: Option<BridgeNotice>,
}

/// Administrator-launch state shown in the startup card.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AdminLaunchSnapshot {
    /// Whether launch-as-administrator is persisted as enabled.
    pub enabled: bool,
    /// Whether an administrator restart request is in flight.
    pub busy: bool,
    /// Player-facing explanation of the elevation state.
    pub status_text: String,
    /// Optional elevation result notice.
    pub notice: Option<BridgeNotice>,
    /// Whether the explicit administrator restart action can run now.
    pub can_restart: bool,
}

/// General settings tab snapshot.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct GeneralSnapshot {
    /// Persisted theme preference: `system`, `light` or `dark`.
    pub theme: String,
    /// Whether the sidebar is collapsed to icon-only mode.
    pub sidebar_collapsed: bool,
    /// Close behavior: `quit` or `tray`.
    pub close_behavior: String,
    /// Saved window width in points.
    pub window_width: u32,
    /// Saved window height in points.
    pub window_height: u32,
    /// Transient window-size save notice.
    pub window_message: Option<BridgeNotice>,
    /// Settings load or save notice.
    pub notice: Option<BridgeNotice>,
    /// Resolved data directory path, or `不可用`.
    pub data_dir: String,
    /// Resolved logs directory path, or `不可用`.
    pub logs_dir: String,
    /// Compact database size text.
    pub database_size: String,
    /// Data and diagnostics action notice.
    pub data_message: Option<BridgeNotice>,
    /// Whether a diagnostics export is being prepared.
    pub export_busy: bool,
    /// Persisted log level: `error`, `warn`, `info` or `debug`.
    pub log_level: String,
    /// Whether the advanced options card is expanded.
    pub advanced_expanded: bool,
    /// Advanced options action notice.
    pub advanced_message: Option<BridgeNotice>,
    /// System login-item state.
    pub login: LoginItemSnapshot,
    /// Administrator-launch state.
    pub admin: AdminLaunchSnapshot,
}

/// Application-update tab snapshot.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX update tab consumes independent capability and state flags together"
)]
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct UpdateSnapshot {
    /// Whether the update service can read and change update state.
    pub available: bool,
    /// Whether automatic application update checks are enabled.
    pub auto_check: bool,
    /// Persisted release channel: `stable` or `beta`.
    pub channel: String,
    /// Visible update phase key.
    pub phase: String,
    /// Player-facing status line.
    pub status: String,
    /// Optional failure or transient update notice.
    pub message: Option<BridgeNotice>,
    /// Trimmed release notes preview, limited to six lines.
    pub notes_preview: String,
    /// Whether the release notes are expanded.
    pub notes_expanded: bool,
    /// Version that may be skipped now, if any.
    pub skip_version: Option<String>,
    /// Whether the current failure requires opening the release page.
    pub failure_requires_release: bool,
    /// Declared archive size in bytes, or zero when unknown.
    pub total_bytes: u64,
    /// Bytes downloaded so far.
    pub downloaded_bytes: u64,
    /// Whether the manual update check action is enabled.
    pub check_enabled: bool,
    /// Version available for rollback, if any.
    pub rollback_version: Option<String>,
}

/// Library tab snapshot.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX library tab consumes independent availability and capability flags together"
)]
#[derive(Debug, Clone, PartialEq, JsObject)]
pub(crate) struct LibrarySnapshot {
    /// Whether the local data directory and library services are available.
    pub available: bool,
    /// Whether automatic encyclopedia updates are enabled.
    pub auto_check: bool,
    /// Active encyclopedia data version, or `不可用`.
    pub version: String,
    /// Active encyclopedia source label, or `不可用`.
    pub source: String,
    /// Last successful check time text, or `尚未检查`.
    pub checked_at: String,
    /// Optional encyclopedia warning banner.
    pub warning: Option<String>,
    /// Whether an encyclopedia refresh is in flight.
    pub refreshing: bool,
    /// Whether resetting the downloaded encyclopedia cache is allowed.
    pub reset_enabled: bool,
    /// Encyclopedia refresh action notice.
    pub refresh_message: Option<BridgeNotice>,
    /// Image cache usage text.
    pub image_used_text: String,
    /// Image cache bytes in use.
    pub image_used_bytes: u64,
    /// Image cache limit in megabytes.
    pub image_limit_mb: u32,
    /// Image cache usage percentage from 0 to 100.
    pub image_progress: f32,
    /// Image cache action notice.
    pub image_message: Option<BridgeNotice>,
    /// Whether clearing the image cache is enabled.
    pub image_clear_enabled: bool,
}

impl Default for LibrarySnapshot {
    fn default() -> Self {
        Self {
            available: false,
            auto_check: true,
            version: "不可用".to_owned(),
            source: "不可用".to_owned(),
            checked_at: "尚未检查".to_owned(),
            warning: None,
            refreshing: false,
            reset_enabled: false,
            refresh_message: None,
            image_used_text: "已用 0.0 MB / 256 MB".to_owned(),
            image_used_bytes: 0,
            image_limit_mb: 256,
            image_progress: 0.0,
            image_message: None,
            image_clear_enabled: false,
        }
    }
}

/// Complete settings page snapshot.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct SettingsSnapshot {
    /// Monotonic snapshot revision so stale asynchronous posts cannot overwrite
    /// a newer action result in the TSX page.
    pub revision: u64,
    /// Resolved application version.
    pub app_version: String,
    /// General settings tab state.
    pub general: GeneralSnapshot,
    /// Update settings tab state.
    pub update: UpdateSnapshot,
    /// Library settings tab state.
    pub library: LibrarySnapshot,
}

#[derive(Clone)]
pub(crate) struct SettingsBridge {
    runtime: SettingsRuntime,
    desktop: Option<Rc<dyn DesktopHost>>,
    login: super::startup::LoginItemController,
    app_version: String,
    revision: Rc<Cell<u64>>,
}

#[derive(Clone, Default)]
struct BridgeSlot(Option<SettingsBridge>);

#[derive(Clone, Default)]
struct ListenerSlot(Vec<(u32, Callback<SettingsSnapshot>)>);

thread_local! {
    static NEXT_LISTENER_TOKEN: Cell<u32> = const { Cell::new(1) };
}

/// Result of subscribing a listener; the token releases only this listener.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct SettingsSubscription {
    /// Subscription token required by `unsubscribe`.
    pub token: u32,
    /// Snapshot at subscription time.
    pub snapshot: SettingsSnapshot,
}

/// Native settings service exposed to the TSX settings page.
#[module]
pub struct NativeSettings;

impl SettingsBridge {
    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn new(runtime: SettingsRuntime, desktop: Option<Rc<dyn DesktopHost>>) -> Self {
        let login = super::startup::LoginItemController::new(desktop.clone());
        login.mount();
        Self {
            runtime,
            desktop,
            login,
            app_version: crate::app_version::version(),
            revision: Rc::new(Cell::new(0)),
        }
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn install(&self) {
        global::<BridgeSlot>().set(BridgeSlot(Some(self.clone())));
    }

    fn snapshot(&self) -> SettingsSnapshot {
        let revision = self.revision.get().wrapping_add(1);
        self.revision.set(revision);
        let preferences = self.runtime.preferences();
        let settings = self.runtime.store().settings();
        let window = preferences.window_size();
        let general = GeneralSnapshot {
            theme: theme_key(preferences.theme_preference()).to_owned(),
            sidebar_collapsed: preferences.is_collapsed(),
            close_behavior: close_behavior_key(preferences.close_behavior()).to_owned(),
            window_width: window.width,
            window_height: window.height,
            window_message: preferences
                .window_size_message()
                .get()
                .as_ref()
                .map(bridge_notice),
            notice: preferences.notice().as_ref().map(bridge_notice),
            data_dir: preferences
                .data_dir()
                .map_or_else(|| "不可用".to_owned(), |path| path.display().to_string()),
            logs_dir: preferences
                .logs_dir()
                .map_or_else(|| "不可用".to_owned(), |path| path.display().to_string()),
            database_size: preferences.database_size_text(),
            data_message: preferences
                .data_message_signal()
                .get()
                .as_ref()
                .map(bridge_notice),
            export_busy: preferences.is_export_busy(),
            log_level: log_level_key(settings.logging.level).to_owned(),
            advanced_expanded: preferences.advanced_expanded(),
            advanced_message: preferences.advanced_notice().as_ref().map(bridge_notice),
            login: LoginItemSnapshot {
                enabled: self.login.enabled(),
                busy: self.login.is_busy(),
                status_text: self.login.status_text().to_owned(),
                message: self.login.message().as_ref().map(bridge_notice),
            },
            admin: AdminLaunchSnapshot {
                enabled: preferences.launch_as_admin_enabled(),
                busy: preferences.launch_as_admin_busy(),
                status_text: preferences.launch_as_admin_status_text(self.desktop.as_deref()),
                notice: preferences
                    .launch_as_admin_notice()
                    .as_ref()
                    .map(bridge_notice),
                can_restart: preferences.launch_as_admin_enabled()
                    && !preferences.launch_as_admin_busy()
                    && self
                        .desktop
                        .as_deref()
                        .is_some_and(|host| host.elevation_status() == ElevationStatus::Standard),
            },
        };
        SettingsSnapshot {
            revision,
            app_version: self.app_version.clone(),
            general,
            update: update_snapshot(&self.runtime),
            library: library_snapshot(&self.runtime),
        }
    }
}

/// Installs the effect that forwards asynchronous settings changes to the TSX
/// listener. Call once while the native bridge host mounts.
pub(crate) fn mount_notifications() {
    let last = stored(Option::<SettingsSnapshot>::None);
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

fn current_snapshot() -> SettingsSnapshot {
    global::<BridgeSlot>()
        .get_untracked()
        .0
        .map_or_else(SettingsSnapshot::default, |bridge| bridge.snapshot())
}

fn with_bridge(change: impl FnOnce(&SettingsBridge)) -> SettingsSnapshot {
    let Some(bridge) = global::<BridgeSlot>().get_untracked().0 else {
        return SettingsSnapshot::default();
    };
    change(&bridge);
    bridge.snapshot()
}

fn bridge_notice(notice: &Notice) -> BridgeNotice {
    BridgeNotice {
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

const fn theme_key(theme: ThemePreference) -> &'static str {
    match theme {
        ThemePreference::System => "system",
        ThemePreference::Light => "light",
        ThemePreference::Dark => "dark",
    }
}

const fn close_behavior_key(behavior: OnCloseBehavior) -> &'static str {
    match behavior {
        OnCloseBehavior::Quit => "quit",
        OnCloseBehavior::Tray => "tray",
    }
}

const fn log_level_key(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Error => "error",
        LogLevel::Warn => "warn",
        LogLevel::Info => "info",
        LogLevel::Debug => "debug",
    }
}

const fn channel_key(channel: UpdateChannel) -> &'static str {
    match channel {
        UpdateChannel::Stable => "stable",
        UpdateChannel::Beta => "beta",
    }
}

#[cfg(target_os = "windows")]
const fn phase_key(phase: UpdatePhase) -> &'static str {
    match phase {
        UpdatePhase::Idle => "idle",
        UpdatePhase::Checking => "checking",
        UpdatePhase::UpToDate => "upToDate",
        UpdatePhase::Available => "available",
        UpdatePhase::Downloading => "downloading",
        UpdatePhase::Ready => "ready",
        UpdatePhase::Installing => "installing",
        UpdatePhase::Done => "done",
        UpdatePhase::Failed => "failed",
    }
}

fn parse_theme(theme: &str) -> Option<ThemePreference> {
    match theme {
        "system" => Some(ThemePreference::System),
        "light" => Some(ThemePreference::Light),
        "dark" => Some(ThemePreference::Dark),
        _ => None,
    }
}

fn parse_close_behavior(behavior: &str) -> Option<OnCloseBehavior> {
    match behavior {
        "quit" => Some(OnCloseBehavior::Quit),
        "tray" => Some(OnCloseBehavior::Tray),
        _ => None,
    }
}

fn parse_log_level(level: &str) -> Option<LogLevel> {
    match level {
        "error" => Some(LogLevel::Error),
        "warn" => Some(LogLevel::Warn),
        "info" => Some(LogLevel::Info),
        "debug" => Some(LogLevel::Debug),
        _ => None,
    }
}

fn parse_update_channel(channel: &str) -> Option<UpdateChannel> {
    match channel {
        "stable" => Some(UpdateChannel::Stable),
        "beta" => Some(UpdateChannel::Beta),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn notes_preview(notes: Option<&str>) -> String {
    let Some(text) = notes.map(str::trim).filter(|text| !text.is_empty()) else {
        return String::new();
    };
    let lines = text.lines().collect::<Vec<_>>();
    let mut shown = lines.iter().take(6).copied().collect::<Vec<_>>().join("\n");
    if lines.len() > 6 {
        shown.push('…');
    }
    shown
}

#[cfg(target_os = "windows")]
fn update_notes_preview(state: &crate::app_update::UpdateState) -> String {
    if matches!(
        state.phase,
        UpdatePhase::Available | UpdatePhase::Downloading | UpdatePhase::Ready
    ) {
        notes_preview(state.notes.as_deref())
    } else {
        String::new()
    }
}

fn update_snapshot(runtime: &SettingsRuntime) -> UpdateSnapshot {
    #[cfg(target_os = "windows")]
    if let Some(update) = runtime.update() {
        let state = update.state();
        return UpdateSnapshot {
            available: true,
            auto_check: update.auto_check(),
            channel: channel_key(update.channel()).to_owned(),
            phase: phase_key(state.phase).to_owned(),
            status: update.status_text(),
            message: update.message().as_ref().map(bridge_notice),
            notes_preview: update_notes_preview(&state),
            notes_expanded: update.notes_expanded(),
            skip_version: update_skip_version(&state),
            failure_requires_release: state.phase == UpdatePhase::Failed
                && state
                    .failure
                    .is_some_and(crate::app_update::UpdateFailureKind::requires_release),
            total_bytes: state.total_bytes.unwrap_or(0),
            downloaded_bytes: state.downloaded_bytes,
            check_enabled: update.check_enabled(),
            rollback_version: update.rollback_version(),
        };
    }
    #[cfg(not(target_os = "windows"))]
    let _ = runtime;
    UpdateSnapshot::default()
}

fn library_snapshot(runtime: &SettingsRuntime) -> LibrarySnapshot {
    #[cfg(target_os = "windows")]
    if let Some(library) = runtime.library.as_ref() {
        let status = library.status();
        let used = library.used_bytes();
        let limit = library.limit();
        let limit_bytes = limit.megabytes().saturating_mul(megabyte());
        return LibrarySnapshot {
            available: true,
            auto_check: library.encyclopedia_auto_check(),
            version: status
                .as_ref()
                .map_or_else(|| "不可用".to_owned(), |status| status.game_version.clone()),
            source: status.as_ref().map_or_else(
                || "不可用".to_owned(),
                |status| status.source.label().to_owned(),
            ),
            checked_at: status
                .as_ref()
                .and_then(|status| status.checked_at)
                .map_or_else(|| "尚未检查".to_owned(), format_time),
            warning: status.as_ref().and_then(|status| status.warning.clone()),
            refreshing: library.refreshing(),
            reset_enabled: library.reset_enabled(),
            refresh_message: library
                .refresh_message_signal()
                .get()
                .as_ref()
                .map(bridge_notice),
            image_used_text: format!(
                "已用 {} / {}",
                format_megabytes(used),
                format_megabytes(limit_bytes)
            ),
            image_used_bytes: used,
            image_limit_mb: u32::try_from(limit.megabytes()).unwrap_or(1024),
            image_progress: progress_percent(used, limit_bytes),
            image_message: library
                .cache_message_signal()
                .get()
                .as_ref()
                .map(bridge_notice),
            image_clear_enabled: used > 0,
        };
    }
    #[cfg(not(target_os = "windows"))]
    let _ = runtime;
    LibrarySnapshot::default()
}

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module actions receive string arguments by value from TSX"
)]
impl NativeSettings {
    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn subscribe(
        listener: Callback<SettingsSnapshot>,
        _cx: &mut ModuleCx,
    ) -> SettingsSubscription {
        let token = NEXT_LISTENER_TOKEN.with(|next| {
            let token = next.get();
            next.set(token.wrapping_add(1).max(1));
            token
        });
        let mut slot = global::<ListenerSlot>().get_untracked();
        slot.0.push((token, listener));
        global::<ListenerSlot>().set(slot);
        SettingsSubscription {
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

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn set_theme(theme: String, _cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            if let Some(theme) = parse_theme(&theme) {
                bridge.runtime.preferences().set_theme(theme);
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn set_sidebar_collapsed(collapsed: bool, _cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            bridge
                .runtime
                .preferences()
                .set_sidebar_collapsed(collapsed);
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn set_close_behavior(behavior: String, _cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            if let Some(behavior) = parse_close_behavior(&behavior) {
                bridge.runtime.preferences().set_close_behavior(behavior);
            }
        })
    }

    /// Returns what a main window close press should do in this run: `"quit"`,
    /// `"tray"`, or `"close"` when this host keeps its own window lifecycle.
    pub(crate) fn close_action() -> String {
        super::super::close_action()
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn select_window_size_preset(
        width: u32,
        height: u32,
        _cx: &mut ModuleCx,
    ) -> SettingsSnapshot {
        with_bridge(|bridge| {
            let preferences = bridge.runtime.preferences();
            let next = WindowSettings { width, height }.clamped();
            if preferences.set_window_size(next) {
                preferences.window_width_draft().set(next.width.to_string());
                preferences
                    .window_height_draft()
                    .set(next.height.to_string());
                preferences
                    .window_size_message()
                    .set(Some(Notice::success(format!(
                        "窗口大小已保存为 {} × {}，下次启动生效。",
                        next.width, next.height
                    ))));
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn save_window_size(
        width: String,
        height: String,
        _cx: &mut ModuleCx,
    ) -> SettingsSnapshot {
        with_bridge(|bridge| {
            let preferences = bridge.runtime.preferences();
            match super::preferences::parse_window_size_input(&width, &height) {
                Ok((next, clamped)) => {
                    if preferences.set_window_size(next) {
                        preferences.window_width_draft().set(next.width.to_string());
                        preferences
                            .window_height_draft()
                            .set(next.height.to_string());
                        let text = if clamped {
                            format!(
                                "窗口大小已按允许范围调整为 {} × {}，下次启动生效。",
                                next.width, next.height
                            )
                        } else {
                            format!(
                                "窗口大小已保存为 {} × {}，下次启动生效。",
                                next.width, next.height
                            )
                        };
                        preferences
                            .window_size_message()
                            .set(Some(Notice::success(text)));
                    }
                }
                Err(reason) => {
                    preferences
                        .window_size_message()
                        .set(Some(Notice::danger(format!(
                            "{reason}（例如 1920 × 1280）"
                        ))));
                }
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn set_log_level(level: String, _cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            if let Some(level) = parse_log_level(&level) {
                bridge.runtime.preferences().set_log_level(level);
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn toggle_advanced(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| bridge.runtime.preferences().toggle_advanced())
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn open_data_directory(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            let preferences = bridge.runtime.preferences();
            preferences.open_data_directory(bridge.desktop.as_deref());
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn open_log_directory_in_data(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            let preferences = bridge.runtime.preferences();
            preferences.open_log_directory_in_data(bridge.desktop.as_deref());
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn open_log_directory_in_advanced(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            let preferences = bridge.runtime.preferences();
            preferences.open_log_directory_in_advanced(bridge.desktop.as_deref());
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn export_diagnostics(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            let version = bridge.runtime.encyclopedia_version();
            bridge.runtime.preferences().export_diagnostics(version);
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn confirm_reset_update(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| bridge.runtime.preferences().confirm_reset_update())
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn request_login_refresh(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| bridge.login.request_refresh())
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn toggle_login_item(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| bridge.login.toggle())
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn set_launch_as_admin(enabled: bool, _cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            bridge
                .runtime
                .preferences()
                .set_launch_as_admin(enabled, bridge.desktop.as_deref());
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn retry_launch_as_admin(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            bridge
                .runtime
                .preferences()
                .retry_launch_as_admin(bridge.desktop.as_deref());
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn toggle_update_auto_check(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(update) = bridge.runtime.update() {
                update.toggle_auto_check();
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn request_update_channel(channel: String, _cx: &mut ModuleCx) -> SettingsSnapshot {
        #[cfg(target_os = "windows")]
        {
            with_bridge(|bridge| {
                if let Some(update) = bridge.runtime.update()
                    && let Some(channel) = parse_update_channel(&channel)
                {
                    update.request_channel(channel);
                }
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = channel;
            current_snapshot()
        }
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn confirm_beta_channel(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(update) = bridge.runtime.update()
                && update.channel() != UpdateChannel::Beta
            {
                update.confirm_beta_switch();
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn toggle_update_notes(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(update) = bridge.runtime.update() {
                update.toggle_notes();
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn check_update(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(update) = bridge.runtime.update() {
                update.check();
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn cancel_update(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(update) = bridge.runtime.update() {
                update.cancel();
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn skip_update(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(update) = bridge.runtime.update() {
                let state = update.state();
                if let Some(version) = update_skip_version(&state) {
                    update.skip(&version);
                }
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn install_update(immediate: bool, _cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(update) = bridge.runtime.update() {
                update.install(immediate);
            }
            #[cfg(not(target_os = "windows"))]
            let _ = immediate;
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn open_update_release(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(update) = bridge.runtime.update() {
                update.open_release(bridge.desktop.as_deref());
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn confirm_rollback(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(update) = bridge.runtime.update() {
                update.confirm_rollback();
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn toggle_encyclopedia_auto_check(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(library) = bridge.runtime.library.as_ref() {
                library.toggle_encyclopedia_auto_check();
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn refresh_encyclopedia(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(library) = bridge.runtime.library.as_ref() {
                library.refresh();
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn perform_reset_encyclopedia(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(library) = bridge.runtime.library.as_ref() {
                library.perform_reset_encyclopedia();
            }
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn set_image_cache_limit(limit_mb: u32, _cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(library) = bridge.runtime.library.as_ref()
                && let Some(limit) = CacheLimit::from_megabytes(u64::from(limit_mb))
            {
                library.set_limit(limit);
            }
            #[cfg(not(target_os = "windows"))]
            let _ = limit_mb;
        })
    }

    /// Native settings service action returning the resulting snapshot.
    pub(crate) fn clear_image_cache(_cx: &mut ModuleCx) -> SettingsSnapshot {
        with_bridge(|bridge| {
            #[cfg(target_os = "windows")]
            if let Some(library) = bridge.runtime.library.as_ref() {
                library.clear_cache();
            }
        })
    }
}
