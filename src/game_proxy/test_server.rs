//! Repeatable local named-pipe test server for the private agent protocol.
//!
//! Every server binds a unique `\\.\pipe\` name, creates it with a DACL that
//! grants only the current user (and `LocalSystem`), accepts one connection, and
//! closes the pipe when the [`TestServer`] is dropped. The thread stops promptly
//! on drop so tests can rerun against the same pipe name.

use std::{
    io,
    mem::size_of,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use tokio::{
    io::AsyncWriteExt,
    net::windows::named_pipe::{NamedPipeServer, ServerOptions},
};
use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::{
            Authorization::{
                ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
            },
            PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
        },
    },
    core::PCWSTR,
};

use super::{
    AGENT_PROTOCOL_VERSION,
    pipe::{read_envelope, write_envelope},
    protocol::{
        AgentEvent, AgentStatus, Artifact, Character, CharacterEquipment, Envelope, HelloInfo,
        Message, ProxyError, ProxyRequest, ProxyResponse, WearResult,
    },
};

static NEXT_PIPE: AtomicU32 = AtomicU32::new(0);
const CLOSE_POLL: Duration = Duration::from_millis(20);
/// Keeps a rejected handshake pipe open long enough for the client to read it before EOF.
const HANDSHAKE_GRACE: Duration = Duration::from_millis(500);

/// Scripted behaviour of one test agent connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ServerBehavior {
    /// Answer the handshake and every request normally.
    Normal,
    /// Read the handshake but never answer.
    SilentHandshake,
    /// Finish the handshake but never answer requests.
    SilentRequest,
    /// Answer the handshake with a zero-length malformed frame.
    MalformedJsonHandshake,
    /// Announce an oversized frame and close.
    OversizedHandshake,
    /// Announce a frame and close before the payload is complete.
    TruncatedHandshake,
    /// Close immediately after the handshake response.
    DisconnectAfterHandshake,
}

/// Data and scripted behaviour served by one [`TestServer`].
#[derive(Clone, Debug)]
pub(super) struct TestAgent {
    pub(super) hello: HelloInfo,
    pub(super) status: AgentStatus,
    pub(super) characters: Vec<Character>,
    pub(super) artifacts: Vec<Artifact>,
    pub(super) equipment: CharacterEquipment,
    pub(super) wear: WearResult,
    pub(super) events: Vec<AgentEvent>,
    pub(super) behavior: ServerBehavior,
}

impl TestAgent {
    /// Builds a fully connected sample agent accepted by the default policy.
    pub(super) fn normal() -> Self {
        Self {
            hello: HelloInfo {
                agent_version: "0.1.0".into(),
                protocol_version: AGENT_PROTOCOL_VERSION.into(),
                game_build: "7.2.0".into(),
                uid: Some(800_000_000),
                uid_readable: true,
            },
            status: AgentStatus {
                uid: Some(800_000_000),
                uid_readable: true,
                scene_id: Some(10_001),
                team: vec![11, 12, 13, 14],
            },
            characters: vec![sample_character()],
            artifacts: vec![sample_artifact()],
            equipment: CharacterEquipment {
                character_guid: 11,
                artifacts: vec![super::protocol::EquippedArtifact {
                    slot: super::protocol::ArtifactSlot::Flower,
                    guid: 21,
                    fingerprint: "fp-21".into(),
                }],
            },
            wear: WearResult {
                character_guid: 11,
                slots: vec![super::protocol::WearSlotResult {
                    slot: super::protocol::ArtifactSlot::Flower,
                    outcome: super::protocol::WearOutcome::Equipped,
                    detail: None,
                }],
            },
            events: Vec::new(),
            behavior: ServerBehavior::Normal,
        }
    }
}

fn sample_character() -> Character {
    Character {
        guid: 11,
        config_id: 1000,
        name: "旅行者".into(),
        level: 90,
        constellation: 6,
        talents: super::protocol::TalentLevels {
            normal_attack: 10,
            elemental_skill: 10,
            elemental_burst: 10,
        },
    }
}

