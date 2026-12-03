//! Runs the elevated packet-capture helper in this executable.
//!
//! `pktmon` filters and ETW buffers need Administrator rights, but the launcher
//! UI must stay unelevated. `runas` starts the same executable with
//! `--internal-capture-launch`, which enters this module before any UI starts,
//! captures the game ports, and streams pcapng snapshots back over the
//! handshake channel. Decryption and parsing stay in the unelevated launcher.

use std::{
    fs,
    io::{ErrorKind, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, SystemTime},
};
use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::{
            Diagnostics::Etw::{
                CONTROLTRACE_HANDLE, ControlTraceW, EVENT_TRACE_CONTROL_FLUSH,
                EVENT_TRACE_PROPERTIES, WNODE_HEADER,
            },
            Threading::CREATE_NO_WINDOW,
        },
    },
    core::PCWSTR,
};

const CAPTURE_PORTS: [u16; 2] = [22101, 22102];
const SESSION_NAME: &str = "PktMon";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const POLL_INTERVAL: Duration = Duration::from_millis(250);
const PEER_POLL_TIMEOUT: Duration = Duration::from_millis(1);
const SNAPSHOT_EVERY_TICKS: u32 = 4;
const MAX_TOKEN: usize = 256;
const READY: u8 = 1;
const NOT_READY: u8 = 0;

/// Runs the elevated capture helper until the launcher closes the channel.
///
/// Returns the process exit code used by the hidden command-line entry.
pub(super) fn run(port: u16, token: &str) -> i32 {
    match run_inner(port, token) {
        Ok(()) => 0,
        Err(error) => {
            log::warn!("内置抓包辅助进程退出：{error}");
            1
        }
    }
}

fn run_inner(port: u16, token: &str) -> Result<(), String> {
    let root = std::env::temp_dir().join(format!("genshin-go-capture-{}", std::process::id()));
    fs::create_dir_all(&root).map_err(|error| format!("无法创建抓包临时目录：{error}"))?;
    let mut session = Session::new(root);
    let mut stream = connect(port, token)?;
    let paths = session.paths();
    begin_capture(&mut stream, &paths)?;
    session.started = true;
    stream
        .write_all(&[READY])
        .and_then(|()| stream.flush())
        .map_err(|error| format!("无法通知启动器抓包就绪：{error}"))?;
    relay(&mut stream, &paths, &mut session)
}

/// Connects to the launcher and validates the one-line handshake token.
fn connect(port: u16, token: &str) -> Result<TcpStream, String> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)
        .map_err(|error| format!("无法连接启动器：{error}"))?;
    stream
        .set_read_timeout(Some(CONNECT_TIMEOUT))
        .map_err(|error| format!("无法配置握手超时：{error}"))?;
    if read_token(&mut stream)?.as_deref() != Some(token) {
        return Err("内置抓包握手令牌不匹配".into());
    }
    stream
        .set_read_timeout(Some(PEER_POLL_TIMEOUT))
        .map_err(|error| format!("无法配置抓包通道轮询：{error}"))?;
    Ok(stream)
}

/// Reads one newline-terminated handshake token, tolerating a CRLF ending.
fn read_token(stream: &mut TcpStream) -> Result<Option<String>, String> {
    let mut token = Vec::new();
    let mut byte = [0_u8; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) => return Ok(None),
            Ok(_) if byte[0] == b'\n' => break,
            Ok(_) if byte[0] != b'\r' => {
                token.push(byte[0]);
                if token.len() > MAX_TOKEN {
                    return Ok(None);
                }
            }
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(format!("读取握手令牌失败：{error}")),
        }
    }
    String::from_utf8(token)
        .map(Some)
        .map_err(|error| format!("握手令牌不是有效文本：{error}"))
}

struct CapturePaths {
    etl: PathBuf,
    snapshot: PathBuf,
    pcap: PathBuf,
}

/// Owns the helper-wide resources that must be released on every exit path.
struct Session {
    root: PathBuf,
    started: bool,
    delivered: bool,
}

impl Session {
    fn new(root: PathBuf) -> Self {
        Self {
            root,
            started: false,
            delivered: false,
        }
    }

