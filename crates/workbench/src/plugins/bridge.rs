//! Native plugin management service bridge consumed by the TSX Plugins page.
//!
//! The bridge projects the shared [`PluginsSession`] and game-proxy status
//! into one serializable snapshot and accepts fire-and-forget actions over
//! `genshin-go/native`. Actions return the resulting snapshot so presses render
//! the persisted state at once, while the mounted workbench effect posts later
//! asynchronous changes (catalog loads, archive downloads, picker results) to
//! the subscribed TSX listener.

use super::{CatalogState, PluginMeta, PluginSettings, PluginsSession, SettingKind, SettingsPanel};
use crate::error_text::Notice;
use crate::game_proxy::{
    AGENT_PROTOCOL_VERSION, AGENT_VERSION, BUILTIN_AGENT_DIR, BUILTIN_AGENT_NAME, DisabledReason,
    GameProxyAccess, GameProxyStatus,
};
use crate::tone::Tone;
use nsh_core::prelude::*;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Player-facing notice crossed to the TSX plugins page.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct PluginBridgeNotice {
    /// Semantic tone: `neutral`, `accent`, `warning` or `danger`.
    pub tone: String,
    /// Player-facing message.
    pub message: String,
}

/// One selectable choice of an enum plugin setting.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct PluginSettingOptionSnapshot {
    /// Value persisted into `config.ini`.
    pub value: String,
    /// Player-facing choice label.
    pub label: String,
}

/// One editable plugin setting projected for the dynamic configuration form.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct PluginSettingSnapshot {
    /// `config.ini` section name used as the stable setting identity.
    pub section: String,
    /// Visible setting name.
    pub name: String,
    /// Optional configuration description used by accessibility hints.
    pub description: Option<String>,
    /// Control type key: `bool`, `integer`, `number`, `key`, `enum` or `text`.
    pub kind: String,
    /// Current persisted value.
    pub value: String,
    /// Choices for an `enum` setting; empty for every other kind.
    pub options: Vec<PluginSettingOptionSnapshot>,
}

/// The loaded settings panel of one expanded plugin.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct PluginSettingsPanelSnapshot {
    /// Plugin directory name owning this panel.
    pub dir_name: String,
    /// Ordered settings rows.
    pub entries: Vec<PluginSettingSnapshot>,
}

/// One installed game plugin projected for its management row and inspector.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX plugins list and filters consume independent enabled, settings, order and attention flags"
)]
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct InstalledPluginSnapshot {
    /// Plugin directory name under the plugins root.
    pub dir_name: String,
    /// Display name declared by the plugin configuration.
    pub name: String,
    /// Declared version, if any.
    pub version: Option<String>,
    /// Declared developer, if any.
    pub developer: Option<String>,
    /// Declared description, if any.
    pub description: Option<String>,
    /// Whether its configuration declares editable settings.
    pub has_settings: bool,
    /// Whether this plugin participates in injection.
    pub enabled: bool,
    /// Whether its settings panel is loaded for the inspector.
    pub settings_open: bool,
    /// Persisted acquisition source key: `catalog`, `url` or `local`.
    pub source: String,
    /// Entry DLL file name relative to its plugin directory.
    pub entry_file: String,
    /// One-based load order in the next startup plan, when enabled.
    pub load_order: Option<u32>,
    /// Whether the loaded catalog reports a different version for this plugin.
    pub update_available: bool,
    /// Whether this plugin needs attention in the status filter.
    pub needs_attention: bool,
}

/// One preset release archive offered by the plugin catalog.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct PluginCatalogAssetSnapshot {
    /// Archive file name shown in the acquisition dialog.
    pub name: String,
    /// Declared catalog version, empty when unknown.
    pub version: String,
    /// Archive size in bytes, zero when unknown.
    pub size_bytes: u64,
    /// Short release summary, empty when unknown.
    pub summary: String,
    /// Update comparison key: `not_installed`, `installed` or `update`.
    pub status: String,
}

