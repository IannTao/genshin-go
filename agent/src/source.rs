//! Game snapshot providers and validated wear execution used by the in-game agent.
//!
//! The agent serves one snapshot source at a time. Tests and fixture-driven
//! validation use [`FixtureSource`], which reads a JSON document from disk on
//! every poll and applies wear mutations back to it. Production uses
//! [`LiveSource`], which reports the real client build and fails closed until a
//! build-pinned live bridge is present: it never fabricates character,
//! artifact, scene, or team data.

use std::{
    collections::BTreeMap,
    env, fmt, fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use genshin_go_proxy_protocol::{
    AgentStatus, Artifact, ArtifactSlot, Character, CharacterEquipment, SUPPORTED_GAME_BUILDS,
    WearCommand, WearOutcome, WearResult, WearSlotCommand, WearSlotResult,
};
use serde::{Deserialize, Serialize};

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

/// Game source the pipe server serves from.
pub(crate) trait GameSource: Send + Sync {
    /// Returns the game build reported in the handshake.
    fn game_build(&self) -> String;

    /// Reads one complete snapshot.
    fn snapshot(&self) -> Result<Snapshot, SourceError>;

    /// Executes one wear command against a fresh snapshot.
    ///
    /// Validation (character, instance, slot, and fingerprint) is repeated here
    /// so a stale launcher cache can never write an instance the agent no longer
    /// sees. A bad slot is reported and skipped without preventing later slots
    /// from executing.
    fn wear(&self, command: &WearCommand) -> WearResult {
        let snapshot = match self.snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) => return failed_wear(command, error.to_string()),
        };
        wear_from_snapshot(&snapshot, command, |character_guid, slot| {
            self.equip(
                character_guid,
                slot.slot,
                slot.artifact_guid,
                &slot.fingerprint,
            )
        })
    }

    /// Equips one already validated artifact.
    ///
    /// `expected_fingerprint` is the fingerprint the fresh snapshot reported for
    /// the target instance; the client read-back must observe the same value.
    /// Sources that cannot call the client routine fail closed with a detail
    /// message instead of pretending the slot was written.
    fn equip(
        &self,
        _character_guid: u64,
        _slot: ArtifactSlot,
        _artifact_guid: u64,
        _expected_fingerprint: &str,
    ) -> Result<(), String> {
        Err("当前代理未实现穿戴执行".to_owned())
    }
}

/// Validates one command against a snapshot and executes every ready slot.
pub(crate) fn wear_from_snapshot<F>(
    snapshot: &Snapshot,
    command: &WearCommand,
    mut equip: F,
) -> WearResult
where
    F: FnMut(u64, &WearSlotCommand) -> Result<(), String>,
{
    let slots = command
        .slots
        .iter()
        .map(
            |slot| match validate_slot(snapshot, command.character_guid, slot) {
                Err(result) => result,
                Ok(()) => match equip(command.character_guid, slot) {
                    Ok(()) => WearSlotResult {
                        slot: slot.slot,
                        outcome: WearOutcome::Equipped,
                        detail: None,
                    },
                    Err(detail) => failed_slot(slot.slot, detail),
                },
            },
        )
        .collect();
    WearResult {
        character_guid: command.character_guid,
        slots,
    }
}

/// Returns `Ok` when the character, instance, slot, and fingerprint all match.
fn validate_slot(
    snapshot: &Snapshot,
    character_guid: u64,
    slot: &WearSlotCommand,
) -> Result<(), WearSlotResult> {
    if !snapshot
        .characters
        .iter()
        .any(|character| character.guid == character_guid)
    {
        return Err(failed_slot(slot.slot, "目标角色不存在"));
    }
    let Some(artifact) = snapshot
        .artifacts
        .iter()
        .find(|artifact| artifact.guid == slot.artifact_guid)
    else {
        return Err(WearSlotResult {
            slot: slot.slot,
            outcome: WearOutcome::Missing,
            detail: Some("代理仓库中找不到该实例".to_owned()),
        });
    };
    if artifact.slot != slot.slot {
        return Err(failed_slot(
            slot.slot,
            format!(
                "实例部位不符：请求{}，实例为{}",
                slot.slot.label(),
                artifact.slot.label()
            ),
        ));
    }
    if artifact.fingerprint != slot.fingerprint {
        return Err(WearSlotResult {
            slot: slot.slot,
            outcome: WearOutcome::FingerprintMismatch,
            detail: Some("实例指纹已变化".to_owned()),
        });
    }
    Ok(())
}