fn sample_artifact() -> Artifact {
    Artifact {
        guid: 21,
        config_id: 2000,
        set_id: 150,
        slot: super::protocol::ArtifactSlot::Flower,
        level: 20,
        rarity: 5,
        main_stat: "hp".into(),
        sub_stats: vec!["crit_rate".into(), "crit_damage".into()],
        equipped_by: None,
        locked: true,
        fingerprint: "fp-21".into(),
    }
}

/// One running local test server; dropping it stops the thread and pipe.
pub(super) struct TestServer {
    path: String,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl TestServer {
    /// Starts a server on a fresh unique local pipe name.
    pub(super) fn start(agent: TestAgent) -> Result<Self, String> {
        let serial = NEXT_PIPE.fetch_add(1, Ordering::Relaxed);
        let path = format!(r"\\.\pipe\genshin-go-test-{}-{serial}", std::process::id());
        Self::start_at(&path, agent)
    }

    /// Starts a server on one explicit local pipe path.
    pub(super) fn start_at(path: &str, agent: TestAgent) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let thread_path = path.to_owned();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("game-proxy-test-server".into())
            .spawn(move || {
                if let Err(error) = run(&thread_path, &agent, &thread_stop, &ready_tx) {
                    let _ = ready_tx.send(Err(error));
                }
            })
            .map_err(|error| format!("无法启动测试服务端线程：{error}"))?;
        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self {
                path: path.to_owned(),
                stop,
                thread: Some(thread),
            }),
            Ok(Err(error)) => {
                stop.store(true, Ordering::Relaxed);
                let _ = thread.join();
                Err(error)
            }
            Err(error) => {
                stop.store(true, Ordering::Relaxed);
                let _ = thread.join();
                Err(format!("测试服务端未就绪：{error}"))
            }
        }
    }

    /// Returns the local pipe path served by this instance.
    pub(super) fn path(&self) -> &str {
        &self.path
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    path: &str,
    agent: &TestAgent,
    stop: &Arc<AtomicBool>,
    ready: &SyncSender<Result<(), String>>,
) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
        .map_err(|error| format!("无法启动测试服务端运行时：{error}"))?;
    runtime.block_on(async {
        let mut server = create_restricted_pipe(path, true)?;
        ready
            .send(Ok(()))
            .map_err(|_| "测试服务端就绪信号丢失".to_owned())?;
        loop {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            match tokio::time::timeout(CLOSE_POLL, server.connect()).await {
                Ok(Ok(())) => {
                    let _ = handle(&mut server, agent, stop).await;
                    let _ = server.disconnect();
                }
                Ok(Err(error)) => return Err(format!("测试服务端接受连接失败：{error}")),
                Err(_) => {}
            }
        }
        Ok(())
    })
}

