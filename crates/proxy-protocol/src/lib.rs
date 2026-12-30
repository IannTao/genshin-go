//! Private framed protocol shared by the launcher and the first-party in-game agent.
//!
//! Frames are a 4-byte little-endian payload length followed by one UTF-8 JSON
//! [`Envelope`]. The protocol is intentionally private: it never opens TCP or
//! HTTP endpoints and is only carried over a local named pipe created with the
//! current user's ACL.
//!
//! The crate holds every wire type and the handshake allowlist so the launcher
//! and the injected agent serialize the same messages. UI-facing status labels
//! stay in the launcher and are derived from [`ProxyStatus`].

use std::fmt;

use serde::{Deserialize, Serialize};

/// Version of the in-game agent shipped with this launcher.
pub const AGENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Private pipe protocol version understood by this launcher.
pub const AGENT_PROTOCOL_VERSION: &str = "1";

/// Largest frame payload accepted by either side, in bytes.
pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;

/// Environment variable that overrides the default local pipe path.
///
/// Tests and development builds use it to point the client at an isolated
/// named-pipe test server without touching the production pipe.
pub const PROXY_PIPE_ENV: &str = "GENSHIN_GO_PROXY_PIPE";

/// Default local named pipe served by the in-game agent.
pub const DEFAULT_PIPE_PATH: &str = r"\\.\pipe\genshin-go-agent";

/// Game client builds accepted by this launcher build.
///
/// The in-game agent is versioned with the launcher, so this list is updated
/// together with the injection entry point after a new client build was
/// verified. Unknown builds fail closed and leave presets read-only.
pub const SUPPORTED_GAME_BUILDS: &[&str] = &["7.2.0"];

/// Artifact slot in the five-piece equipment layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactSlot {
    /// Flower of Life.
    Flower,
    /// Plume of Death.
    Plume,
    /// Sands of Eon.
    Sands,
    /// Goblet of Eonothem.
    Goblet,
    /// Circlet of Logos.
    Circlet,
}

impl ArtifactSlot {
    /// Every slot in the order the game displays them.
    pub const ALL: [Self; 5] = [
        Self::Flower,
        Self::Plume,
        Self::Sands,
        Self::Goblet,
        Self::Circlet,
    ];

    /// Returns the stable `GOOD` slot key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Flower => "flower",
            Self::Plume => "plume",
            Self::Sands => "sands",
            Self::Goblet => "goblet",
            Self::Circlet => "circlet",
        }
    }

    /// Returns the authoritative Chinese slot name from the shared key labels.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Flower => genshin_data::keys::SlotKey::Flower.label(),
            Self::Plume => genshin_data::keys::SlotKey::Plume.label(),
            Self::Sands => genshin_data::keys::SlotKey::Sands.label(),
            Self::Goblet => genshin_data::keys::SlotKey::Goblet.label(),
            Self::Circlet => genshin_data::keys::SlotKey::Circlet.label(),
        }
    }
}

/// Talent levels reported for one owned character.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TalentLevels {
    /// Normal attack level.
    pub normal_attack: u32,
    /// Elemental skill level.
    pub elemental_skill: u32,
    /// Elemental burst level.
    pub elemental_burst: u32,
}

/// One owned character reported by the agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    /// Stable in-game instance GUID.
    pub guid: u64,
    /// Static character config ID.
    pub config_id: u32,
    /// Display name of the character.
    pub name: String,
    /// Character level.
    pub level: u32,
    /// Unlocked constellation count.
    pub constellation: u32,
    /// Talent levels.
    pub talents: TalentLevels,
}

/// One artifact reported by the warehouse enumeration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    /// Stable in-game instance GUID.
    pub guid: u64,
    /// Static artifact config ID.
    pub config_id: u32,
    /// Artifact set ID.
    pub set_id: u32,
    /// Equipment slot.
    pub slot: ArtifactSlot,
    /// Enhancement level.
    pub level: u32,
    /// Rarity in stars.
    pub rarity: u32,
    /// Main stat identifier.
    pub main_stat: String,
    /// Sub stat identifiers.
    pub sub_stats: Vec<String>,
    /// Instance GUID of the character currently wearing it, when equipped.
    pub equipped_by: Option<u64>,
    /// Whether the player locked the artifact.
    pub locked: bool,
    /// Fingerprint used to detect a changed instance before writing.
    pub fingerprint: String,
}

/// One artifact currently equipped on a character.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquippedArtifact {
    /// Equipment slot.
    pub slot: ArtifactSlot,
    /// Equipped artifact instance GUID.
    pub guid: u64,
    /// Fingerprint of the equipped artifact.
    pub fingerprint: String,
}