fn failed_wear(command: &WearCommand, detail: impl Into<String>) -> WearResult {
    let detail = detail.into();
    WearResult {
        character_guid: command.character_guid,
        slots: command
            .slots
            .iter()
            .map(|slot| failed_slot(slot.slot, detail.clone()))
            .collect(),
    }
}

fn failed_slot(slot: ArtifactSlot, detail: impl Into<String>) -> WearSlotResult {
    WearSlotResult {
        slot,
        outcome: WearOutcome::Failed,
        detail: Some(detail.into()),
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
#[derive(Clone, Debug, Deserialize, Serialize)]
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

    /// Persists the document after a fixture wear so later reads observe it.
    fn write(&self, path: &Path) -> Result<(), SourceError> {
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|error| SourceError::InvalidFixture(error.to_string()))?;
        fs::write(path, bytes).map_err(|error| {
            SourceError::InvalidFixture(format!("无法写入 {}：{error}", path.display()))
        })
    }
}

/// Fixture-backed source for tests and offline protocol validation.
#[derive(Clone, Debug)]
pub(crate) struct FixtureSource {
    path: PathBuf,
    lock: Arc<Mutex<()>>,
}

impl FixtureSource {
    /// Creates a fixture source for one JSON document.
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            lock: Arc::new(Mutex::new(())),
        }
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

    fn wear(&self, command: &WearCommand) -> WearResult {
        let Ok(_guard) = self.lock.lock() else {
            return failed_wear(command, "代理夹具锁不可用");
        };
        let mut document = match FixtureDocument::read(&self.path) {
            Ok(document) => document,
            Err(error) => return failed_wear(command, error.to_string()),
        };
        let snapshot = document.snapshot();
        let prepared: Vec<PreparedSlot> = command
            .slots
            .iter()
            .map(
                |slot| match validate_slot(&snapshot, command.character_guid, slot) {
                    Ok(()) => PreparedSlot::Ready(slot.clone()),
                    Err(result) => PreparedSlot::Settled(result),
                },
            )
            .collect();
        let results = prepared
            .into_iter()
            .map(|prepared| match prepared {
                PreparedSlot::Ready(slot) => {
                    match apply_fixture_wear(&mut document, command.character_guid, &slot) {
                        Ok(()) => WearSlotResult {
                            slot: slot.slot,
                            outcome: WearOutcome::Equipped,
                            detail: None,
                        },
                        Err(detail) => failed_slot(slot.slot, detail),
                    }
                }
                PreparedSlot::Settled(result) => result,
            })
            .collect();
        if let Err(error) = document.write(&self.path) {
            return failed_wear(command, error.to_string());
        }
        WearResult {
            character_guid: command.character_guid,
            slots: results,
        }
    }
}

/// One fixture slot that either needs a write or is already settled.
enum PreparedSlot {
    Ready(WearSlotCommand),
    Settled(WearSlotResult),
}

