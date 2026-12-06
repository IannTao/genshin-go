//! Narrow runtime port for the first-party in-game agent.
//!
//! The launcher UI only depends on [`GameProxyPort`]. The status model,
//! injection/agent gating, and UI-facing descriptions live here so every page
//! reports the same state; the `pipe` module carries the private named-pipe
//! client and [`protocol`] the framed request/response/event protocol shared
//! with the in-game agent.

use std::{cell::Cell, rc::Rc, time::Duration};

use nsh_core::prelude::Signal;

mod agent;
pub mod protocol;

#[cfg(target_os = "windows")]
pub mod pipe;

pub(crate) use agent::{launcher_install_dir, resolve_builtin_agent_dll};

#[cfg(all(test, target_os = "windows"))]
mod test_server;

pub use self::protocol::{
    AGENT_PROTOCOL_VERSION, AGENT_VERSION, ProxyConnection, ProxyMismatch, ProxyStatus,
};

/// Directory name of the built-in agent entry in plugin management.
pub const BUILTIN_AGENT_DIR: &str = "GenshinGoAgent";

/// File name of the built-in agent entry inside its install directory.
pub const BUILTIN_AGENT_FILE: &str = "GenshinGoAgent.dll";

/// Display name of the built-in in-game agent plugin entry.
pub const BUILTIN_AGENT_NAME: &str = "游戏内代理（圣遗物穿戴）";

/// Explains why the effective proxy state is "injection not enabled".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisabledReason {
    /// The user has not enabled the plugin injection master switch.
    MasterOff,
    /// Plugin injection is enabled but the built-in agent entry is disabled.
    AgentStopped,
}

/// Effective state shown on the home card, character detail, and plugin entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameProxyStatus {
    /// Plugin injection or the built-in agent entry is switched off.
    InjectionDisabled(DisabledReason),
    /// The game process is not running.
    GameNotRunning,
    /// The game is running but the agent has not connected yet.
    Disconnected,
    /// The agent connected and passed the version handshake.
    Connected(ProxyConnection),
    /// The agent connected but its build or protocol is not accepted.
    VersionMismatch(ProxyMismatch),
}

impl GameProxyStatus {
    /// Returns the short Chinese status label shared by every page.
    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::InjectionDisabled(DisabledReason::MasterOff) => "注入未开启",
            Self::InjectionDisabled(DisabledReason::AgentStopped) => "代理已停用",
            Self::GameNotRunning => "游戏未运行",
            Self::Disconnected => "未连接",
            Self::Connected(_) => "已连接",
            Self::VersionMismatch(_) => "版本不匹配",
        }
    }

    /// Returns the detail line shown below the status label.
    #[must_use]
    pub fn detail(&self) -> String {
        match self {
            Self::InjectionDisabled(DisabledReason::MasterOff) => {
                "插件注入总开关关闭，游戏内代理不会加载。".into()
            }
            Self::InjectionDisabled(DisabledReason::AgentStopped) => {
                "游戏内代理条目已停用，可在插件管理中重新启用。".into()
            }
            Self::GameNotRunning => "启动游戏并登录后，代理会自动连接。".into(),
            Self::Disconnected => "游戏已运行，正在等待代理连接。".into(),
            Self::Connected(connection) => format!(
                "代理版本 {} · 游戏构建 {} · 协议版本 {}",
                connection.agent_version, connection.game_build, connection.protocol_version
            ),
            Self::VersionMismatch(mismatch) => format!(
                "代理版本 {} · 游戏构建 {} · 协议版本 {}（启动器支持 {}）",
                mismatch.agent_version,
                mismatch.game_build,
                mismatch.protocol_version,
                mismatch.expected_protocol
            ),
        }
    }

    /// Reports whether preset editing and wearing writes are allowed.
    #[must_use]
    pub fn writable(&self) -> bool {
        matches!(self, Self::Connected(_))
    }

    /// Returns the read-only hint, or `None` when writes are allowed.
    #[must_use]
    pub fn read_only_hint(&self) -> Option<&'static str> {
        match self {
            Self::InjectionDisabled(DisabledReason::MasterOff) => {
                Some("只读模式：开启插件注入并启动游戏后，才能新建、编辑与穿戴预设。")
            }
            Self::InjectionDisabled(DisabledReason::AgentStopped) => {
                Some("只读模式：在插件管理中启用游戏内代理后，才能新建、编辑与穿戴预设。")
            }
            Self::GameNotRunning => {
                Some("只读模式：启动游戏并等待代理连接后，才能新建、编辑与穿戴预设。")
            }
            Self::Disconnected => Some("只读模式：游戏已运行但代理尚未连接，预设暂时只能浏览。"),
            Self::VersionMismatch(_) => Some("只读模式：代理版本不匹配，已禁用新建、编辑与穿戴。"),
            Self::Connected(_) => None,
        }
    }
}