/// State of the preset plugin catalog fetch.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub(crate) struct PluginCatalogSnapshot {
    /// Catalog state key: `loading`, `assets` or `failed`.
    pub state: String,
    /// Available archives while the state is `assets`.
    pub assets: Vec<PluginCatalogAssetSnapshot>,
}

impl Default for PluginCatalogSnapshot {
    fn default() -> Self {
        Self {
            state: "loading".to_owned(),
            assets: Vec::new(),
        }
    }
}

/// One ordered entry of the latest startup load log.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct PluginLoadEntrySnapshot {
    /// One-based loading order.
    pub order: u32,
    /// Plugin directory name.
    pub dir_name: String,
    /// Player-facing plugin name.
    pub name: String,
    /// Declared plugin version, when available.
    pub version: Option<String>,
    /// Entry DLL file name.
    pub entry_file: String,
    /// Source key: `builtin`, `catalog`, `url` or `local`.
    pub source: String,
    /// Whether this entry is the first-party built-in agent.
    pub builtin: bool,
}

/// One invalid plugin directory skipped during scanning.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct SkippedPluginDirSnapshot {
    /// Invalid directory name under the plugins root.
    pub dir_name: String,
    /// Concise player-facing skip reason.
    pub reason: String,
}

/// Latest startup plugin load log projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct PluginLoadLogSnapshot {
    /// Local timestamp in `YYYY-MM-DD HH:mm` form.
    pub recorded_at: String,
    /// Ordered load entries.
    pub entries: Vec<PluginLoadEntrySnapshot>,
    /// Invalid directories skipped during that startup scan.
    pub skipped: Vec<SkippedPluginDirSnapshot>,
}

/// First-party built-in in-game agent projection.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub(crate) struct BuiltinAgentSnapshot {
    /// Built-in plugin directory name.
    pub dir_name: String,
    /// Player-facing built-in plugin name.
    pub name: String,
    /// First-party agent version bundled with this launcher.
    pub version: String,
    /// Whether the independent built-in agent switch is enabled.
    pub enabled: bool,
    /// Effective agent proxy status line.
    pub status_text: String,
    /// Stable player-facing explanation of what the agent does.
    pub description: String,
    /// Six-state proxy key: `master_off`, `agent_stopped`, `game_not_running`,
    /// `disconnected`, `connected` or `version_mismatch`.
    pub proxy_state: String,
    /// Short Chinese label of the effective six-state result.
    pub state_label: String,
    /// Reported agent version, falling back to the bundled agent version.
    pub agent_version: String,
    /// Reported game build/version, empty when not connected.
    pub game_version: String,
    /// Reported protocol version, empty when not connected.
    pub protocol_version: String,
    /// Protocol version expected by this launcher.
    pub expected_protocol_version: String,
    /// Whether preset writes are currently allowed.
    pub writable: bool,
    /// One-based load order in the next startup plan, when enabled.
    pub load_order: Option<u32>,
    /// Whether the built-in agent needs attention in the status filter.
    pub needs_attention: bool,
}

impl Default for BuiltinAgentSnapshot {
    fn default() -> Self {
        Self {
            dir_name: BUILTIN_AGENT_DIR.to_owned(),
            name: BUILTIN_AGENT_NAME.to_owned(),
            version: AGENT_VERSION.to_owned(),
            enabled: true,
            status_text: "注入总开关已关闭，代理未加载".to_owned(),
            description: "读取角色与圣遗物并执行穿戴命令。".to_owned(),
            proxy_state: "master_off".to_owned(),
            state_label: "注入未开启".to_owned(),
            agent_version: AGENT_VERSION.to_owned(),
            game_version: String::new(),
            protocol_version: String::new(),
            expected_protocol_version: AGENT_PROTOCOL_VERSION.to_owned(),
            writable: false,
            load_order: None,
            needs_attention: false,
        }
    }
}