/// Current equipment of one character.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterEquipment {
    /// Character whose equipment was read.
    pub character_guid: u64,
    /// Currently equipped artifacts, one entry per occupied slot.
    pub artifacts: Vec<EquippedArtifact>,
}

/// One per-slot wear instruction sent by the launcher.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WearSlotCommand {
    /// Target slot.
    pub slot: ArtifactSlot,
    /// Artifact instance GUID to equip.
    pub artifact_guid: u64,
    /// Fingerprint expected at execution time.
    pub fingerprint: String,
}

/// One wear request containing already resolved per-slot commands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WearCommand {
    /// Target character instance GUID.
    pub character_guid: u64,
    /// Per-slot instructions; empty slots are omitted by the caller.
    pub slots: Vec<WearSlotCommand>,
}

/// Outcome of one per-slot wear command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WearOutcome {
    /// The artifact was equipped.
    Equipped,
    /// The instance no longer exists.
    Missing,
    /// The instance fingerprint no longer matches.
    FingerprintMismatch,
    /// The in-game write failed for another reason.
    Failed,
}

/// Result of one per-slot wear command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WearSlotResult {
    /// Slot the command targeted.
    pub slot: ArtifactSlot,
    /// Per-slot outcome.
    pub outcome: WearOutcome,
    /// Optional agent detail for failures.
    pub detail: Option<String>,
}

/// Per-slot result of one wear request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WearResult {
    /// Target character instance GUID.
    pub character_guid: u64,
    /// Results in the same order as the submitted commands.
    pub slots: Vec<WearSlotResult>,
}

/// Snapshot reported by the agent status request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentStatus {
    /// Current verified UID, present only when readable.
    pub uid: Option<u32>,
    /// Whether the agent can read a verified current UID.
    pub uid_readable: bool,
    /// Current scene ID, when known.
    pub scene_id: Option<u32>,
    /// Current team member character GUIDs.
    pub team: Vec<u64>,
}

/// Handshake payload reported by the agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloInfo {
    /// Version of the loaded agent binary.
    pub agent_version: String,
    /// Private pipe protocol version reported by the agent.
    pub protocol_version: String,
    /// Game client build reported by the agent.
    pub game_build: String,
    /// Current verified UID, present only when readable.
    pub uid: Option<u32>,
    /// Whether the agent can read a verified current UID.
    pub uid_readable: bool,
}

/// Request sent by the launcher to the agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", content = "value", rename_all = "snake_case")]
pub enum ProxyRequest {
    /// Starts the version handshake.
    Hello,
    /// Reads the current agent status snapshot.
    Status,
    /// Enumerates owned characters.
    ListCharacters,
    /// Enumerates the complete artifact warehouse.
    ListArtifacts,
    /// Reads the current equipment of one character.
    CurrentEquipment {
        /// Character instance GUID to read.
        character_guid: u64,
    },
    /// Executes already resolved per-slot wear commands.
    Wear(WearCommand),
}

/// Response sent by the agent for one request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", content = "value", rename_all = "snake_case")]
pub enum ProxyResponse {
    /// Handshake result.
    Hello(HelloInfo),
    /// Current agent status.
    Status(AgentStatus),
    /// Owned characters.
    Characters(Vec<Character>),
    /// Complete artifact warehouse.
    Artifacts(Vec<Artifact>),
    /// Current equipment of one character.
    Equipment(CharacterEquipment),
    /// Per-slot wear result.
    Wear(WearResult),
}

/// Unsolicited event pushed by the agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", content = "value", rename_all = "snake_case")]
pub enum AgentEvent {
    /// A verified current UID became readable.
    UidReadable {
        /// Verified current UID.
        uid: u32,
    },
    /// The player entered another scene.
    SceneChanged {
        /// New scene ID.
        scene_id: u32,
    },
    /// The active team changed.
    TeamChanged {
        /// Current team member character GUIDs.
        members: Vec<u64>,
    },
}

/// One framed message exchanged over the private pipe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    /// Protocol version carried by this envelope.
    pub protocol: String,
    /// Request/response correlation ID; absent for events.
    pub id: Option<u64>,
    /// Message body.
    pub message: Message,
}

/// Direction-tagged message body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Message {
    /// Message from the launcher.
    Request(ProxyRequest),
    /// Reply from the agent.
    Response(ProxyResponse),
    /// Unsolicited agent event.
    Event(AgentEvent),
}

impl Envelope {
    /// Builds a request envelope with the current protocol version.
    #[must_use]
    pub fn request(id: u64, request: ProxyRequest) -> Self {
        Self {
            protocol: AGENT_PROTOCOL_VERSION.to_owned(),
            id: Some(id),
            message: Message::Request(request),
        }
    }