impl From<ProxyStatus> for GameProxyStatus {
    fn from(status: ProxyStatus) -> Self {
        match status {
            ProxyStatus::Disconnected => Self::Disconnected,
            ProxyStatus::Connected(connection) => Self::Connected(connection),
            ProxyStatus::VersionMismatch(mismatch) => Self::VersionMismatch(mismatch),
        }
    }
}

/// Computes the effective status from the reported handshake and plugin switches.
#[must_use]
pub fn effective_status(
    reported: GameProxyStatus,
    injection_enabled: bool,
    agent_enabled: bool,
) -> GameProxyStatus {
    if !injection_enabled {
        GameProxyStatus::InjectionDisabled(DisabledReason::MasterOff)
    } else if !agent_enabled {
        GameProxyStatus::InjectionDisabled(DisabledReason::AgentStopped)
    } else {
        reported
    }
}

/// One resolved per-slot artifact wear instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WearSlotCommand {
    /// Target slot.
    pub slot: protocol::ArtifactSlot,
    /// Artifact instance GUID to equip.
    pub artifact_guid: u64,
    /// Fingerprint expected at execution time.
    pub fingerprint: String,
}

/// One resolved wear request containing only the preset's non-empty slots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WearCommand {
    /// Target character instance GUID.
    pub character_guid: u64,
    /// Per-slot instructions; empty preset slots are omitted.
    pub slots: Vec<WearSlotCommand>,
}

/// One per-slot execution outcome reported by the in-game agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WearSlotStatus {
    /// The artifact was equipped.
    Equipped,
    /// The instance no longer exists.
    Missing,
    /// The instance fingerprint no longer matches.
    FingerprintMismatch,
    /// The in-game write failed for another reason.
    Failed,
}

impl WearSlotStatus {
    /// Returns the Chinese label shown in preset wear results.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Equipped => "已装备",
            Self::Missing => "缺失",
            Self::FingerprintMismatch => "指纹不符",
            Self::Failed => "失败",
        }
    }
}

/// One per-slot result reported by the in-game agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WearSlotReport {
    /// Slot the command targeted.
    pub slot: protocol::ArtifactSlot,
    /// Per-slot outcome.
    pub status: WearSlotStatus,
    /// Optional agent detail for failures.
    pub detail: String,
}

/// Per-slot results of one resolved wear request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WearReport {
    /// Results in the same order as the submitted commands.
    pub slots: Vec<WearSlotReport>,
}

/// One artifact equipped by a character after a wear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EquippedSlot {
    /// Equipment slot.
    pub slot: protocol::ArtifactSlot,
    /// Equipped artifact instance GUID.
    pub artifact_guid: u64,
}

/// Narrow in-game agent port used by the workbench UI.
pub trait GameProxyPort {
    /// Returns the latest agent handshake state.
    fn status(&self) -> GameProxyStatus;

    /// Refreshes the cached handshake and status from the agent.
    fn refresh(&self) {}

    /// Polls buffered unsolicited agent events for up to `wait`.
    fn poll_events(&self, _wait: Duration) {}

