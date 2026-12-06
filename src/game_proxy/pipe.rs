//! Windows named-pipe client for the first-party in-game agent.
//!
//! The launcher is always the pipe client and the agent is the local pipe
//! server. Only `\\.\pipe\` paths are accepted, so the transport never leaves
//! the machine and never opens TCP or HTTP endpoints. The agent creates the
//! pipe with a DACL for the current user; this module only connects to it.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    time::Duration,
};

use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::windows::named_pipe::{ClientOptions, NamedPipeClient},
    runtime::Runtime,
};

use super::{
    EquippedSlot, GameProxyPort, GameProxyStatus, WearCommand, WearReport, WearSlotReport,
    WearSlotStatus,
    protocol::{
        AgentEvent, AgentStatus, Artifact, Character, CharacterEquipment, DEFAULT_PIPE_PATH,
        Envelope, HandshakeOutcome, HandshakePolicy, HelloInfo, MAX_FRAME_BYTES, Message,
        PROXY_PIPE_ENV, ProxyError, ProxyRequest, ProxyResponse, WearCommand as AgentWearCommand,
        WearResult, decode_payload, encode_frame, validate_local_pipe_path,
    },
};

/// Consecutive failed polls before a connected status is downgraded.
const DISCONNECT_GRACE: u32 = 5;

/// Connect and request deadlines used by [`GameProxyClient`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProxyTimeouts {
    /// Deadline for opening the local pipe.
    pub connect: Duration,
    /// Deadline for one handshake or request/response round trip.
    pub request: Duration,
}

impl Default for ProxyTimeouts {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(3),
            request: Duration::from_secs(5),
        }
    }
}

/// Blocking named-pipe client used by the launcher.
#[derive(Clone, Debug)]
pub struct GameProxyClient {
    pipe: String,
    policy: HandshakePolicy,
    timeouts: ProxyTimeouts,
}

impl GameProxyClient {
    /// Creates a client for the default pipe or the `GENSHIN_GO_PROXY_PIPE` override.
    pub fn new() -> Result<Self, ProxyError> {
        let pipe = match std::env::var(PROXY_PIPE_ENV) {
            Ok(value) => validate_local_pipe_path(&value)?,
            Err(_) => DEFAULT_PIPE_PATH.to_owned(),
        };
        Ok(Self {
            pipe,
            policy: HandshakePolicy::default(),
            timeouts: ProxyTimeouts::default(),
        })
    }

    /// Creates a client for one explicit local pipe path.
    pub fn for_pipe(pipe: &str) -> Result<Self, ProxyError> {
        Ok(Self {
            pipe: validate_local_pipe_path(pipe)?,
            policy: HandshakePolicy::default(),
            timeouts: ProxyTimeouts::default(),
        })
    }

    /// Replaces the handshake allowlist.
    #[must_use]
    pub fn with_policy(mut self, policy: HandshakePolicy) -> Self {
        self.policy = policy;
        self
    }

    /// Replaces the connect and request deadlines.
    #[must_use]
    pub fn with_timeouts(mut self, timeouts: ProxyTimeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    /// Returns the validated local pipe path used by this client.
    #[must_use]
    pub fn pipe_path(&self) -> &str {
        &self.pipe
    }

    /// Connects, performs the handshake, and returns a writable session.
    ///
    /// A protocol or build mismatch returns [`ProxyError::Handshake`] so the
    /// caller can map it through [`ProxyError::status`] into the existing
    /// read-only [`GameProxyStatus::VersionMismatch`] state.
    pub fn connect(&self) -> Result<AgentSession, ProxyError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()
            .map_err(|error| ProxyError::Io(format!("无法启动代理通信运行时：{error}")))?;
        let (io, hello) = runtime.block_on(async {
            let path = self.pipe.clone();
            let pipe = tokio::time::timeout(
                self.timeouts.connect,
                tokio::task::spawn_blocking(move || ClientOptions::new().open(path)),
            )
            .await
            .map_err(|_| ProxyError::Timeout)?
            .map_err(|error| ProxyError::Io(format!("无法启动代理连接任务：{error}")))?
            .map_err(|error| ProxyError::Connect(error.to_string()))?;
            let mut io = PipeIo::new(pipe);
            let hello = tokio::time::timeout(self.timeouts.request, io.handshake(&self.policy))
                .await
                .map_err(|_| ProxyError::Timeout)??;
            Ok::<_, ProxyError>((io, hello))
        })?;
        Ok(AgentSession {
            runtime,
            io,
            hello,
            policy: self.policy.clone(),
            timeouts: self.timeouts,
            closed: false,
        })
    }