    /// Builds a response envelope with the current protocol version.
    #[must_use]
    pub fn response(id: u64, response: ProxyResponse) -> Self {
        Self {
            protocol: AGENT_PROTOCOL_VERSION.to_owned(),
            id: Some(id),
            message: Message::Response(response),
        }
    }

    /// Builds an event envelope with the current protocol version.
    #[must_use]
    pub fn event(event: AgentEvent) -> Self {
        Self {
            protocol: AGENT_PROTOCOL_VERSION.to_owned(),
            id: None,
            message: Message::Event(event),
        }
    }

    /// Rejects envelopes that do not carry the expected protocol version.
    pub fn ensure_protocol(&self, expected: &str) -> Result<(), ProxyError> {
        if self.protocol == expected {
            Ok(())
        } else {
            Err(ProxyError::ProtocolVersionMismatch {
                reported: self.protocol.clone(),
                expected: expected.to_owned(),
            })
        }
    }
}

/// Whether a handshake is accepted, and why it was rejected otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandshakeFailureKind {
    /// The agent reports an unsupported protocol version.
    Protocol,
    /// The agent reports a game build outside the allowlist.
    GameBuild,
    /// The handshake fields contradict each other.
    Inconsistent,
}

/// Detailed rejection of one agent handshake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandshakeFailure {
    /// Agent version reported by the agent.
    pub agent_version: String,
    /// Protocol version reported by the agent.
    pub protocol_version: String,
    /// Game build reported by the agent.
    pub game_build: String,
    /// Protocol version accepted by this launcher.
    pub supported_protocol: String,
    /// Game builds accepted by this launcher.
    pub supported_builds: Vec<String>,
    /// Distinguishes protocol, build, and inconsistent handshakes.
    pub kind: HandshakeFailureKind,
}

/// Result of validating one agent handshake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandshakeOutcome {
    /// Handshake accepted with the reported information.
    Accepted(HelloInfo),
    /// Handshake rejected with a distinguishable reason.
    Rejected(HandshakeFailure),
}

impl HandshakeOutcome {
    /// Returns the transport status for this handshake result.
    #[must_use]
    pub fn status(&self) -> ProxyStatus {
        match self {
            Self::Accepted(hello) => ProxyStatus::Connected(ProxyConnection {
                agent_version: hello.agent_version.clone(),
                game_build: hello.game_build.clone(),
                protocol_version: hello.protocol_version.clone(),
            }),
            Self::Rejected(failure) => ProxyStatus::VersionMismatch(ProxyMismatch {
                agent_version: failure.agent_version.clone(),
                game_build: failure.game_build.clone(),
                protocol_version: failure.protocol_version.clone(),
                expected_protocol: failure.supported_protocol.clone(),
            }),
        }
    }
}

/// Protocol/build allowlist applied to an agent handshake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandshakePolicy {
    /// Protocol version accepted by the launcher.
    pub protocol_version: String,
    /// Game builds accepted by the launcher.
    pub supported_game_builds: Vec<String>,
}

impl Default for HandshakePolicy {
    fn default() -> Self {
        Self {
            protocol_version: AGENT_PROTOCOL_VERSION.to_owned(),
            supported_game_builds: SUPPORTED_GAME_BUILDS
                .iter()
                .map(|build| (*build).to_owned())
                .collect(),
        }
    }
}

impl HandshakePolicy {
    /// Validates one handshake against the protocol and build allowlist.
    #[must_use]
    pub fn validate(&self, hello: &HelloInfo, envelope_protocol: &str) -> HandshakeOutcome {
        let failure = |kind| HandshakeFailure {
            agent_version: hello.agent_version.clone(),
            protocol_version: hello.protocol_version.clone(),
            game_build: hello.game_build.clone(),
            supported_protocol: self.protocol_version.clone(),
            supported_builds: self.supported_game_builds.clone(),
            kind,
        };
        if hello.protocol_version != envelope_protocol {
            return HandshakeOutcome::Rejected(failure(HandshakeFailureKind::Inconsistent));
        }
        if hello.protocol_version != self.protocol_version {
            return HandshakeOutcome::Rejected(failure(HandshakeFailureKind::Protocol));
        }
        if !self
            .supported_game_builds
            .iter()
            .any(|build| build == &hello.game_build)
        {
            return HandshakeOutcome::Rejected(failure(HandshakeFailureKind::GameBuild));
        }
        if hello.uid_readable != hello.uid.is_some() {
            return HandshakeOutcome::Rejected(failure(HandshakeFailureKind::Inconsistent));
        }
        HandshakeOutcome::Accepted(hello.clone())
    }
}