    /// Returns the verified UID reported by the connected agent, when readable.
    fn active_uid(&self) -> Option<String> {
        None
    }

    /// Reads the agent's artifact warehouse snapshot for wear resolution.
    fn artifacts(&self) -> Result<Vec<protocol::Artifact>, String> {
        Err("游戏内代理未连接，无法读取圣遗物仓库".into())
    }

    /// Executes one already resolved wear command.
    fn wear(&self, command: WearCommand) -> Result<WearReport, String> {
        let _ = command;
        Err("游戏内代理未连接，无法穿戴".into())
    }

    /// Reads the current equipment of one character after a wear.
    fn equipment(&self, character_guid: u64) -> Result<Vec<EquippedSlot>, String> {
        let _ = character_guid;
        Err("游戏内代理未连接，无法读取当前装备".into())
    }

    /// Returns the latest scene ID reported by the connected agent, when known.
    fn scene_id(&self) -> Option<u32> {
        None
    }

    /// Returns the latest active team member character GUIDs reported by the agent.
    fn team(&self) -> Vec<u64> {
        Vec::new()
    }

    /// Drains pending unsolicited agent events accumulated since the last call.
    fn drain_events(&self) -> Vec<protocol::AgentEvent> {
        Vec::new()
    }

    /// Returns a reactive revision counter bumped whenever new agent events arrive.
    fn event_revision(&self) -> u64 {
        0
    }

    /// Closes any open agent transport when the launcher exits.
    fn disconnect(&self) {}
}

/// Default [`GameProxyPort`] adapter for platforms without a named-pipe client.
#[derive(Clone, Copy, Default)]
pub struct NoopGameProxyPort;

impl GameProxyPort for NoopGameProxyPort {
    fn status(&self) -> GameProxyStatus {
        GameProxyStatus::Disconnected
    }
}

/// Read-only view of the proxy combined with the plugin switches that gate it.
#[derive(Clone)]
pub(crate) struct GameProxyAccess {
    port: Rc<dyn GameProxyPort>,
    injection_enabled: Rc<dyn Fn() -> bool>,
    agent_enabled: Rc<dyn Fn() -> bool>,
    status_revision: Cell<Option<Signal<u64>>>,
}

impl GameProxyAccess {
    /// Creates an access view over one port and its plugin switches.
    pub(crate) fn new(
        port: Rc<dyn GameProxyPort>,
        injection_enabled: Rc<dyn Fn() -> bool>,
        agent_enabled: Rc<dyn Fn() -> bool>,
    ) -> Self {
        Self {
            port,
            injection_enabled,
            agent_enabled,
            status_revision: Cell::new(None),
        }
    }

    /// Attaches the UI revision signal used to refresh status labels.
    pub(crate) fn attach_status_revision(&self, revision: Signal<u64>) {
        self.status_revision.set(Some(revision));
    }

    /// Refreshes the cached agent handshake and bumps the UI revision.
    pub(crate) fn refresh(&self) {
        self.port.refresh();
        if let Some(revision) = self.status_revision.get() {
            revision.set(revision.get_untracked().wrapping_add(1));
        }
    }

    /// Polls buffered unsolicited agent events.
    pub(crate) fn poll_events(&self, wait: Duration) {
        self.port.poll_events(wait);
    }

    /// Returns the effective status after applying both plugin switches.
    pub(crate) fn status(&self) -> GameProxyStatus {
        if let Some(revision) = self.status_revision.get() {
            let _ = revision.get();
        }
        effective_status(
            self.port.status(),
            (self.injection_enabled)(),
            (self.agent_enabled)(),
        )
    }

    /// Returns the verified in-game UID reported by the agent.
    pub(crate) fn active_uid(&self) -> Option<String> {
        if let Some(revision) = self.status_revision.get() {
            let _ = revision.get();
        }
        self.port.active_uid()
    }

    /// Reads the agent's artifact warehouse snapshot.
    pub(crate) fn artifacts(&self) -> Result<Vec<protocol::Artifact>, String> {
        self.port.artifacts()
    }

