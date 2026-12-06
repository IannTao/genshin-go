//! Read-only game snapshot providers used by the in-game agent.
//!
//! The agent serves one snapshot source at a time. Tests and fixture-driven
//! validation use [`FixtureSource`], which reads a JSON document from disk on
//! every poll. Production uses [`LiveSource`], which reports the real client
//! build and fails closed until a build-pinned live bridge is present: it never
//! fabricates character, artifact, scene, or team data.

use std::{
    collections::BTreeMap,
    env, fmt, fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

use genshin_go_proxy_protocol::{
    AgentStatus, Artifact, Character, CharacterEquipment, SUPPORTED_GAME_BUILDS, WearCommand,
    WearOutcome, WearResult, WearSlotResult,
};
use serde::Deserialize;

/// Environment variable pointing at a fixture snapshot for offline validation.
pub(crate) const FIXTURE_ENV: &str = "GENSHIN_GO_AGENT_FIXTURE";

/// Environment variable overriding the named pipe served by the agent.
pub(crate) const PIPE_ENV: &str = "GENSHIN_GO_AGENT_PIPE";

/// One read-only snapshot used to answer requests and to detect events.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Snapshot {
    /// Verified current UID, present only when readability was confirmed.
    pub(crate) uid: Option<u32>,
    /// Current scene ID, when known.
    pub(crate) scene_id: Option<u32>,
    /// Current team member character GUIDs.
    pub(crate) team: Vec<u64>,
    /// Owned characters.
    pub(crate) characters: Vec<Character>,
    /// Complete artifact warehouse.
    pub(crate) artifacts: Vec<Artifact>,
    /// Current equipment keyed by character GUID.
    pub(crate) equipment: BTreeMap<u64, CharacterEquipment>,
}

impl Snapshot {
    /// Returns the status response derived from this snapshot.
    pub(crate) fn status(&self) -> AgentStatus {
        AgentStatus {
            uid: self.uid,
            uid_readable: self.uid.is_some(),
            scene_id: self.scene_id,
            team: self.team.clone(),
        }
    }

    /// Returns one character's equipment, or an empty set when unknown.
    pub(crate) fn equipment_for(&self, character_guid: u64) -> CharacterEquipment {
        self.equipment
            .get(&character_guid)
            .cloned()
            .unwrap_or(CharacterEquipment {
                character_guid,
                artifacts: Vec::new(),
            })
    }
}

/// Why a snapshot source could not provide live data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SourceError {
    /// The game build is outside the verified allowlist.
    UnsupportedBuild(String),
    /// The build is supported but the live bridge is unavailable.
    Unavailable(String),
    /// The fixture document is missing or invalid.
    InvalidFixture(String),
}

impl fmt::Display for SourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedBuild(build) => {
                write!(formatter, "游戏构建 {build} 不在已验证列表中，代理保持只读")
            }
            Self::Unavailable(detail) => formatter.write_str(detail),
            Self::InvalidFixture(detail) => write!(formatter, "代理夹具无效：{detail}"),
        }
    }
}

/// Read-only source the pipe server serves from.
pub(crate) trait GameSource: Send + Sync {
    /// Returns the game build reported in the handshake.
    fn game_build(&self) -> String;

    /// Reads one complete snapshot.
    fn snapshot(&self) -> Result<Snapshot, SourceError>;

    /// Executes one wear command. The read-only agent always fails each slot.
    fn wear(&self, command: &WearCommand) -> WearResult {
        readonly_wear(command)
    }
}

/// Builds the `Wear` response used by the read-only agent.
pub(crate) fn readonly_wear(command: &WearCommand) -> WearResult {
    WearResult {
        character_guid: command.character_guid,
        slots: command
            .slots
            .iter()
            .map(|slot| WearSlotResult {
                slot: slot.slot,
                outcome: WearOutcome::Failed,
                detail: Some("只读代理尚未实现穿戴执行（#85）".to_owned()),
            })
            .collect(),
    }
}

/// Opens the fixture source when configured, otherwise the live source.
pub(crate) fn open() -> Box<dyn GameSource> {
    match env::var(FIXTURE_ENV) {
        Ok(path) if !path.trim().is_empty() => Box::new(FixtureSource::new(PathBuf::from(path))),
        _ => Box::new(LiveSource::new()),
    }
}

/// JSON document used by fixture-driven tests and manual validation.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct FixtureDocument {
    /// Build identifier reported to the launcher.
    pub(crate) game_build: String,
    /// Verified UID, absent when the fixture cannot verify it.
    #[serde(default)]
    pub(crate) uid: Option<u32>,
    /// Whether the fixture reports a verified UID.
    #[serde(default)]
    pub(crate) uid_readable: bool,
    /// Current scene ID.
    #[serde(default)]
    pub(crate) scene_id: Option<u32>,
    /// Current team member GUIDs.
    #[serde(default)]
    pub(crate) team: Vec<u64>,
    /// Owned characters.
    #[serde(default)]
    pub(crate) characters: Vec<Character>,
    /// Complete artifact warehouse.
    #[serde(default)]
    pub(crate) artifacts: Vec<Artifact>,
    /// Current equipment entries.
    #[serde(default)]
    pub(crate) equipment: Vec<CharacterEquipment>,
}

impl FixtureDocument {
    /// Reads and validates one fixture document.
    pub(crate) fn read(path: &Path) -> Result<Self, SourceError> {
        let bytes = fs::read(path).map_err(|error| {
            SourceError::InvalidFixture(format!("无法读取 {}：{error}", path.display()))
        })?;
        let document: Self = serde_json::from_slice(&bytes)
            .map_err(|error| SourceError::InvalidFixture(error.to_string()))?;
        if document.uid_readable != document.uid.is_some() {
            return Err(SourceError::InvalidFixture(
                "uid 与 uid_readable 不一致：未验证 UID 时不得报告可读".to_owned(),
            ));
        }
        if document.game_build.trim().is_empty() {
            return Err(SourceError::InvalidFixture(
                "game_build 不能为空".to_owned(),
            ));
        }
        Ok(document)
    }