/// Applies one validated fixture wear to the in-memory document.
fn apply_fixture_wear(
    document: &mut FixtureDocument,
    character_guid: u64,
    slot: &WearSlotCommand,
) -> Result<(), String> {
    let fingerprint = document
        .artifacts
        .iter()
        .find(|artifact| artifact.guid == slot.artifact_guid)
        .map(|artifact| artifact.fingerprint.clone())
        .ok_or_else(|| "代理仓库中找不到该实例".to_owned())?;
    for artifact in &mut document.artifacts {
        if artifact.guid == slot.artifact_guid {
            artifact.equipped_by = Some(character_guid);
        } else if artifact.equipped_by == Some(character_guid) && artifact.slot == slot.slot {
            artifact.equipped_by = None;
        }
    }
    for equipment in &mut document.equipment {
        if equipment.character_guid == character_guid {
            equipment
                .artifacts
                .retain(|artifact| artifact.slot != slot.slot);
        } else {
            equipment
                .artifacts
                .retain(|artifact| artifact.guid != slot.artifact_guid);
        }
    }
    let position = if let Some(position) = document
        .equipment
        .iter()
        .position(|equipment| equipment.character_guid == character_guid)
    {
        position
    } else {
        document.equipment.push(CharacterEquipment {
            character_guid,
            artifacts: Vec::new(),
        });
        document.equipment.len() - 1
    };
    let target = &mut document.equipment[position];
    target
        .artifacts
        .push(genshin_go_proxy_protocol::EquippedArtifact {
            slot: slot.slot,
            guid: slot.artifact_guid,
            fingerprint,
        });
    Ok(())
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

    fn equip(
        &self,
        character_guid: u64,
        slot: ArtifactSlot,
        artifact_guid: u64,
        expected_fingerprint: &str,
    ) -> Result<(), String> {
        crate::live::equip(character_guid, slot, artifact_guid, expected_fingerprint)?;
        if let Ok(mut guard) = self.cache.lock() {
            *guard = None;
        }
        Ok(())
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
    fn wear_skips_missing_and_mismatched_slots_and_equips_the_rest() {
        let command = WearCommand {
            character_guid: 11,
            slots: vec![
                WearSlotCommand {
                    slot: ArtifactSlot::Flower,
                    artifact_guid: 99,
                    fingerprint: "missing".into(),
                },
                WearSlotCommand {
                    slot: ArtifactSlot::Flower,
                    artifact_guid: 21,
                    fingerprint: "stale".into(),
                },
                WearSlotCommand {
                    slot: ArtifactSlot::Sands,
                    artifact_guid: 22,
                    fingerprint: "fp-22".into(),
                },
            ],
        };
        let mut written = Vec::new();
        let result = wear_from_snapshot(&sample_snapshot(), &command, |character, slot| {
            written.push((character, slot.slot, slot.artifact_guid));
            Ok(())
        });
        assert_eq!(
            result
                .slots
                .iter()
                .map(|slot| slot.outcome)
                .collect::<Vec<_>>(),
            [
                WearOutcome::Missing,
                WearOutcome::FingerprintMismatch,
                WearOutcome::Equipped
            ]
        );
        assert_eq!(written, vec![(11, ArtifactSlot::Sands, 22)]);
        assert!(result.slots[0].detail.is_some());
        assert!(result.slots[1].detail.is_some());
        assert!(result.slots[2].detail.is_none());
    }

    #[test]
    fn wear_rejects_unknown_character_and_wrong_slot_before_writing() {
        let command = WearCommand {
            character_guid: 77,
            slots: vec![WearSlotCommand {
                slot: ArtifactSlot::Flower,
                artifact_guid: 21,
                fingerprint: "fp-21".into(),
            }],
        };
        let mut calls = 0;
        let result = wear_from_snapshot(&sample_snapshot(), &command, |_, _| {
            calls += 1;
            Ok(())
        });
        assert_eq!(calls, 0);
        assert_eq!(result.slots[0].outcome, WearOutcome::Failed);
        assert!(
            result.slots[0]
                .detail
                .as_deref()
                .is_some_and(|detail| detail.contains("角色"))
        );

        let wrong_slot = WearCommand {
            character_guid: 11,
            slots: vec![WearSlotCommand {
                slot: ArtifactSlot::Circlet,
                artifact_guid: 21,
                fingerprint: "fp-21".into(),
            }],
        };
        let result = wear_from_snapshot(&sample_snapshot(), &wrong_slot, |_, _| {
            calls += 1;
            Ok(())
        });
        assert_eq!(calls, 0);
        assert_eq!(result.slots[0].outcome, WearOutcome::Failed);
    }

    #[test]
    fn wear_reports_a_real_equip_failure_for_that_slot_only() {
        let command = WearCommand {
            character_guid: 11,
            slots: vec![
                WearSlotCommand {
                    slot: ArtifactSlot::Flower,
                    artifact_guid: 21,
                    fingerprint: "fp-21".into(),
                },
                WearSlotCommand {
                    slot: ArtifactSlot::Sands,
                    artifact_guid: 22,
                    fingerprint: "fp-22".into(),
                },
            ],
        };
        let result = wear_from_snapshot(&sample_snapshot(), &command, |_, slot| {
            if slot.artifact_guid == 21 {
                Err("客户端拒绝换装".to_owned())
            } else {
                Ok(())
            }
        });
        assert_eq!(result.slots[0].outcome, WearOutcome::Failed);
        assert_eq!(result.slots[0].detail.as_deref(), Some("客户端拒绝换装"));
        assert_eq!(result.slots[1].outcome, WearOutcome::Equipped);
    }

    #[test]
    fn fixture_wear_persists_equipment_and_moves_instance_owner() {
        let path = fixture_directory("fixture-wear").join("snapshot.json");
        fs::write(
            &path,
            br#"{
                "game_build": "7.2.0",
                "uid_readable": true,
                "uid": 800000001,
                "characters": [
                    {"guid": 11, "config_id": 1000, "name": "A", "level": 90,
                     "constellation": 0, "talents": {"normal_attack": 1, "elemental_skill": 1, "elemental_burst": 1}},
                    {"guid": 12, "config_id": 1001, "name": "B", "level": 90,
                     "constellation": 0, "talents": {"normal_attack": 1, "elemental_skill": 1, "elemental_burst": 1}}
                ],
                "artifacts": [
                    {"guid": 21, "config_id": 2000, "set_id": 150, "slot": "flower", "level": 20,
                     "rarity": 5, "main_stat": "hp", "sub_stats": [], "equipped_by": 12,
                     "locked": true, "fingerprint": "fp-21"}
                ],
                "equipment": [
                    {"character_guid": 12, "artifacts": [{"slot": "flower", "guid": 21, "fingerprint": "fp-21"}]}
                ]
            }"#,
        )
        .unwrap_or_else(|error| panic!("写入夹具失败：{error}"));
        let source = FixtureSource::new(path.clone());
        let result = source.wear(&WearCommand {
            character_guid: 11,
            slots: vec![WearSlotCommand {
                slot: ArtifactSlot::Flower,
                artifact_guid: 21,
                fingerprint: "fp-21".into(),
            }],
        });
        assert_eq!(result.slots[0].outcome, WearOutcome::Equipped);
        let reopened = FixtureDocument::read(&path)
            .unwrap_or_else(|error| panic!("重新读取夹具失败：{error}"));
        assert_eq!(reopened.artifacts[0].equipped_by, Some(11));
        let target = reopened
            .equipment
            .iter()
            .find(|equipment| equipment.character_guid == 11)
            .unwrap_or_else(|| panic!("缺少目标角色装备记录"));
        assert_eq!(target.artifacts.len(), 1);
        assert_eq!(target.artifacts[0].guid, 21);
        let transferred = reopened
            .equipment
            .iter()
            .find(|equipment| equipment.character_guid == 12)
            .unwrap_or_else(|| panic!("缺少原角色装备记录"));
        assert_eq!(transferred.artifacts.len(), 0);
    }

    #[test]
    fn live_source_fails_closed_when_the_build_is_not_verified() {
        let source = LiveSource {
            game_build: "9.9.9".into(),
            cache: Mutex::new(None),
        };
        let result = source.wear(&WearCommand {
            character_guid: 11,
            slots: vec![WearSlotCommand {
                slot: ArtifactSlot::Flower,
                artifact_guid: 21,
                fingerprint: "fp-21".into(),
            }],
        });
        assert_eq!(result.slots[0].outcome, WearOutcome::Failed);
        assert!(
            result.slots[0]
                .detail
                .as_deref()
                .is_some_and(|detail| detail.contains("不在已验证列表"))
        );
    }

    fn sample_snapshot() -> Snapshot {
        Snapshot {
            uid: Some(800_000_000),
            scene_id: Some(10_001),
            team: vec![11],
            characters: vec![Character {
                guid: 11,
                config_id: 1000,
                name: "A".into(),
                level: 90,
                constellation: 0,
                talents: genshin_go_proxy_protocol::TalentLevels {
                    normal_attack: 1,
                    elemental_skill: 1,
                    elemental_burst: 1,
                },
            }],
            artifacts: vec![
                Artifact {
                    guid: 21,
                    config_id: 2000,
                    set_id: 150,
                    slot: ArtifactSlot::Flower,
                    level: 20,
                    rarity: 5,
                    main_stat: "hp".into(),
                    sub_stats: Vec::new(),
                    equipped_by: None,
                    locked: true,
                    fingerprint: "fp-21".into(),
                },
                Artifact {
                    guid: 22,
                    config_id: 2001,
                    set_id: 150,
                    slot: ArtifactSlot::Sands,
                    level: 20,
                    rarity: 5,
                    main_stat: "atk_".into(),
                    sub_stats: Vec::new(),
                    equipped_by: None,
                    locked: true,
                    fingerprint: "fp-22".into(),
                },
            ],
            equipment: std::collections::BTreeMap::new(),
        }
    }
}