/// One accepted or rejected agent connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProxyStatus {
    /// The agent is not connected or the transport failed.
    Disconnected,
    /// The agent connected and passed the version handshake.
    Connected(ProxyConnection),
    /// The agent connected but its build or protocol is not accepted.
    VersionMismatch(ProxyMismatch),
}

/// One accepted handshake reported by the in-game agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxyConnection {
    /// Version of the loaded agent binary.
    pub agent_version: String,
    /// Build identifier reported by the game client.
    pub game_build: String,
    /// Private pipe protocol version reported by the agent.
    pub protocol_version: String,
}

/// One rejected handshake reported by the in-game agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxyMismatch {
    /// Version of the loaded agent binary.
    pub agent_version: String,
    /// Build identifier reported by the game client.
    pub game_build: String,
    /// Protocol version reported by the agent.
    pub protocol_version: String,
    /// Protocol version accepted by this launcher.
    pub expected_protocol: String,
}

/// Failure result of one protocol or pipe operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProxyError {
    /// The local pipe could not be opened.
    Connect(String),
    /// An encoded message could not be serialized.
    Encode(String),
    /// A read or write over the pipe failed.
    Io(String),
    /// The agent did not answer before the deadline.
    Timeout,
    /// The agent closed the pipe.
    Disconnected,
    /// The session already hit a transport error and must reconnect.
    SessionClosed,
    /// A frame declared more bytes than the launcher accepts.
    FrameTooLarge {
        /// Declared payload size.
        size: usize,
        /// Maximum accepted payload size.
        max: usize,
    },
    /// A frame header, body, or required field is invalid.
    MalformedFrame(String),
    /// The peer used an unsupported protocol version.
    ProtocolVersionMismatch {
        /// Version reported by the peer.
        reported: String,
        /// Version expected by the launcher.
        expected: String,
    },
    /// The agent handshake was rejected.
    Handshake(Box<HandshakeFailure>),
    /// The agent sent a message the caller did not expect.
    UnexpectedMessage {
        /// Kind of message the caller expected.
        expected: &'static str,
    },
}

impl ProxyError {
    /// Returns the transport status for this failure.
    ///
    /// Handshake mismatches become [`ProxyStatus::VersionMismatch`] so the
    /// launcher can enter its read-only state. Every other failure is reported
    /// as disconnected.
    #[must_use]
    pub fn status(&self) -> ProxyStatus {
        match self {
            Self::Handshake(failure)
                if matches!(
                    failure.kind,
                    HandshakeFailureKind::Protocol | HandshakeFailureKind::GameBuild
                ) =>
            {
                HandshakeOutcome::Rejected((**failure).clone()).status()
            }
            _ => ProxyStatus::Disconnected,
        }
    }
}

impl fmt::Display for ProxyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(detail) => write!(formatter, "无法连接游戏内代理管道：{detail}"),
            Self::Encode(detail) => write!(formatter, "游戏内代理消息编码失败：{detail}"),
            Self::Io(detail) => write!(formatter, "与游戏内代理通信失败：{detail}"),
            Self::Timeout => formatter.write_str("游戏内代理响应超时"),
            Self::Disconnected => formatter.write_str("游戏内代理连接已断开"),
            Self::SessionClosed => formatter.write_str("游戏内代理会话已失效，请重新连接"),
            Self::FrameTooLarge { size, max } => {
                write!(
                    formatter,
                    "游戏内代理消息过大（{size} 字节，上限 {max} 字节）"
                )
            }
            Self::MalformedFrame(detail) => {
                write!(formatter, "游戏内代理消息格式异常：{detail}")
            }
            Self::ProtocolVersionMismatch { reported, expected } => write!(
                formatter,
                "游戏内代理协议版本 {reported} 不受支持（需要 {expected}）"
            ),
            Self::Handshake(failure) => write!(formatter, "游戏内代理握手被拒绝：{failure}"),
            Self::UnexpectedMessage { expected } => {
                write!(formatter, "游戏内代理返回了意外消息，期望{expected}")
            }
        }
    }
}

impl fmt::Display for HandshakeFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            HandshakeFailureKind::Protocol => write!(
                formatter,
                "协议版本 {} 不受支持（启动器支持 {}）",
                self.protocol_version, self.supported_protocol
            ),
            HandshakeFailureKind::GameBuild => {
                write!(formatter, "游戏构建 {} 不在允许列表中", self.game_build)
            }
            HandshakeFailureKind::Inconsistent => {
                formatter.write_str("握手字段不一致，无法确认代理状态")
            }
        }
    }
}