    /// Converts the validated document into a snapshot.
    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot {
            uid: self.uid,
            scene_id: self.scene_id,
            team: self.team.clone(),
            characters: self.characters.clone(),
            artifacts: self.artifacts.clone(),
            equipment: self
                .equipment
                .iter()
                .map(|equipment| (equipment.character_guid, equipment.clone()))
                .collect(),
        }
    }
}

/// Fixture-backed source for tests and offline protocol validation.
#[derive(Clone, Debug)]
pub(crate) struct FixtureSource {
    path: PathBuf,
}

impl FixtureSource {
    /// Creates a fixture source for one JSON document.
    pub(crate) fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl GameSource for FixtureSource {
    fn game_build(&self) -> String {
        FixtureDocument::read(&self.path)
            .map_or_else(|_| "unknown".to_owned(), |document| document.game_build)
    }

    fn snapshot(&self) -> Result<Snapshot, SourceError> {
        FixtureDocument::read(&self.path).map(|document| document.snapshot())
    }
}

/// Maximum age of a cached live snapshot reused across bursty queries.
const LIVE_CACHE_TTL: Duration = Duration::from_millis(250);

/// Production source backed by the live game process.
#[derive(Debug)]
pub(crate) struct LiveSource {
    game_build: String,
    cache: Mutex<Option<(Instant, Snapshot)>>,
}

impl LiveSource {
    /// Detects the game build and initializes the build-pinned live reader.
    pub(crate) fn new() -> Self {
        let game_build = detect_game_build().unwrap_or_else(|| "unknown".to_owned());
        Self {
            game_build,
            cache: Mutex::new(None),
        }
    }
}

impl GameSource for LiveSource {
    fn game_build(&self) -> String {
        self.game_build.clone()
    }

    fn snapshot(&self) -> Result<Snapshot, SourceError> {
        if !SUPPORTED_GAME_BUILDS
            .iter()
            .any(|build| build == &self.game_build)
        {
            return Err(SourceError::UnsupportedBuild(self.game_build.clone()));
        }
        if let Ok(guard) = self.cache.lock()
            && let Some((captured_at, cached)) = guard.as_ref()
            && captured_at.elapsed() < LIVE_CACHE_TTL
        {
            return Ok(cached.clone());
        }
        let snapshot = crate::live::read_current_process_snapshot()?;
        if let Ok(mut guard) = self.cache.lock() {
            *guard = Some((Instant::now(), snapshot.clone()));
        }
        Ok(snapshot)
    }
}

/// Reads `game_version` from the client `config.ini` next to the game process.
fn detect_game_build() -> Option<String> {
    let exe = env::current_exe().ok()?;
    let directory = exe.parent()?;
    let config = fs::read_to_string(directory.join("config.ini")).ok()?;
    game_version(&config)
}

/// Extracts `[General] game_version` from one client configuration.
pub(crate) fn game_version(config: &str) -> Option<String> {
    let mut in_general = false;
    for line in config.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if let Some(section) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            in_general = section.eq_ignore_ascii_case("General");
            continue;
        }
        if in_general
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("game_version")
        {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_directory(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "genshin-go-agent-source-{}-{name}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap_or_else(|error| panic!("创建临时目录失败：{error}"));
        directory
    }

    #[test]
    fn fixture_rejects_unreadable_uid_contradictions() {
        let path = fixture_directory("uid").join("snapshot.json");
        fs::write(
            &path,
            br#"{"game_build":"7.2.0","uid_readable":true,"uid":null}"#,
        )
        .unwrap_or_else(|error| panic!("写入夹具失败：{error}"));
        assert!(matches!(
            FixtureDocument::read(&path),
            Err(SourceError::InvalidFixture(_))
        ));
    }

    #[test]
    fn fixture_reports_verified_uid_only_when_present() {
        let path = fixture_directory("uid-ok").join("snapshot.json");
        fs::write(
            &path,
            br#"{"game_build":"7.2.0","uid_readable":false,"uid":null,"scene_id":10001,"team":[11,12]}"#,
        )
        .unwrap_or_else(|error| panic!("写入夹具失败：{error}"));
        let source = FixtureSource::new(path.clone());
        let snapshot = source
            .snapshot()
            .unwrap_or_else(|error| panic!("读取夹具失败：{error}"));
        assert_eq!(snapshot.uid, None);
        assert!(!snapshot.status().uid_readable);
        assert_eq!(snapshot.team, vec![11, 12]);
    }

    #[test]
    fn parses_client_game_version_from_general_section() {
        let config =
            "[General]\nwpf_version=7.2.0.1\ngame_version = 7.2.0\n[Other]\ngame_version=9.9\n";
        assert_eq!(game_version(config), Some("7.2.0".to_owned()));
        assert_eq!(game_version("[Other]\ngame_version=9.9\n"), None);
    }

    #[test]
    fn read_only_wear_reports_every_slot_as_failed() {
        let command = WearCommand {
            character_guid: 1,
            slots: vec![genshin_go_proxy_protocol::WearSlotCommand {
                slot: genshin_go_proxy_protocol::ArtifactSlot::Flower,
                artifact_guid: 2,
                fingerprint: "fp".into(),
            }],
        };
        let result = readonly_wear(&command);
        assert_eq!(result.character_guid, 1);
        assert_eq!(result.slots[0].outcome, WearOutcome::Failed);
        assert!(result.slots[0].detail.is_some());
    }
}
