//! Local named-pipe server served by the injected first-party agent.
//!
//! The launcher is always the client and the agent is the pipe server. The
//! pipe is created with a DACL that grants only the current user and
//! `LocalSystem`, rejects remote clients, and never opens TCP or HTTP
//! endpoints.

use std::{
    collections::VecDeque,
    io,
    mem::size_of,
    sync::Arc,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use genshin_go_proxy_protocol::{
    AGENT_PROTOCOL_VERSION, AgentEvent, AgentStatus, CharacterEquipment, DEFAULT_PIPE_PATH,
    Envelope, FrameDecoder, HelloInfo, Message, ProxyError, ProxyRequest, ProxyResponse,
    encode_frame, validate_local_pipe_path,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::windows::named_pipe::{NamedPipeServer, ServerOptions},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree},
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                SDDL_REVISION_1,
            },
            GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
            TOKEN_USER, TokenUser,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    },
    core::{PCWSTR, PWSTR},
};

use crate::source::{GameSource, Snapshot, SourceError, open};

/// How often the agent checks for scene, team, and UID changes while idle.
const EVENT_POLL: Duration = Duration::from_millis(750);

/// Deadline for the launcher to send its handshake request.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// Set when the game process is unloading the agent DLL.
static SHUTDOWN: AtomicBool = AtomicBool::new(false);

/// Stops accepting requests when the game process unloads the agent.
pub(crate) fn request_shutdown() {
    SHUTDOWN.store(true, Ordering::SeqCst);
}

fn shutdown_requested() -> bool {
    SHUTDOWN.load(Ordering::SeqCst)
}