/// Complete plugin management page snapshot.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX plugins page consumes independent availability, switch and busy flags together"
)]
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct PluginsSnapshot {
    /// Monotonic snapshot revision so stale asynchronous posts cannot overwrite
    /// a newer action result in the TSX page.
    pub revision: u64,
    /// Whether the plugin management service is available in this runtime.
    pub available: bool,
    /// Whether the plugin injection master switch is enabled.
    pub injection_enabled: bool,
    /// Built-in in-game agent state.
    pub builtin: BuiltinAgentSnapshot,
    /// Installed user plugins in directory-name order.
    pub plugins: Vec<InstalledPluginSnapshot>,
    /// Settings panels of expanded plugins.
    pub settings_panels: Vec<PluginSettingsPanelSnapshot>,
    /// Page-level save or directory notice.
    pub status: Option<PluginBridgeNotice>,
    /// Whether the acquisition dialog requested a catalog load.
    pub acquiring: bool,
    /// Direct link or local path draft mirrored from the session.
    pub acquire_url: String,
    /// Local archive path draft, including a picked ZIP path.
    pub acquire_local: String,
    /// Whether an archive download or install is running.
    pub acquire_busy: bool,
    /// Optional download percentage (0–100) while an archive transfer runs.
    pub acquire_progress: Option<u32>,
    /// Acquisition dialog progress or result notice.
    pub acquire_notice: Option<PluginBridgeNotice>,
    /// Preset plugin catalog state.
    pub catalog: PluginCatalogSnapshot,
    /// Latest startup load log, when a launch has been recorded.
    pub load_log: Option<PluginLoadLogSnapshot>,
    /// Invalid directories skipped by the latest plugins-root scan.
    pub skipped_dirs: Vec<SkippedPluginDirSnapshot>,
}

#[derive(Clone)]
pub(crate) struct PluginsBridge {
    session: PluginsSession,
    proxy: GameProxyAccess,
    revision: Rc<Cell<u64>>,
}

#[derive(Clone, Default)]
struct BridgeSlot(Option<PluginsBridge>);

#[derive(Clone, Default)]
struct ListenerSlot(Option<Callback<PluginsSnapshot>>);

/// Native plugin management service exposed to the TSX plugins page.
#[module]
pub struct NativePlugins;

impl PluginsBridge {
    /// Wraps the shared plugin session and game-proxy view.
    pub(crate) fn new(session: PluginsSession, proxy: GameProxyAccess) -> Self {
        Self {
            session,
            proxy,
            revision: Rc::new(Cell::new(0)),
        }
    }