    /// Connects once and maps the result into the UI-facing proxy status.
    #[must_use]
    pub fn handshake_status(&self) -> GameProxyStatus {
        self.connect().map_or_else(
            |error| GameProxyStatus::from(error.status()),
            |session| session.handshake_status(),
        )
    }
}

/// One handshaken connection to the in-game agent.
pub struct AgentSession {
    runtime: Runtime,
    io: PipeIo,
    hello: HelloInfo,
    policy: HandshakePolicy,
    timeouts: ProxyTimeouts,
    closed: bool,
}

impl AgentSession {
    /// Returns the accepted handshake information.
    #[must_use]
    pub fn hello(&self) -> &HelloInfo {
        &self.hello
    }

    /// Returns the UI-facing status of this accepted handshake.
    #[must_use]
    pub fn handshake_status(&self) -> GameProxyStatus {
        GameProxyStatus::from(HandshakeOutcome::Accepted(self.hello.clone()).status())
    }

    /// Reads the current agent status snapshot.
    pub fn status(&mut self) -> Result<AgentStatus, ProxyError> {
        match self.request(ProxyRequest::Status)? {
            ProxyResponse::Status(status) => Ok(status),
            _ => Err(ProxyError::UnexpectedMessage {
                expected: "代理状态",
            }),
        }
    }

    /// Enumerates owned characters.
    pub fn characters(&mut self) -> Result<Vec<Character>, ProxyError> {
        match self.request(ProxyRequest::ListCharacters)? {
            ProxyResponse::Characters(characters) => Ok(characters),
            _ => Err(ProxyError::UnexpectedMessage {
                expected: "角色枚举",
            }),
        }
    }

    /// Enumerates the complete artifact warehouse.
    pub fn artifacts(&mut self) -> Result<Vec<Artifact>, ProxyError> {
        match self.request(ProxyRequest::ListArtifacts)? {
            ProxyResponse::Artifacts(artifacts) => Ok(artifacts),
            _ => Err(ProxyError::UnexpectedMessage {
                expected: "圣遗物仓库",
            }),
        }
    }

    /// Reads the current equipment of one character.
    pub fn equipment(&mut self, character_guid: u64) -> Result<CharacterEquipment, ProxyError> {
        match self.request(ProxyRequest::CurrentEquipment { character_guid })? {
            ProxyResponse::Equipment(equipment) => Ok(equipment),
            _ => Err(ProxyError::UnexpectedMessage {
                expected: "当前装备",
            }),
        }
    }

    /// Executes one already resolved per-slot wear command.
    pub fn wear(&mut self, command: AgentWearCommand) -> Result<WearResult, ProxyError> {
        match self.request(ProxyRequest::Wear(command))? {
            ProxyResponse::Wear(result) => Ok(result),
            _ => Err(ProxyError::UnexpectedMessage {
                expected: "穿戴结果",
            }),
        }
    }

    /// Drains any unsolicited events already buffered while answering requests.
    pub fn drain_buffered_events(&mut self) -> Vec<AgentEvent> {
        self.io.pending_events.drain(..).collect()
    }