/// Starts the agent runtime on the configured local pipe.
pub(crate) fn run() -> Result<(), ProxyError> {
    let path = match std::env::var(crate::source::PIPE_ENV) {
        Ok(value) if !value.trim().is_empty() => validate_local_pipe_path(&value)?,
        _ => DEFAULT_PIPE_PATH.to_owned(),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
        .map_err(|error| ProxyError::Io(format!("无法启动游戏内代理运行时：{error}")))?;
    let source = Arc::from(open());
    runtime.block_on(serve(path, source))
}

/// Serves one pipe path until the process unloads the agent.
pub(crate) async fn serve(path: String, source: Arc<dyn GameSource>) -> Result<(), ProxyError> {
    while !shutdown_requested() {
        let mut server = create_restricted_pipe(&path, false)?;
        server
            .connect()
            .await
            .map_err(|error| ProxyError::Io(error.to_string()))?;
        let _ = handle_client(&mut server, source.as_ref()).await;
        let _ = server.disconnect();
    }
    Ok(())
}

async fn handle_client(
    server: &mut NamedPipeServer,
    source: &dyn GameSource,
) -> Result<(), ProxyError> {
    let mut decoder = FrameDecoder::new();
    let mut pending = VecDeque::new();
    let hello_request = tokio::time::timeout(
        HANDSHAKE_TIMEOUT,
        next_envelope(server, &mut decoder, &mut pending),
    )
    .await
    .map_err(|_| ProxyError::Timeout)??;
    let hello_id = hello_request.id.ok_or(ProxyError::UnexpectedMessage {
        expected: "握手请求",
    })?;
    if !matches!(hello_request.message, Message::Request(ProxyRequest::Hello)) {
        return Err(ProxyError::UnexpectedMessage {
            expected: "握手请求",
        });
    }

    let mut last = source.snapshot().ok();
    write_envelope(
        server,
        &Envelope::response(hello_id, ProxyResponse::Hello(hello(source, last.as_ref()))),
    )
    .await?;

    while !shutdown_requested() {
        match tokio::time::timeout(
            EVENT_POLL,
            next_envelope(server, &mut decoder, &mut pending),
        )
        .await
        {
            Ok(Ok(envelope)) => {
                let Some(id) = envelope.id else {
                    continue;
                };
                let Message::Request(request) = envelope.message else {
                    continue;
                };
                let fresh = match request {
                    ProxyRequest::Wear(_) => None,
                    _ => source.snapshot().ok(),
                };
                let response = respond(source, fresh.as_ref().or(last.as_ref()), request);
                write_envelope(server, &Envelope::response(id, response)).await?;
            }
            Ok(Err(error)) => return Err(error),
            Err(_) => {
                if shutdown_requested() {
                    break;
                }
                if let Ok(snapshot) = source.snapshot() {
                    if let Some(previous) = &last {
                        write_events(server, previous, &snapshot).await?;
                    } else if let Some(uid) = snapshot.uid {
                        write_envelope(server, &Envelope::event(AgentEvent::UidReadable { uid }))
                            .await?;
                    }
                    last = Some(snapshot);
                }
            }
        }
    }
    Ok(())
}

fn hello(source: &dyn GameSource, snapshot: Option<&Snapshot>) -> HelloInfo {
    let uid = snapshot.and_then(|snapshot| snapshot.uid);
    HelloInfo {
        agent_version: env!("CARGO_PKG_VERSION").to_owned(),
        protocol_version: AGENT_PROTOCOL_VERSION.to_owned(),
        game_build: source.game_build(),
        uid,
        uid_readable: uid.is_some(),
    }
}

fn respond(
    source: &dyn GameSource,
    snapshot: Option<&Snapshot>,
    request: ProxyRequest,
) -> ProxyResponse {
    match request {
        ProxyRequest::Hello => ProxyResponse::Hello(hello(source, snapshot)),
        ProxyRequest::Status => {
            ProxyResponse::Status(snapshot.map_or_else(unavailable_status, Snapshot::status))
        }
        ProxyRequest::ListCharacters => ProxyResponse::Characters(
            snapshot.map_or_else(Vec::new, |snapshot| snapshot.characters.clone()),
        ),
        ProxyRequest::ListArtifacts => ProxyResponse::Artifacts(
            snapshot.map_or_else(Vec::new, |snapshot| snapshot.artifacts.clone()),
        ),
        ProxyRequest::CurrentEquipment { character_guid } => {
            ProxyResponse::Equipment(snapshot.map_or_else(
                || CharacterEquipment {
                    character_guid,
                    artifacts: Vec::new(),
                },
                |snapshot| snapshot.equipment_for(character_guid),
            ))
        }
        ProxyRequest::Wear(command) => ProxyResponse::Wear(source.wear(&command)),
    }
}

fn unavailable_status() -> AgentStatus {
    AgentStatus {
        uid: None,
        uid_readable: false,
        scene_id: None,
        team: Vec::new(),
    }
}

async fn write_events(
    server: &mut NamedPipeServer,
    previous: &Snapshot,
    next: &Snapshot,
) -> Result<(), ProxyError> {
    for event in detect_events(previous, next) {
        write_envelope(server, &Envelope::event(event)).await?;
    }
    Ok(())
}

/// Returns the events implied by one snapshot transition.
pub(crate) fn detect_events(previous: &Snapshot, next: &Snapshot) -> Vec<AgentEvent> {
    let mut events = Vec::new();
    if let (Some(uid), true) = (next.uid, previous.uid != next.uid) {
        events.push(AgentEvent::UidReadable { uid });
    }
    if let (Some(scene_id), true) = (next.scene_id, previous.scene_id != next.scene_id) {
        events.push(AgentEvent::SceneChanged { scene_id });
    }
    if previous.team != next.team {
        events.push(AgentEvent::TeamChanged {
            members: next.team.clone(),
        });
    }
    events
}

async fn next_envelope<R>(
    reader: &mut R,
    decoder: &mut FrameDecoder,
    pending: &mut VecDeque<Envelope>,
) -> Result<Envelope, ProxyError>
where
    R: AsyncRead + Unpin,
{
    loop {
        if let Some(envelope) = pending.pop_front() {
            return Ok(envelope);
        }
        pending.extend(decoder.feed(&[])?);
        if !pending.is_empty() {
            continue;
        }
        let mut buffer = [0_u8; 4096];
        let read = reader
            .read(&mut buffer)
            .await
            .map_err(|error| pipe_error(&error))?;
        if read == 0 {
            return Err(ProxyError::Disconnected);
        }
        pending.extend(decoder.feed(&buffer[..read])?);
    }
}

async fn write_envelope<W>(writer: &mut W, envelope: &Envelope) -> Result<(), ProxyError>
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

fn pipe_error(error: &io::Error) -> ProxyError {
    if matches!(error.raw_os_error(), Some(109 | 232 | 233)) {
        return ProxyError::Disconnected;
    }
    match error.kind() {
        io::ErrorKind::UnexpectedEof
        | io::ErrorKind::BrokenPipe
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::ConnectionReset => ProxyError::Disconnected,
        _ => ProxyError::Io(error.to_string()),
    }
}

/// Returns the current process user SID in SDDL form.
///
/// The elevated game token's owner is often `BUILTIN\Administrators`; using
/// `OW` in the pipe DACL would then grant the owner SID, not the filtered
/// medium-integrity launcher. Granting the explicit user SID keeps the pipe
/// current-user-only and still lets the launcher connect.
fn current_user_sid() -> Result<String, String> {
    let mut token = HANDLE::default();
    #[expect(
        unsafe_code,
        reason = "Opens the current process token to resolve the pipe DACL user SID"
    )]
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token)
            .map_err(|error| format!("无法打开当前进程令牌：{error}"))?;
    }
    let mut needed = 0_u32;
    #[expect(
        unsafe_code,
        reason = "Queries the required size of the current token user record"
    )]
    unsafe {
        let _ = GetTokenInformation(token, TokenUser, None, 0, &raw mut needed);
    }
    if needed == 0 {
        #[expect(unsafe_code, reason = "Closes the process token handle")]
        unsafe {
            let _ = CloseHandle(token);
        }
        return Err("当前令牌用户记录长度为 0".to_owned());
    }
    let words = usize::try_from(needed).unwrap_or(0).div_ceil(8);
    let mut buffer = vec![0_u64; words.max(1)];
    #[expect(unsafe_code, reason = "Reads the current process token user record")]
    let query = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            needed,
            &raw mut needed,
        )
    };
    #[expect(unsafe_code, reason = "Closes the process token handle")]
    unsafe {
        let _ = CloseHandle(token);
    }
    query.map_err(|error| format!("无法读取当前令牌用户：{error}"))?;
    // SAFETY: the buffer is 8-byte aligned and TOKEN_USER is the leading record.
    #[expect(
        unsafe_code,
        reason = "Reads the TOKEN_USER header from the token buffer"
    )]
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    let mut sid_string = PWSTR::null();
    #[expect(unsafe_code, reason = "Converts the token user SID to its SDDL string")]
    unsafe {
        ConvertSidToStringSidW(user.User.Sid, &raw mut sid_string)
            .map_err(|error| format!("无法转换用户 SID：{error}"))?;
    }
    #[expect(unsafe_code, reason = "Reads the SID string allocated by Windows")]
    let value = unsafe { sid_string.to_string().unwrap_or_default() };
    #[expect(unsafe_code, reason = "Frees the SID string allocated by Windows")]
    unsafe {
        let _ = LocalFree(Some(HLOCAL(sid_string.as_ptr().cast())));
    }
    if value.is_empty() {
        return Err("用户 SID 为空".to_owned());
    }
    Ok(value)
}