    /// Installs the shared bridge for native module actions.
    pub(crate) fn install(&self) {
        global::<BridgeSlot>().set(BridgeSlot(Some(self.clone())));
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one snapshot projection joins installed plugins, load order, catalog comparison and startup log"
    )]
    fn snapshot(&self) -> PluginsSnapshot {
        let revision = self.revision.get().wrapping_add(1);
        self.revision.set(revision);
        let state = self.session.plugin_state.get();
        let open_settings = self.session.settings_open.get();
        let plugins = self.session.plugins.get();
        let sources = self.session.install_sources.get();
        let status = self.proxy.status();
        let builtin_enabled = state.is_plugin_enabled(BUILTIN_AGENT_DIR);
        let mut order = 0_u32;
        let builtin_order = if state.injection_enabled && builtin_enabled {
            order = order.saturating_add(1);
            Some(order)
        } else {
            None
        };
        let mut plugin_orders = BTreeMap::new();
        if state.injection_enabled {
            for meta in &plugins {
                if state.is_plugin_enabled(&meta.dir_name) {
                    order = order.saturating_add(1);
                    plugin_orders.insert(meta.dir_name.clone(), order);
                }
            }
        }
        let mut update_dirs = BTreeSet::new();
        let catalog = match self.session.catalog.get() {
            CatalogState::Loading => PluginCatalogSnapshot {
                state: "loading".to_owned(),
                assets: Vec::new(),
            },
            CatalogState::Failed(_) => PluginCatalogSnapshot {
                state: "failed".to_owned(),
                assets: Vec::new(),
            },
            CatalogState::Assets(assets) => PluginCatalogSnapshot {
                state: "assets".to_owned(),
                assets: assets
                    .into_iter()
                    .map(|asset| {
                        let status = match catalog_asset_match(&asset, &plugins) {
                            Some((meta, true)) => {
                                update_dirs.insert(meta.dir_name.clone());
                                "update"
                            }
                            Some((_, false)) => "installed",
                            None => "not_installed",
                        };
                        PluginCatalogAssetSnapshot {
                            name: asset.name,
                            version: asset.version.unwrap_or_default(),
                            size_bytes: asset.size_bytes.unwrap_or(0),
                            summary: asset.summary.unwrap_or_default(),
                            status: status.to_owned(),
                        }
                    })
                    .collect(),
            },
        };
        let settings_panels = {
            let panels = self.session.settings_panels.borrow();
            open_settings
                .iter()
                .filter_map(|dir_name| {
                    let panel = panels.get(dir_name)?;
                    Some(settings_panel_snapshot(dir_name, panel))
                })
                .collect()
        };
        let available = self.session.db.is_some();
        let status_text = builtin_agent_status_text(&status);
        let proxy = builtin_proxy_fields(&status);
        let builtin_needs_attention = matches!(
            status,
            GameProxyStatus::VersionMismatch(_)
                | GameProxyStatus::InjectionDisabled(DisabledReason::AgentStopped)
        );
        let skipped_dirs = self
            .session
            .skipped_dirs
            .get()
            .into_iter()
            .map(|entry| SkippedPluginDirSnapshot {
                dir_name: entry.dir_name,
                reason: entry.reason,
            })
            .collect();
        let load_log = self
            .session
            .load_log
            .get()
            .map(|log| PluginLoadLogSnapshot {
                recorded_at: log.recorded_at,
                entries: log
                    .entries
                    .into_iter()
                    .map(|entry| PluginLoadEntrySnapshot {
                        order: entry.order,
                        dir_name: entry.dir_name,
                        name: entry.name,
                        version: entry.version,
                        entry_file: entry.entry_file,
                        source: entry.source,
                        builtin: entry.builtin,
                    })
                    .collect(),
                skipped: log
                    .skipped
                    .into_iter()
                    .map(|entry| SkippedPluginDirSnapshot {
                        dir_name: entry.dir_name,
                        reason: entry.reason,
                    })
                    .collect(),
            });
        PluginsSnapshot {
            revision,
            available,
            injection_enabled: state.injection_enabled,
            builtin: BuiltinAgentSnapshot {
                dir_name: BUILTIN_AGENT_DIR.to_owned(),
                name: BUILTIN_AGENT_NAME.to_owned(),
                version: AGENT_VERSION.to_owned(),
                enabled: builtin_enabled,
                status_text: status_text.to_owned(),
                description: BuiltinAgentSnapshot::default().description,
                proxy_state: proxy.state.to_owned(),
                state_label: status.label().to_owned(),
                agent_version: proxy.agent_version,
                game_version: proxy.game_version,
                protocol_version: proxy.protocol_version,
                expected_protocol_version: proxy.expected_protocol_version,
                writable: status.writable(),
                load_order: builtin_order,
                needs_attention: builtin_needs_attention,
            },
            plugins: plugins
                .into_iter()
                .map(|meta| {
                    installed_plugin_snapshot(
                        &state,
                        &open_settings,
                        self.session.plugins_root.as_deref(),
                        &sources,
                        &plugin_orders,
                        &update_dirs,
                        meta,
                    )
                })
                .collect(),
            settings_panels,
            status: self
                .session
                .status_message
                .get()
                .as_ref()
                .map(bridge_notice),
            acquiring: self.session.acquiring.get(),
            acquire_url: self.session.acquire_url.get(),
            acquire_local: self.session.acquire_local.get(),
            acquire_busy: self.session.acquire_busy.get(),
            acquire_progress: self.session.acquire_progress.get().map(u32::from),
            acquire_notice: self
                .session
                .acquire_notice
                .get()
                .as_ref()
                .map(bridge_notice),
            catalog,
            load_log,
            skipped_dirs,
        }
    }
}