    /// Waits up to `wait` for the next unsolicited event without closing the session on timeout.
    pub fn poll_event(&mut self, wait: Duration) -> Result<Option<AgentEvent>, ProxyError> {
        if let Some(event) = self.io.pending_events.pop_front() {
            return Ok(Some(event));
        }
        if self.closed {
            return Err(ProxyError::SessionClosed);
        }
        let protocol = self.policy.protocol_version.clone();
        let result = self.runtime.block_on(async {
            match tokio::time::timeout(wait, self.io.next_event(&protocol)).await {
                Ok(Ok(event)) => Ok(Some(event)),
                Ok(Err(error)) => Err(error),
                Err(_) => Ok(None),
            }
        });
        if result.is_err() {
            self.closed = true;
        }
        result
    }

    /// Waits for the next unsolicited scene, team, or UID event.
    pub fn next_event(&mut self, wait: Duration) -> Result<AgentEvent, ProxyError> {
        if let Some(event) = self.io.pending_events.pop_front() {
            return Ok(event);
        }
        if self.closed {
            return Err(ProxyError::SessionClosed);
        }
        let protocol = self.policy.protocol_version.clone();
        let result = self.runtime.block_on(async {
            tokio::time::timeout(wait, self.io.next_event(&protocol))
                .await
                .map_err(|_| ProxyError::Timeout)?
        });
        if result.is_err() {
            self.closed = true;
        }
        result
    }

    fn request(&mut self, request: ProxyRequest) -> Result<ProxyResponse, ProxyError> {
        if self.closed {
            return Err(ProxyError::SessionClosed);
        }
        let wait = self.timeouts.request;
        let protocol = self.policy.protocol_version.clone();
        let result = self.runtime.block_on(async {
            tokio::time::timeout(wait, self.io.request(request, &protocol))
                .await
                .map_err(|_| ProxyError::Timeout)?
        });
        if result.is_err() {
            self.closed = true;
        }
        result
    }
}

/// [`GameProxyPort`] adapter that caches the latest handshake status and events.
///
/// The UI reads the cached status on every render; call [`Self::refresh`] or
/// [`Self::poll_events`] when the launcher polls the agent so rendering never
/// blocks on the pipe.
pub struct NamedPipeGameProxyPort {
    client: GameProxyClient,
    status: RefCell<GameProxyStatus>,
    active_uid: RefCell<Option<String>>,
    scene_id: RefCell<Option<u32>>,
    team: RefCell<Vec<u64>>,
    pending_events: RefCell<VecDeque<AgentEvent>>,
    uid_reported: Cell<bool>,
    event_revision: Cell<u64>,
    session: RefCell<Option<AgentSession>>,
    misses: Cell<u32>,
}

impl NamedPipeGameProxyPort {
    /// Creates an adapter that starts in the disconnected state.
    #[must_use]
    pub fn new(client: GameProxyClient) -> Self {
        Self {
            client,
            status: RefCell::new(GameProxyStatus::Disconnected),
            active_uid: RefCell::new(None),
            scene_id: RefCell::new(None),
            team: RefCell::new(Vec::new()),
            pending_events: RefCell::new(VecDeque::new()),
            uid_reported: Cell::new(false),
            event_revision: Cell::new(0),
            session: RefCell::new(None),
            misses: Cell::new(0),
        }
    }

    /// Refreshes over the existing session, reconnecting only when it is gone.
    ///
    /// The agent accepts one client at a time, so dropping and reconnecting on
    /// every poll races the agent's next `CreateNamedPipe` instance and shows a
    /// false disconnected state. A transient busy/timeout keeps the previous
    /// status for up to [`DISCONNECT_GRACE`] polls.
    pub fn refresh(&self) {
        let mut session_slot = self.session.borrow_mut();
        if let Some(session) = session_slot.as_mut() {
            match session.status() {
                Ok(status) => {
                    self.misses.set(0);
                    self.remember(session);
                    self.apply_status(&status);
                    let buffered = session.drain_buffered_events();
                    self.push_events(buffered);
                    return;
                }
                Err(_) => {
                    session_slot.take();
                }
            }
        }
        drop(session_slot);
        match self.client.connect() {
            Ok(mut session) => {
                self.misses.set(0);
                self.remember(&session);
                if let Ok(status) = session.status() {
                    self.apply_status(&status);
                }
                let buffered = session.drain_buffered_events();
                self.push_events(buffered);
                *self.session.borrow_mut() = Some(session);
            }
            Err(error) => {
                let misses = self.misses.get().saturating_add(1);
                self.misses.set(misses);
                if misses >= DISCONNECT_GRACE {
                    self.reset_disconnected(GameProxyStatus::from(error.status()));
                }
            }
        }
    }