fn create_restricted_pipe(path: &str, first_instance: bool) -> Result<NamedPipeServer, ProxyError> {
    // The game is launched elevated so the agent runs at high integrity, while
    // the launcher UI stays at medium integrity. The elevated token's owner is
    // usually BUILTIN\Administrators, so an `OW` ACE alone denies the filtered
    // medium token. Grant the explicit current-user SID, keep LocalSystem, and
    // mark the pipe medium with no-write-up so the same user can connect from
    // either integrity level.
    let user_sid = current_user_sid().unwrap_or_else(|_| "OW".to_owned());
    let sddl_text = format!("D:P(A;;GA;;;{user_sid})(A;;GA;;;SY)S:(ML;;NW;;;ME)");
    let sddl: Vec<u16> = sddl_text.encode_utf16().chain(std::iter::once(0)).collect();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    #[expect(
        unsafe_code,
        reason = "Creates a current-user-only DACL from an SDDL string through Win32"
    )]
    let created = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            SDDL_REVISION_1,
            &raw mut descriptor,
            None,
        )
    };
    created.map_err(|error| ProxyError::Io(format!("无法创建代理管道 ACL：{error}")))?;
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or_default(),
        lpSecurityDescriptor: descriptor.0,
        ..Default::default()
    };
    let mut options = ServerOptions::new();
    options
        .first_pipe_instance(first_instance)
        .reject_remote_clients(true);
    #[expect(
        unsafe_code,
        reason = "Passes the live security descriptor to the Windows named-pipe API"
    )]
    let pipe =
        unsafe { options.create_with_security_attributes_raw(path, (&raw mut attributes).cast()) };
    #[expect(
        unsafe_code,
        reason = "Frees the security descriptor allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW"
    )]
    unsafe {
        LocalFree(Some(HLOCAL(descriptor.0)));
    }
    pipe.map_err(|error| ProxyError::Io(format!("无法创建代理管道：{error}")))
}

impl From<SourceError> for ProxyError {
    fn from(error: SourceError) -> Self {
        Self::Io(error.to_string())
    }
}