struct ProxyFields {
    state: &'static str,
    agent_version: String,
    game_version: String,
    protocol_version: String,
    expected_protocol_version: String,
}

fn builtin_proxy_fields(status: &GameProxyStatus) -> ProxyFields {
    match status {
        GameProxyStatus::InjectionDisabled(DisabledReason::MasterOff) => ProxyFields {
            state: "master_off",
            agent_version: AGENT_VERSION.to_owned(),
            game_version: String::new(),
            protocol_version: String::new(),
            expected_protocol_version: AGENT_PROTOCOL_VERSION.to_owned(),
        },
        GameProxyStatus::InjectionDisabled(DisabledReason::AgentStopped) => ProxyFields {
            state: "agent_stopped",
            agent_version: AGENT_VERSION.to_owned(),
            game_version: String::new(),
            protocol_version: String::new(),
            expected_protocol_version: AGENT_PROTOCOL_VERSION.to_owned(),
        },
        GameProxyStatus::GameNotRunning => ProxyFields {
            state: "game_not_running",
            agent_version: AGENT_VERSION.to_owned(),
            game_version: String::new(),
            protocol_version: String::new(),
            expected_protocol_version: AGENT_PROTOCOL_VERSION.to_owned(),
        },
        GameProxyStatus::Disconnected => ProxyFields {
            state: "disconnected",
            agent_version: AGENT_VERSION.to_owned(),
            game_version: String::new(),
            protocol_version: String::new(),
            expected_protocol_version: AGENT_PROTOCOL_VERSION.to_owned(),
        },
        GameProxyStatus::Connected(connection) => ProxyFields {
            state: "connected",
            agent_version: connection.agent_version.clone(),
            game_version: connection.game_build.clone(),
            protocol_version: connection.protocol_version.clone(),
            expected_protocol_version: AGENT_PROTOCOL_VERSION.to_owned(),
        },
        GameProxyStatus::VersionMismatch(mismatch) => ProxyFields {
            state: "version_mismatch",
            agent_version: mismatch.agent_version.clone(),
            game_version: mismatch.game_build.clone(),
            protocol_version: mismatch.protocol_version.clone(),
            expected_protocol_version: mismatch.expected_protocol.clone(),
        },
    }
}

fn normalized_version(value: &str) -> &str {
    value.trim().trim_start_matches(['v', 'V'])
}

fn catalog_asset_match<'a>(
    asset: &super::PluginAsset,
    plugins: &'a [PluginMeta],
) -> Option<(&'a PluginMeta, bool)> {
    let stem = super::zip_stem(&asset.name)?;
    let meta = plugins.iter().find(|meta| {
        meta.dir_name.eq_ignore_ascii_case(&stem) || meta.name.eq_ignore_ascii_case(&stem)
    })?;
    let update = match (asset.version.as_deref(), meta.version.as_deref()) {
        (Some(catalog), Some(installed)) => {
            !normalized_version(catalog).eq_ignore_ascii_case(normalized_version(installed))
        }
        _ => false,
    };
    Some((meta, update))
}