async fn handle(
    server: &mut NamedPipeServer,
    agent: &TestAgent,
    stop: &Arc<AtomicBool>,
) -> Result<(), ProxyError> {
    let Some(hello_request) = read_or_stop(server, stop).await? else {
        return Ok(());
    };
    if !matches!(hello_request.message, Message::Request(ProxyRequest::Hello)) {
        return Ok(());
    }
    let request_id = hello_request.id;
    match agent.behavior {
        ServerBehavior::SilentHandshake => {
            wait_for_stop(stop).await;
            return Ok(());
        }
        ServerBehavior::MalformedJsonHandshake => {
            write_raw(server, &3_u32.to_le_bytes(), b"{{{").await?;
            tokio::time::sleep(HANDSHAKE_GRACE).await;
            return Ok(());
        }
        ServerBehavior::OversizedHandshake => {
            write_raw(server, &u32::MAX.to_le_bytes(), &[]).await?;
            tokio::time::sleep(HANDSHAKE_GRACE).await;
            return Ok(());
        }
        ServerBehavior::TruncatedHandshake => {
            write_raw(server, &64_u32.to_le_bytes(), &[1, 2]).await?;
            return Ok(());
        }
        ServerBehavior::Normal
        | ServerBehavior::SilentRequest
        | ServerBehavior::DisconnectAfterHandshake => {}
    }

    let protocol = agent.hello.protocol_version.clone();
    write_envelope(
        server,
        &Envelope {
            protocol: protocol.clone(),
            id: request_id,
            message: Message::Response(ProxyResponse::Hello(agent.hello.clone())),
        },
    )
    .await?;
    if agent.behavior == ServerBehavior::DisconnectAfterHandshake {
        return Ok(());
    }
    for event in &agent.events {
        write_envelope(
            server,
            &Envelope {
                protocol: protocol.clone(),
                id: None,
                message: Message::Event(event.clone()),
            },
        )
        .await?;
    }
    if agent.behavior == ServerBehavior::SilentRequest {
        wait_for_stop(stop).await;
        return Ok(());
    }

    loop {
        let Some(envelope) = read_or_stop(server, stop).await? else {
            return Ok(());
        };
        let id = envelope.id;
        let Message::Request(request) = envelope.message else {
            return Ok(());
        };
        let response = match request {
            ProxyRequest::Hello => ProxyResponse::Hello(agent.hello.clone()),
            ProxyRequest::Status => ProxyResponse::Status(agent.status.clone()),
            ProxyRequest::ListCharacters => ProxyResponse::Characters(agent.characters.clone()),
            ProxyRequest::ListArtifacts => ProxyResponse::Artifacts(agent.artifacts.clone()),
            ProxyRequest::CurrentEquipment { .. } => {
                ProxyResponse::Equipment(agent.equipment.clone())
            }
            ProxyRequest::Wear(_) => ProxyResponse::Wear(agent.wear.clone()),
        };
        write_envelope(
            server,
            &Envelope {
                protocol: protocol.clone(),
                id,
                message: Message::Response(response),
            },
        )
        .await?;
    }
}

async fn read_or_stop(
    server: &mut NamedPipeServer,
    stop: &Arc<AtomicBool>,
) -> Result<Option<Envelope>, ProxyError> {
    tokio::select! {
        result = read_envelope(server) => result.map(Some),
        () = wait_for_stop(stop) => Ok(None),
    }
}

async fn wait_for_stop(stop: &Arc<AtomicBool>) {
    while !stop.load(Ordering::Relaxed) {
        tokio::time::sleep(CLOSE_POLL).await;
    }
}

async fn write_raw(
    server: &mut NamedPipeServer,
    header: &[u8],
    payload: &[u8],
) -> Result<(), ProxyError> {
    server
        .write_all(header)
        .await
        .map_err(|error| ProxyError::Io(error.to_string()))?;
    server
        .write_all(payload)
        .await
        .map_err(|error| ProxyError::Io(error.to_string()))?;
    server
        .flush()
        .await
        .map_err(|error| ProxyError::Io(error.to_string()))
}

#[expect(
    unsafe_code,
    reason = "Creates the local test pipe with a current-user-only DACL through Win32"
)]
fn create_restricted_pipe(path: &str, first_instance: bool) -> Result<NamedPipeServer, String> {
    let sddl: Vec<u16> = "D:P(A;;GA;;;OW)(A;;GA;;;SY)"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            SDDL_REVISION_1,
            &raw mut descriptor,
            None,
        )
    }
    .map_err(|error| format!("无法创建测试管道 ACL：{error}"))?;
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or_default(),
        lpSecurityDescriptor: descriptor.0,
        ..Default::default()
    };
    let mut options = ServerOptions::new();
    options
        .first_pipe_instance(first_instance)
        .reject_remote_clients(true);
    let created =
        unsafe { options.create_with_security_attributes_raw(path, (&raw mut attributes).cast()) };
    unsafe {
        LocalFree(Some(HLOCAL(descriptor.0)));
    }
    created.map_err(|error: io::Error| format!("无法创建测试管道：{error}"))
}