    fn paths(&self) -> CapturePaths {
        CapturePaths {
            etl: self.root.join("capture.etl"),
            snapshot: self.root.join("snapshot.etl"),
            pcap: self.root.join("capture.pcapng"),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.started {
            let _ = pktmon(&["stop"]);
            let _ = pktmon(&["filter", "remove"]);
        }
        // Keep the raw ETL when a capture ran but never delivered a snapshot so
        // the failed run can still be inspected; otherwise clean up entirely.
        if self.delivered || !self.started {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

/// Stops stale filters, captures the game ports, and tells the launcher success.
fn begin_capture(stream: &mut TcpStream, paths: &CapturePaths) -> Result<(), String> {
    // pktmon filters are system-wide; this helper owns them for its lifetime.
    let _ = pktmon(&["stop"]);
    let _ = pktmon(&["filter", "remove"]);
    for port in CAPTURE_PORTS {
        let name = format!("GenshinGo-{port}");
        let number = port.to_string();
        if !pktmon(&["filter", "add", &name, "-t", "UDP", "-p", &number]) {
            let _ = pktmon(&["filter", "remove"]);
            let _ = stream.write_all(&[NOT_READY]);
            return Err("无法添加 pktmon 游戏端口过滤规则".into());
        }
    }
    let etl = paths.etl.to_string_lossy();
    let started = pktmon(&[
        "start",
        "--capture",
        "--comp",
        "nics",
        "--pkt-size",
        "0",
        "--file-name",
        &etl,
    ]);
    if !started {
        let _ = pktmon(&["filter", "remove"]);
        let _ = stream.write_all(&[NOT_READY]);
        return Err("pktmon 无法开始捕获".into());
    }
    Ok(())
}

/// Streams a fresh pcapng snapshot roughly once per second until disconnect.
fn relay(
    stream: &mut TcpStream,
    paths: &CapturePaths,
    session: &mut Session,
) -> Result<(), String> {
    let mut last_source = None;
    let mut last_length = None;
    let mut tick = 0_u32;
    loop {
        if peer_closed(stream) {
            return Ok(());
        }
        thread::sleep(POLL_INTERVAL);
        tick = tick.wrapping_add(1);
        if tick % SNAPSHOT_EVERY_TICKS != 0 {
            continue;
        }
        let Some(bytes) = snapshot(paths, &mut last_source, &mut last_length) else {
            continue;
        };
        session.delivered = true;
        write_snapshot(stream, &bytes)?;
    }
}

/// Converts the flushed ETL into pcapng and returns only genuinely new bytes.
fn snapshot(
    paths: &CapturePaths,
    last_source: &mut Option<(u64, SystemTime)>,
    last_length: &mut Option<usize>,
) -> Option<Vec<u8>> {
    if fs::metadata(&paths.etl).ok()?.len() == 0 {
        return None;
    }
    // pktmon uses 16 MB per-processor buffers and no flush timer, so a live ETL
    // stays empty for a long time without forcing ETW to write its buffers.
    flush_or_warn();
    let source = fs::metadata(&paths.etl).ok()?;
    if source.len() == 0 {
        return None;
    }
    let stamp = (source.len(), source.modified().ok()?);
    if last_source.as_ref() == Some(&stamp) {
        return None;
    }
    fs::copy(&paths.etl, &paths.snapshot).ok()?;
    let _ = fs::remove_file(&paths.pcap);
    let input = paths.snapshot.to_string_lossy();
    let output = paths.pcap.to_string_lossy();
    if !pktmon(&["etl2pcap", &input, "-o", &output]) || !paths.pcap.is_file() {
        return None;
    }
    let bytes = fs::read(&paths.pcap).ok()?;
    *last_source = Some(stamp);
    if bytes.is_empty() || *last_length == Some(bytes.len()) {
        return None;
    }
    *last_length = Some(bytes.len());
    Some(bytes)
}

fn write_snapshot(stream: &mut TcpStream, bytes: &[u8]) -> Result<(), String> {
    let length =
        u32::try_from(bytes.len()).map_err(|_| "抓包快照超出 4 GiB，无法回传".to_owned())?;
    let channel_error = |error| format!("回传抓包快照失败：{error}");
    stream
        .write_all(&length.to_be_bytes())
        .map_err(channel_error)?;
    stream.write_all(bytes).map_err(channel_error)?;
    stream.flush().map_err(channel_error)
}

/// Detects a closed launcher without consuming anything from the channel.
fn peer_closed(stream: &TcpStream) -> bool {
    let mut byte = [0_u8; 1];
    match stream.peek(&mut byte) {
        Ok(0) => true,
        Ok(_) => false,
        Err(error) => !matches!(
            error.kind(),
            ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
        ),
    }
}

fn system32() -> Option<PathBuf> {
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .map(|root| root.join("System32"))
}

fn pktmon(arguments: &[&str]) -> bool {
    let Some(executable) = system32().map(|directory| directory.join("pktmon.exe")) else {
        return false;
    };
    Command::new(executable)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .status()
        .is_ok_and(|status| status.success())
}

/// Flushes the live ETW buffers, warning once if the session cannot be found.
fn flush_or_warn() {
    static WARNED: AtomicBool = AtomicBool::new(false);
    if !flush_etw() && !WARNED.swap(true, Ordering::Relaxed) {
        log::warn!("内置抓包无法刷新 pktmon 的 ETW 缓冲区，实时抓包可能延迟");
    }
}

/// Forces the `pktmon` ETW session to write its buffers to disk.
///
/// `ControlTraceW` needs the logger name copied after the property block in
/// the same allocation, because `LoggerNameOffset` points into that block.
#[expect(
    unsafe_code,
    reason = "Writes the ETW property block and calls ControlTraceW"
)]
fn flush_etw() -> bool {
    let name: Vec<u16> = SESSION_NAME.encode_utf16().chain(Some(0)).collect();
    let header_size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>();
    let name_bytes = std::mem::size_of_val(name.as_slice());
    let total = (header_size + name_bytes).next_multiple_of(std::mem::size_of::<u64>());
    let mut buffer = vec![0_u64; total / std::mem::size_of::<u64>()];
    let properties = EVENT_TRACE_PROPERTIES {
        Wnode: WNODE_HEADER {
            BufferSize: u32::try_from(total).unwrap_or(u32::MAX),
            ..Default::default()
        },
        LoggerNameOffset: u32::try_from(header_size).unwrap_or_default(),
        ..Default::default()
    };
    unsafe {
        let block = buffer.as_mut_ptr().cast::<u8>();
        std::ptr::write(block.cast::<EVENT_TRACE_PROPERTIES>(), properties);
        std::ptr::copy_nonoverlapping(
            name.as_ptr().cast::<u8>(),
            block.add(header_size),
            name_bytes,
        );
        ControlTraceW(
            CONTROLTRACE_HANDLE::default(),
            PCWSTR(name.as_ptr()),
            block.cast::<EVENT_TRACE_PROPERTIES>(),
            EVENT_TRACE_CONTROL_FLUSH,
        ) == ERROR_SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn snapshots_are_length_prefixed() -> Result<(), Box<dyn std::error::Error>> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = listener.local_addr()?;
        let reader = std::thread::spawn(move || -> Result<Vec<u8>, std::io::Error> {
            let (mut stream, _) = listener.accept()?;
            let mut header = [0_u8; 4];
            stream.read_exact(&mut header)?;
            let mut body = vec![0_u8; u32::from_be_bytes(header) as usize];
            stream.read_exact(&mut body)?;
            Ok(body)
        });
        let mut stream = TcpStream::connect(address)?;
        write_snapshot(&mut stream, b"pcapng").map_err(std::io::Error::other)?;
        let body = match reader.join() {
            Ok(body) => body?,
            Err(_) => return Err("读取抓包帧的测试线程失败".into()),
        };
        assert_eq!(body, b"pcapng");
        Ok(())
    }

    #[test]
    fn handshake_token_accepts_crlf() -> Result<(), Box<dyn std::error::Error>> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = listener.local_addr()?;
        let writer = std::thread::spawn(move || -> Result<(), std::io::Error> {
            let (mut stream, _) = listener.accept()?;
            stream.write_all(b"fixture-token\r\n")?;
            stream.flush()
        });
        let mut stream = TcpStream::connect(address)?;
        assert_eq!(
            read_token(&mut stream).map_err(std::io::Error::other)?,
            Some("fixture-token".into())
        );
        match writer.join() {
            Ok(result) => result?,
            Err(_) => return Err("写入握手令牌的测试线程失败".into()),
        }
        Ok(())
    }
}