impl std::error::Error for ProxyError {}

fn malformed(detail: impl Into<String>) -> ProxyError {
    ProxyError::MalformedFrame(detail.into())
}

/// Encodes one envelope into a length-prefixed frame.
pub fn encode_frame(envelope: &Envelope) -> Result<Vec<u8>, ProxyError> {
    let payload =
        serde_json::to_vec(envelope).map_err(|error| ProxyError::Encode(error.to_string()))?;
    let length = u32::try_from(payload.len())
        .map_err(|_| ProxyError::Encode("消息超过帧长度上限".to_owned()))?;
    if payload.is_empty() {
        return Err(ProxyError::Encode("消息体为空".to_owned()));
    }
    if payload.len() > MAX_FRAME_BYTES {
        return Err(ProxyError::FrameTooLarge {
            size: payload.len(),
            max: MAX_FRAME_BYTES,
        });
    }
    let mut frame = Vec::with_capacity(4 + payload.len());
    frame.extend_from_slice(&length.to_le_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

/// Decodes exactly one length-prefixed frame.
pub fn decode_frame(frame: &[u8]) -> Result<Envelope, ProxyError> {
    if frame.len() < 4 {
        return Err(malformed("帧头不完整"));
    }
    let length = u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]) as usize;
    if length == 0 {
        return Err(malformed("帧长度为零"));
    }
    if length > MAX_FRAME_BYTES {
        return Err(ProxyError::FrameTooLarge {
            size: length,
            max: MAX_FRAME_BYTES,
        });
    }
    if frame.len() != 4 + length {
        return Err(malformed("帧长度与消息体不一致"));
    }
    decode_payload(&frame[4..])
}

/// Decodes one JSON payload without the length prefix.
pub fn decode_payload(payload: &[u8]) -> Result<Envelope, ProxyError> {
    serde_json::from_slice(payload).map_err(|error| malformed(error.to_string()))
}

/// Incremental decoder that tolerates arbitrary frame boundaries.
#[derive(Debug, Default)]
pub struct FrameDecoder {
    buffer: Vec<u8>,
    max_frame_bytes: usize,
}

impl FrameDecoder {
    /// Creates a decoder with the default frame limit.
    #[must_use]
    pub fn new() -> Self {
        Self {
            buffer: Vec::new(),
            max_frame_bytes: MAX_FRAME_BYTES,
        }
    }

    /// Creates a decoder with a custom frame limit.
    #[must_use]
    pub fn with_limit(max_frame_bytes: usize) -> Self {
        Self {
            buffer: Vec::new(),
            max_frame_bytes,
        }
    }

    /// Appends bytes and returns every complete frame now available.
    pub fn feed(&mut self, bytes: &[u8]) -> Result<Vec<Envelope>, ProxyError> {
        self.buffer.extend_from_slice(bytes);
        let mut frames = Vec::new();
        loop {
            if self.buffer.len() < 4 {
                break;
            }
            let length = u32::from_le_bytes([
                self.buffer[0],
                self.buffer[1],
                self.buffer[2],
                self.buffer[3],
            ]) as usize;
            if length == 0 {
                return Err(malformed("帧长度为零"));
            }
            if length > self.max_frame_bytes {
                return Err(ProxyError::FrameTooLarge {
                    size: length,
                    max: self.max_frame_bytes,
                });
            }
            if self.buffer.len() < 4 + length {
                break;
            }
            let frame: Vec<u8> = self.buffer.drain(..4 + length).collect();
            frames.push(decode_frame(&frame)?);
        }
        Ok(frames)
    }

    /// Rejects a stream that ends in the middle of a frame.
    pub fn finish(&self) -> Result<(), ProxyError> {
        if self.buffer.is_empty() {
            Ok(())
        } else {
            Err(malformed("帧不完整"))
        }
    }
}

/// Accepts only local named-pipe paths and rejects remote or file paths.
pub fn validate_local_pipe_path(path: &str) -> Result<String, ProxyError> {
    const PREFIX: &str = r"\\.\pipe\";
    if !path
        .get(..PREFIX.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(PREFIX))
    {
        return Err(ProxyError::Connect(
            "游戏内代理管道必须位于本机 \\\\.\\pipe\\ 下".to_owned(),
        ));
    }
    let name = &path[PREFIX.len()..];
    let invalid = name.is_empty()
        || name.len() > 200
        || name.contains(['\\', '/'])
        || name.contains("..")
        || name.chars().any(char::is_control);
    if invalid {
        return Err(ProxyError::Connect("游戏内代理管道名称无效".to_owned()));
    }
    Ok(path.to_owned())
}