    /// Reads unsolicited events from the active pipe session within `wait`.
    pub fn poll_events(&self, wait: Duration) {
        let mut session_slot = self.session.borrow_mut();
        let Some(session) = session_slot.as_mut() else {
            return;
        };
        let mut collected = Vec::new();
        let mut budget = wait;
        let mut disconnected = false;
        loop {
            match session.poll_event(budget) {
                Ok(Some(event)) => {
                    collected.push(event);
                    budget = Duration::from_millis(1);
                }
                Ok(None) => break,
                Err(_) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            session_slot.take();
            drop(session_slot);
            self.reset_disconnected(GameProxyStatus::Disconnected);
            return;
        }
        drop(session_slot);
        self.push_events(collected);
    }

    fn reset_disconnected(&self, status: GameProxyStatus) {
        self.session.borrow_mut().take();
        *self.status.borrow_mut() = status;
        *self.active_uid.borrow_mut() = None;
        *self.scene_id.borrow_mut() = None;
        self.team.borrow_mut().clear();
        self.pending_events.borrow_mut().clear();
        self.uid_reported.set(false);
    }

    fn remember(&self, session: &AgentSession) {
        *self.status.borrow_mut() = session.handshake_status();
        let uid = session.hello().uid;
        *self.active_uid.borrow_mut() = uid.map(|value| value.to_string());
        if let Some(uid) = uid.filter(|_| session.hello().uid_readable && !self.uid_reported.get())
        {
            self.uid_reported.set(true);
            self.pending_events
                .borrow_mut()
                .push_back(AgentEvent::UidReadable { uid });
            self.bump_revision();
        }
    }

    fn apply_status(&self, status: &AgentStatus) {
        if status.uid_readable
            && let Some(uid) = status.uid
        {
            *self.active_uid.borrow_mut() = Some(uid.to_string());
            if !self.uid_reported.get() {
                self.uid_reported.set(true);
                self.pending_events
                    .borrow_mut()
                    .push_back(AgentEvent::UidReadable { uid });
                self.bump_revision();
            }
        }
        if status.scene_id.is_some() {
            *self.scene_id.borrow_mut() = status.scene_id;
        }
        if !status.team.is_empty() {
            (*self.team.borrow_mut()).clone_from(&status.team);
        }
    }

    fn push_events(&self, events: Vec<AgentEvent>) {
        if events.is_empty() {
            return;
        }
        for event in events {
            match &event {
                AgentEvent::UidReadable { uid } => {
                    *self.active_uid.borrow_mut() = Some(uid.to_string());
                    self.uid_reported.set(true);
                }
                AgentEvent::SceneChanged { scene_id } => {
                    *self.scene_id.borrow_mut() = Some(*scene_id);
                }
                AgentEvent::TeamChanged { members } => {
                    (*self.team.borrow_mut()).clone_from(members);
                }
            }
            self.pending_events.borrow_mut().push_back(event);
        }
        self.bump_revision();
    }

    fn bump_revision(&self) {
        self.event_revision
            .set(self.event_revision.get().wrapping_add(1));
    }

    fn with_session<T>(
        &self,
        action: impl Fn(&mut AgentSession) -> Result<T, ProxyError>,
    ) -> Result<T, String> {
        let mut session_slot = self.session.borrow_mut();
        if let Some(session) = session_slot.as_mut() {
            match action(session) {
                Ok(value) => {
                    let buffered = session.drain_buffered_events();
                    drop(session_slot);
                    self.push_events(buffered);
                    return Ok(value);
                }
                Err(_) => {
                    session_slot.take();
                }
            }
        }
        let mut session = self.client.connect().map_err(|error| error.to_string())?;
        drop(session_slot);
        self.remember(&session);
        let result = action(&mut session);
        let buffered = session.drain_buffered_events();
        self.push_events(buffered);
        match result {
            Ok(value) => {
                *self.session.borrow_mut() = Some(session);
                Ok(value)
            }
            Err(error) => Err(error.to_string()),
        }
    }
}

impl GameProxyPort for NamedPipeGameProxyPort {
    fn status(&self) -> GameProxyStatus {
        self.status.borrow().clone()
    }