    /// Executes one already resolved wear command.
    pub(crate) fn wear(&self, command: WearCommand) -> Result<WearReport, String> {
        self.port.wear(command)
    }

    /// Reads the current equipment of one character after a wear.
    pub(crate) fn equipment(&self, character_guid: u64) -> Result<Vec<EquippedSlot>, String> {
        self.port.equipment(character_guid)
    }

    /// Returns the current scene ID when the effective proxy state allows writes.
    pub(crate) fn scene_id(&self) -> Option<u32> {
        self.status()
            .writable()
            .then(|| self.port.scene_id())
            .flatten()
    }

    /// Returns the current team character GUIDs when the effective proxy state allows writes.
    pub(crate) fn team(&self) -> Vec<u64> {
        if self.status().writable() {
            self.port.team()
        } else {
            Vec::new()
        }
    }

    /// Drains pending agent events from the underlying port.
    pub(crate) fn drain_events(&self) -> Vec<protocol::AgentEvent> {
        self.port.drain_events()
    }

    /// Returns the reactive event revision counter exposed by the underlying port.
    pub(crate) fn event_revision(&self) -> u64 {
        self.port.event_revision()
    }

    /// Closes the underlying agent connection when the launcher stops.
    pub(crate) fn disconnect(&self) {
        self.port.disconnect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connected() -> GameProxyStatus {
        GameProxyStatus::Connected(ProxyConnection {
            agent_version: "1.0.0".into(),
            game_build: "5.0.0".into(),
            protocol_version: AGENT_PROTOCOL_VERSION.into(),
        })
    }

    fn mismatch() -> GameProxyStatus {
        GameProxyStatus::VersionMismatch(ProxyMismatch {
            agent_version: "1.0.0".into(),
            game_build: "5.0.0".into(),
            protocol_version: "2".into(),
            expected_protocol: AGENT_PROTOCOL_VERSION.into(),
        })
    }

    #[test]
    fn five_states_map_to_labels_details_and_write_access() {
        let states = [
            GameProxyStatus::InjectionDisabled(DisabledReason::MasterOff),
            GameProxyStatus::GameNotRunning,
            GameProxyStatus::Disconnected,
            connected(),
            mismatch(),
        ];
        let labels: Vec<&str> = states.iter().map(GameProxyStatus::label).collect();
        assert_eq!(
            labels,
            ["注入未开启", "游戏未运行", "未连接", "已连接", "版本不匹配"]
        );
        assert_eq!(
            states
                .iter()
                .map(GameProxyStatus::writable)
                .collect::<Vec<_>>(),
            [false, false, false, true, false]
        );
        assert!(states[0].detail().contains("注入"));
        assert!(states[1].detail().contains("启动游戏"));
        assert!(states[2].detail().contains("等待代理"));
        let connected_detail = states[3].detail();
        assert!(connected_detail.contains("代理版本 1.0.0"));
        assert!(connected_detail.contains("游戏构建 5.0.0"));
        assert!(connected_detail.contains("协议版本 1"));
        let mismatch_detail = states[4].detail();
        assert!(mismatch_detail.contains("协议版本 2"));
        assert!(mismatch_detail.contains("启动器支持 1"));
        assert!(states[0].read_only_hint().is_some());
        assert!(states[3].read_only_hint().is_none());
    }

    #[test]
    fn injection_and_agent_switches_gate_the_reported_handshake() {
        let reported = connected();
        assert_eq!(
            effective_status(reported.clone(), false, true),
            GameProxyStatus::InjectionDisabled(DisabledReason::MasterOff)
        );
        assert_eq!(
            effective_status(reported.clone(), true, false),
            GameProxyStatus::InjectionDisabled(DisabledReason::AgentStopped)
        );
        assert_eq!(effective_status(reported.clone(), true, true), reported);
        assert_eq!(
            effective_status(GameProxyStatus::GameNotRunning, false, false),
            GameProxyStatus::InjectionDisabled(DisabledReason::MasterOff)
        );
    }
}