fn installed_plugin_snapshot(
    state: &super::PluginState,
    open_settings: &BTreeSet<String>,
    plugins_root: Option<&std::path::Path>,
    sources: &BTreeMap<String, String>,
    plugin_orders: &BTreeMap<String, u32>,
    update_dirs: &BTreeSet<String>,
    meta: PluginMeta,
) -> InstalledPluginSnapshot {
    let enabled = state.is_plugin_enabled(&meta.dir_name);
    let settings_open = open_settings.contains(&meta.dir_name);
    let has_settings = plugins_root.is_some_and(|root| {
        PluginSettings::load(&root.join(&meta.dir_name))
            .is_ok_and(|settings| !settings.entries.is_empty())
    });
    let source = sources
        .get(&meta.dir_name)
        .cloned()
        .or_else(|| {
            sources
                .iter()
                .find(|(dir_name, _)| dir_name.eq_ignore_ascii_case(&meta.dir_name))
                .map(|(_, source)| source.clone())
        })
        .unwrap_or_else(|| "local".to_owned());
    let entry_file = meta
        .entry_dll
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_owned();
    let load_order = plugin_orders.get(&meta.dir_name).copied();
    let update_available = update_dirs.contains(&meta.dir_name);
    InstalledPluginSnapshot {
        enabled,
        has_settings,
        settings_open,
        dir_name: meta.dir_name,
        name: meta.name,
        version: meta.version,
        developer: meta.developer,
        description: meta.description,
        source,
        entry_file,
        load_order,
        update_available,
        needs_attention: update_available,
    }
}

fn settings_panel_snapshot(dir_name: &str, panel: &SettingsPanel) -> PluginSettingsPanelSnapshot {
    PluginSettingsPanelSnapshot {
        dir_name: dir_name.to_owned(),
        entries: panel
            .entries
            .iter()
            .map(|entry| {
                let (kind, options) = match &entry.kind {
                    SettingKind::Bool => ("bool", Vec::new()),
                    SettingKind::Integer => ("integer", Vec::new()),
                    SettingKind::Number => ("number", Vec::new()),
                    SettingKind::Key => ("key", Vec::new()),
                    SettingKind::Text => ("text", Vec::new()),
                    SettingKind::Enum(options) => (
                        "enum",
                        options
                            .iter()
                            .map(|option| PluginSettingOptionSnapshot {
                                value: option.value.clone(),
                                label: option.label.clone(),
                            })
                            .collect(),
                    ),
                };
                PluginSettingSnapshot {
                    section: entry.section.clone(),
                    name: entry.name.clone(),
                    description: entry.description.clone(),
                    kind: kind.to_owned(),
                    value: entry.value.get(),
                    options,
                }
            })
            .collect(),
    }
}

fn builtin_agent_status_text(status: &GameProxyStatus) -> &'static str {
    match status {
        GameProxyStatus::InjectionDisabled(crate::game_proxy::DisabledReason::MasterOff) => {
            "注入总开关已关闭，代理未加载"
        }
        GameProxyStatus::InjectionDisabled(crate::game_proxy::DisabledReason::AgentStopped) => {
            "代理已停用，未随游戏加载"
        }
        GameProxyStatus::GameNotRunning => "已启用，启动游戏后自动连接",
        GameProxyStatus::Disconnected => "已启用，等待游戏内代理连接",
        GameProxyStatus::Connected(_) => "已启用，游戏内代理已连接",
        GameProxyStatus::VersionMismatch(_) => "已启用，代理版本不匹配",
    }
}