    fn refresh(&self) {
        NamedPipeGameProxyPort::refresh(self);
    }

    fn poll_events(&self, wait: Duration) {
        NamedPipeGameProxyPort::poll_events(self, wait);
    }

    fn active_uid(&self) -> Option<String> {
        self.active_uid.borrow().clone()
    }

    fn artifacts(&self) -> Result<Vec<Artifact>, String> {
        self.with_session(AgentSession::artifacts)
    }

    fn wear(&self, command: WearCommand) -> Result<WearReport, String> {
        self.with_session(|session| {
            let mut slots = Vec::with_capacity(command.slots.len());
            for slot in &command.slots {
                let agent_command = AgentWearCommand {
                    character_guid: command.character_guid,
                    slots: vec![super::protocol::WearSlotCommand {
                        slot: slot.slot,
                        artifact_guid: slot.artifact_guid,
                        fingerprint: slot.fingerprint.clone(),
                    }],
                };
                match session.wear(agent_command) {
                    Ok(result) => {
                        slots.extend(result.slots.into_iter().map(|result| WearSlotReport {
                            slot: result.slot,
                            status: wear_status(result.outcome),
                            detail: result.detail.unwrap_or_default(),
                        }));
                    }
                    Err(error) => {
                        slots.push(WearSlotReport {
                            slot: slot.slot,
                            status: WearSlotStatus::Failed,
                            detail: error.to_string(),
                        });
                    }
                }
            }
            Ok(WearReport { slots })
        })
    }

    fn equipment(&self, character_guid: u64) -> Result<Vec<EquippedSlot>, String> {
        self.with_session(|session| session.equipment(character_guid))
            .map(|equipment| {
                equipment
                    .artifacts
                    .into_iter()
                    .map(|artifact| EquippedSlot {
                        slot: artifact.slot,
                        artifact_guid: artifact.guid,
                    })
                    .collect()
            })
    }

    fn scene_id(&self) -> Option<u32> {
        *self.scene_id.borrow()
    }

    fn team(&self) -> Vec<u64> {
        self.team.borrow().clone()
    }

    fn drain_events(&self) -> Vec<AgentEvent> {
        self.pending_events.borrow_mut().drain(..).collect()
    }

    fn event_revision(&self) -> u64 {
        self.event_revision.get()
    }

    fn disconnect(&self) {
        self.reset_disconnected(GameProxyStatus::Disconnected);
    }
}

fn wear_status(outcome: super::protocol::WearOutcome) -> WearSlotStatus {
    match outcome {
        super::protocol::WearOutcome::Equipped => WearSlotStatus::Equipped,
        super::protocol::WearOutcome::Missing => WearSlotStatus::Missing,
        super::protocol::WearOutcome::FingerprintMismatch => WearSlotStatus::FingerprintMismatch,
        super::protocol::WearOutcome::Failed => WearSlotStatus::Failed,
    }
}

struct PipeIo {
    pipe: NamedPipeClient,
    next_id: u64,
    pending_events: VecDeque<AgentEvent>,
}

impl PipeIo {
    fn new(pipe: NamedPipeClient) -> Self {
        Self {
            pipe,
            next_id: 1,
            pending_events: VecDeque::new(),
        }
    }

    async fn handshake(&mut self, policy: &HandshakePolicy) -> Result<HelloInfo, ProxyError> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        write_envelope(&mut self.pipe, &Envelope::request(id, ProxyRequest::Hello)).await?;
        let (protocol, hello) = loop {
            let envelope = read_envelope(&mut self.pipe).await?;
            match envelope.message {
                Message::Event(event) => self.pending_events.push_back(event),
                Message::Response(ProxyResponse::Hello(hello)) if envelope.id == Some(id) => {
                    break (envelope.protocol, hello);
                }
                _ => {
                    return Err(ProxyError::UnexpectedMessage {
                        expected: "握手响应",
                    });
                }
            }
        };
        match policy.validate(&hello, &protocol) {
            HandshakeOutcome::Accepted(hello) => Ok(hello),
            HandshakeOutcome::Rejected(failure) => Err(ProxyError::Handshake(Box::new(failure))),
        }
    }

    async fn request(
        &mut self,
        request: ProxyRequest,
        protocol: &str,
    ) -> Result<ProxyResponse, ProxyError> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        write_envelope(&mut self.pipe, &Envelope::request(id, request)).await?;
        loop {
            let envelope = read_envelope(&mut self.pipe).await?;
            envelope.ensure_protocol(protocol)?;
            match envelope.message {
                Message::Response(response) if envelope.id == Some(id) => return Ok(response),
                Message::Event(event) => self.pending_events.push_back(event),
                _ => {
                    return Err(ProxyError::UnexpectedMessage {
                        expected: "代理响应",
                    });
                }
            }
        }
    }

    async fn next_event(&mut self, protocol: &str) -> Result<AgentEvent, ProxyError> {
        let envelope = read_envelope(&mut self.pipe).await?;
        envelope.ensure_protocol(protocol)?;
        match envelope.message {
            Message::Event(event) => Ok(event),
            _ => Err(ProxyError::UnexpectedMessage {
                expected: "代理事件",
            }),
        }
    }
}

/// Reads one framed envelope from an async pipe reader.
pub(super) async fn read_envelope<R>(reader: &mut R) -> Result<Envelope, ProxyError>
where
    R: AsyncRead + Unpin,
{
    let mut header = [0_u8; 4];
    reader
        .read_exact(&mut header)
        .await
        .map_err(|error| pipe_error(&error))?;
    let length = u32::from_le_bytes(header) as usize;
    if length == 0 {
        return Err(ProxyError::MalformedFrame("帧长度为零".to_owned()));
    }
    if length > MAX_FRAME_BYTES {
        return Err(ProxyError::FrameTooLarge {
            size: length,
            max: MAX_FRAME_BYTES,
        });
    }
    let mut payload = vec![0_u8; length];
    reader
        .read_exact(&mut payload)
        .await
        .map_err(|error| pipe_error(&error))?;
    decode_payload(&payload)
}

/// Writes one framed envelope to an async pipe writer.
pub(super) async fn write_envelope<W>(writer: &mut W, envelope: &Envelope) -> Result<(), ProxyError>
where
    W: AsyncWrite + Unpin,
{
    let frame = encode_frame(envelope)?;
    writer
        .write_all(&frame)
        .await
        .map_err(|error| pipe_error(&error))?;
    writer.flush().await.map_err(|error| pipe_error(&error))
}

fn pipe_error(error: &std::io::Error) -> ProxyError {
    if matches!(error.raw_os_error(), Some(109 | 232 | 233)) {
        return ProxyError::Disconnected;
    }
    match error.kind() {
        std::io::ErrorKind::UnexpectedEof
        | std::io::ErrorKind::BrokenPipe
        | std::io::ErrorKind::ConnectionAborted
        | std::io::ErrorKind::ConnectionReset => ProxyError::Disconnected,
        _ => ProxyError::Io(error.to_string()),
    }
}

#[cfg(test)]
mod tests;