fn bridge_notice(notice: &Notice) -> PluginBridgeNotice {
    PluginBridgeNotice {
        tone: tone_key(notice.tone()).to_owned(),
        message: notice.message().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_proxy::{ProxyConnection, ProxyMismatch};

    fn connected() -> GameProxyStatus {
        GameProxyStatus::Connected(ProxyConnection {
            agent_version: "2.1.0".into(),
            game_build: "6.3.0".into(),
            protocol_version: AGENT_PROTOCOL_VERSION.into(),
        })
    }

    #[test]
    fn proxy_projection_exposes_all_six_states_and_structured_fields() {
        let states = [
            (
                GameProxyStatus::InjectionDisabled(DisabledReason::MasterOff),
                "master_off",
                "注入未开启",
            ),
            (
                GameProxyStatus::InjectionDisabled(DisabledReason::AgentStopped),
                "agent_stopped",
                "代理已停用",
            ),
            (
                GameProxyStatus::GameNotRunning,
                "game_not_running",
                "游戏未运行",
            ),
            (GameProxyStatus::Disconnected, "disconnected", "未连接"),
            (connected(), "connected", "已连接"),
            (
                GameProxyStatus::VersionMismatch(ProxyMismatch {
                    agent_version: "2.1.0".into(),
                    game_build: "6.3.0".into(),
                    protocol_version: "0".into(),
                    expected_protocol: AGENT_PROTOCOL_VERSION.into(),
                }),
                "version_mismatch",
                "版本不匹配",
            ),
        ];
        for (status, key, label) in states {
            let fields = builtin_proxy_fields(&status);
            assert_eq!(fields.state, key);
            assert_eq!(status.label(), label);
            assert_eq!(fields.expected_protocol_version, AGENT_PROTOCOL_VERSION);
        }
        let connected_fields = builtin_proxy_fields(&connected());
        assert_eq!(connected_fields.agent_version, "2.1.0");
        assert_eq!(connected_fields.game_version, "6.3.0");
        assert_eq!(connected_fields.protocol_version, AGENT_PROTOCOL_VERSION);
        assert!(connected().writable());

        let mismatch = builtin_proxy_fields(&GameProxyStatus::VersionMismatch(ProxyMismatch {
            agent_version: "2.1.0".into(),
            game_build: "6.3.0".into(),
            protocol_version: "0".into(),
            expected_protocol: AGENT_PROTOCOL_VERSION.into(),
        }));
        assert_eq!(mismatch.protocol_version, "0");
        assert_eq!(mismatch.expected_protocol_version, AGENT_PROTOCOL_VERSION);
    }

    #[test]
    fn catalog_comparison_marks_installed_and_override_update_entries() {
        let plugins = vec![
            PluginMeta {
                dir_name: "FufuUnlockerIsland".into(),
                name: "UnlockerIsland".into(),
                version: Some("0.9.0".into()),
                developer: None,
                description: None,
                entry_dll: std::path::PathBuf::from("x").join("a.dll"),
            },
            PluginMeta {
                dir_name: "FufuWrappedPlugin".into(),
                name: "WrappedTool".into(),
                version: Some("1.0.0".into()),
                developer: None,
                description: None,
                entry_dll: std::path::PathBuf::from("x").join("b.dll"),
            },
        ];
        let update = super::super::PluginAsset {
            name: "FufuUnlockerIsland.zip".into(),
            download_url: "https://example.com/a.zip".into(),
            version: Some("v1.0.0".into()),
            size_bytes: Some(10),
            summary: None,
        };
        let same = super::super::PluginAsset {
            name: "FufuWrappedPlugin.zip".into(),
            download_url: "https://example.com/b.zip".into(),
            version: Some("1.0.0".into()),
            size_bytes: Some(12),
            summary: None,
        };
        let fresh = super::super::PluginAsset {
            name: "ConfigProbe.zip".into(),
            download_url: "https://example.com/c.zip".into(),
            version: Some("1.0.0".into()),
            size_bytes: Some(14),
            summary: None,
        };
        assert!(catalog_asset_match(&update, &plugins).is_some_and(|(_, is_update)| is_update));
        assert!(catalog_asset_match(&same, &plugins).is_some_and(|(_, is_update)| !is_update));
        assert!(catalog_asset_match(&fresh, &plugins).is_none());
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

/// Installs the effect that forwards asynchronous plugin changes to the TSX
/// listener. Call once while the native bridge host mounts.
pub(crate) fn mount_notifications() {
    let last = stored(Option::<PluginsSnapshot>::None);
    effect(move || {
        let listener = global::<ListenerSlot>().get().0;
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
        if changed && let Some(listener) = listener {
            listener.post(snapshot);
        }
    });
}

fn current_snapshot() -> PluginsSnapshot {
    global::<BridgeSlot>()
        .get_untracked()
        .0
        .map_or_else(PluginsSnapshot::default, |bridge| bridge.snapshot())
}

fn with_bridge(change: impl FnOnce(&PluginsBridge)) -> PluginsSnapshot {
    let Some(bridge) = global::<BridgeSlot>().get_untracked().0 else {
        return PluginsSnapshot::default();
    };
    change(&bridge);
    bridge.snapshot()
}

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module actions receive string arguments by value from TSX"
)]
impl NativePlugins {
    /// Subscribes the TSX page to plugin snapshot changes.
    pub(crate) fn subscribe(
        listener: Callback<PluginsSnapshot>,
        _cx: &mut ModuleCx,
    ) -> PluginsSnapshot {
        global::<ListenerSlot>().set(ListenerSlot(Some(listener)));
        current_snapshot()
    }

    /// Re-scans the local plugins directory.
    pub(crate) fn refresh(_cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| bridge.session.refresh())
    }

    /// Enables or disables the plugin injection master switch.
    pub(crate) fn set_injection_enabled(enabled: bool, _cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| bridge.session.set_injection_enabled(enabled))
    }

    /// Toggles one installed plugin or the independent built-in agent switch.
    pub(crate) fn toggle_plugin(dir_name: String, _cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| bridge.session.toggle_plugin(&dir_name))
    }

    /// Permanently removes one installed plugin after TSX confirmation.
    pub(crate) fn delete_plugin(dir_name: String, _cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| bridge.session.delete_plugin(&dir_name))
    }

    /// Opens the local plugins directory in the system file manager.
    pub(crate) fn open_folder(_cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| bridge.session.open_folder())
    }

    /// Expands or collapses one plugin's dynamic settings panel.
    pub(crate) fn toggle_plugin_settings(dir_name: String, _cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| bridge.session.toggle_plugin_settings(&dir_name))
    }

    /// Loads one plugin's configuration from disk for the inspector.
    pub(crate) fn load_plugin_settings(dir_name: String, _cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| bridge.session.load_plugin_settings(&dir_name))
    }

    /// Persists one edited plugin configuration value.
    pub(crate) fn update_plugin_setting(
        dir_name: String,
        section: String,
        value: String,
        _cx: &mut ModuleCx,
    ) -> PluginsSnapshot {
        with_bridge(|bridge| {
            bridge
                .session
                .update_plugin_setting(&dir_name, &section, &value);
        })
    }

    /// Opens the plugin acquisition dialog state and starts loading its catalog.
    pub(crate) fn open_get_plugins(_cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| bridge.session.open_get_plugins())
    }

    /// Closes the acquisition dialog state while any running install finishes.
    pub(crate) fn close_get_plugins(_cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| bridge.session.close_get_plugins())
    }

    /// Retries fetching the preset plugin catalog.
    pub(crate) fn reload_catalog(_cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| bridge.session.load_catalog())
    }

    /// Mirrors the direct-link draft into the shared session snapshot.
    pub(crate) fn set_acquire_url(value: String, _cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| bridge.session.set_acquire_url(value))
    }

    /// Mirrors the local-archive draft into the shared session snapshot.
    pub(crate) fn set_acquire_local(value: String, _cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| bridge.session.set_acquire_local(value))
    }

    /// Installs a plugin archive from a direct link or local path.
    pub(crate) fn install_from_url(source: String, _cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| {
            bridge.session.set_acquire_url(source);
            bridge.session.install_from_url();
        })
    }

    /// Installs a plugin archive from a local ZIP path.
    pub(crate) fn install_from_local(source: String, _cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| {
            bridge.session.set_acquire_local(source);
            bridge.session.install_from_local();
        })
    }

    /// Installs one preset catalog archive by its snapshot index.
    pub(crate) fn install_catalog_asset(index: u32, _cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| {
            if let CatalogState::Assets(assets) = bridge.session.catalog.get_untracked()
                && let Some(asset) = usize::try_from(index)
                    .ok()
                    .and_then(|index| assets.get(index))
                    .cloned()
            {
                bridge.session.install_catalog_asset(&asset);
            }
        })
    }

    /// Opens the system file picker for a local plugin ZIP archive.
    pub(crate) fn pick_local_archive(_cx: &mut ModuleCx) -> PluginsSnapshot {
        with_bridge(|bridge| bridge.session.pick_local_archive())
    }
}
