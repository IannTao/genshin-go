//! Starts the elevated helper that captures game ports and relays raw packets.
//!
//! The helper only runs `pktmon` and sends pcap snapshots back over the shared
//! handshake channel. Decryption, protocol matching, aggregation, and export all
//! stay in the non-elevated main process.

use super::{
    elevation::{AcceptError, Handshake},
    process::elevate_capture_helper,
};
use crate::{
    capture::pcap,
    launcher::{CaptureSession, CapturedFrame},
};
use std::{
    collections::{HashMap, VecDeque},
    rc::Rc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpStream, tcp::OwnedReadHalf},
    sync::Mutex,
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READY_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_SNAPSHOT: usize = 32 * 1024 * 1024;
const CHANNEL_PREFIX: &str = "内置抓包握手通道失败：";

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct PacketKey {
    interface_id: u32,
    timestamp: u64,
    length: u32,
    digest: [u8; 16],
}

fn packet_key(packet: &pcap::Packet) -> PacketKey {
    PacketKey {
        interface_id: packet.interface_id,
        timestamp: packet.timestamp,
        length: u32::try_from(packet.frame.len()).unwrap_or(u32::MAX),
        digest: md5::compute(&packet.frame).0,
    }
}

struct RelayState {
    stream: Option<BufReader<OwnedReadHalf>>,
    yielded: HashMap<PacketKey, usize>,
    pending: VecDeque<Vec<u8>>,
}

struct Relay(Mutex<RelayState>);

pub(super) async fn start() -> Result<CaptureSession, String> {
    let handshake = Handshake::bind(CHANNEL_PREFIX).await?;
    let (stream, token) = handshake
        .accept(
            "builtin-capture-elevation",
            |port, token| elevate_capture_helper(port, &token),
            Some(CONNECT_TIMEOUT),
        )
        .await
        .map_err(accept_error)?;
    open_stream(stream, &token).await
}

async fn open_stream(mut stream: TcpStream, token: &str) -> Result<CaptureSession, String> {
    let channel_error = |error: std::io::Error| format!("{CHANNEL_PREFIX}{error}");
    stream
        .write_all(format!("{token}\n").as_bytes())
        .await
        .map_err(channel_error)?;
    stream.flush().await.map_err(channel_error)?;

    let mut ready = [0_u8; 1];
    match tokio::time::timeout(READY_TIMEOUT, stream.read_exact(&mut ready)).await {
        Err(_) => Err("等待内置抓包监听就绪超时".into()),
        Ok(Err(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
            Err("内置抓包辅助进程在监听就绪前退出".into())
        }
        Ok(Err(error)) => Err(channel_error(error)),
        Ok(Ok(_)) if ready[0] == 1 => Ok(session(stream)),
        Ok(Ok(_)) => Err("内置抓包监听未能启动，请检查管理员权限与 pktmon 可用性".into()),
    }
}

fn accept_error(error: AcceptError) -> String {
    match error {
        AcceptError::Channel(error) => format!("{CHANNEL_PREFIX}{error}"),
        AcceptError::Spawn(error) => format!("无法发起内置抓包权限请求：{error}"),
        AcceptError::Thread => "无法完成内置抓包权限请求".into(),
        AcceptError::Launch(error) => error,
        AcceptError::Timeout => "等待内置抓包辅助进程连接超时".into(),
        AcceptError::EarlyExit => "内置抓包辅助进程在连接前退出".into(),
    }
}

fn session(stream: TcpStream) -> CaptureSession {
    let (read, write) = stream.into_split();
    let relay = Rc::new(Relay(Mutex::new(RelayState {
        stream: Some(BufReader::new(read)),
        yielded: HashMap::new(),
        pending: VecDeque::new(),
    })));
    let next = relay.clone();
    CaptureSession::new(
        move || {
            let relay = next.clone();
            Box::pin(async move { read_frame(&relay).await })
        },
        move || {
            let _ = write.try_write(&[0]);
            if let Ok(mut state) = relay.0.try_lock() {
                state.stream = None;
            }
        },
    )
}

async fn read_frame(relay: &Relay) -> Result<Option<CapturedFrame>, String> {
    let mut state = relay.0.lock().await;
    loop {
        if let Some(frame) = state.pending.pop_front() {
            return Ok(Some(CapturedFrame::new(frame)));
        }
        let Some(stream) = state.stream.as_mut() else {
            return Ok(None);
        };
        let snapshot = read_snapshot(stream).await?;
        let mut packets = pcap::packets(&snapshot)?;
        // pktmon flushes per-CPU buffers, so one snapshot can list a response
        // before its request; the handshake decoder requires capture order.
        packets.sort_by_key(|packet| packet.timestamp);
        let mut seen: HashMap<PacketKey, usize> = HashMap::new();
        for packet in packets {
            let key = packet_key(&packet);
            let count = seen.entry(key).or_insert(0);
            *count += 1;
            let already = state.yielded.entry(key).or_insert(0);
            if *count > *already {
                *already = *count;
                state.pending.push_back(packet.frame);
            }
        }
    }
}

async fn read_snapshot(stream: &mut BufReader<OwnedReadHalf>) -> Result<Vec<u8>, String> {
    let mut header = [0_u8; 4];
    match stream.read_exact(&mut header).await {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
            return Err("内置抓包辅助进程已退出".into());
        }
        Err(error) => return Err(format!("读取内置抓包数据失败：{error}")),
    }
    let length = usize::try_from(u32::from_be_bytes(header)).unwrap_or(usize::MAX);
    if length == 0 || length > MAX_SNAPSHOT {
        return Err("内置抓包辅助进程回传了无效的数据长度".into());
    }
    let mut snapshot = vec![0_u8; length];
    stream.read_exact(&mut snapshot).await.map_err(|error| {
        if error.kind() == std::io::ErrorKind::UnexpectedEof {
            "内置抓包辅助进程已退出".to_owned()
        } else {
            format!("读取内置抓包数据失败：{error}")
        }
    })?;
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    #[tokio::test]
    async fn reports_a_helper_that_exits_before_ready() {
        let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await else {
            panic!("listener bind failed");
        };
        let Ok(address) = listener.local_addr() else {
            panic!("listener address missing");
        };
        let server = tokio::spawn(async move {
            let Ok((mut stream, _)) = listener.accept().await else {
                return Ok::<bool, std::io::Error>(false);
            };
            let mut reader = BufReader::new(&mut stream);
            let mut token = String::new();
            reader.read_line(&mut token).await?;
            Ok(true)
        });
        let Ok(client) = TcpStream::connect(address).await else {
            panic!("client connect failed");
        };
        let Err(error) = open_stream(client, "fixture-token").await else {
            panic!("missing helper was accepted");
        };
        assert_eq!(error, "内置抓包辅助进程在监听就绪前退出");
        assert!(matches!(server.await, Ok(Ok(true))));
    }

    #[tokio::test]
    async fn reports_a_helper_that_refuses_to_start() {
        let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await else {
            panic!("listener bind failed");
        };
        let Ok(address) = listener.local_addr() else {
            panic!("listener address missing");
        };
        let server = tokio::spawn(async move {
            let Ok((mut stream, _)) = listener.accept().await else {
                return Ok::<bool, std::io::Error>(false);
            };
            let mut reader = BufReader::new(&mut stream);
            let mut token = String::new();
            reader.read_line(&mut token).await?;
            drop(reader);
            stream.write_all(&[0]).await?;
            Ok(true)
        });
        let Ok(client) = TcpStream::connect(address).await else {
            panic!("client connect failed");
        };
        let Err(error) = open_stream(client, "fixture-token").await else {
            panic!("failed pktmon start was accepted");
        };
        assert!(error.contains("内置抓包监听未能启动"));
        assert!(matches!(server.await, Ok(Ok(true))));
    }

    #[tokio::test]
    async fn relays_frames_after_ready_and_reports_the_helper_exit() {
        let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await else {
            panic!("listener bind failed");
        };
        let Ok(address) = listener.local_addr() else {
            panic!("listener address missing");
        };
        let body = pcap::test_snapshot(&[b"first", b"second"]);
        let server = tokio::spawn(async move {
            let Ok((mut stream, _)) = listener.accept().await else {
                return Ok::<bool, std::io::Error>(false);
            };
            let mut reader = BufReader::new(&mut stream);
            let mut token = String::new();
            reader.read_line(&mut token).await?;
            drop(reader);
            stream.write_all(&[1]).await?;
            stream
                .write_all(&u32::try_from(body.len()).unwrap_or(u32::MAX).to_be_bytes())
                .await?;
            stream.write_all(&body).await?;
            Ok(true)
        });
        let Ok(client) = TcpStream::connect(address).await else {
            panic!("client connect failed");
        };
        let Ok(session) = open_stream(client, "fixture-token").await else {
            panic!("ready helper was rejected");
        };
        let Ok(Some(first)) = session.next_frame().await else {
            panic!("first relayed frame missing");
        };
        assert_eq!(first.bytes(), b"first");
        let Ok(Some(second)) = session.next_frame().await else {
            panic!("second relayed frame missing");
        };
        assert_eq!(second.bytes(), b"second");
        let Err(error) = session.next_frame().await else {
            panic!("helper exit was hidden");
        };
        assert_eq!(error, "内置抓包辅助进程已退出");
        assert!(matches!(server.await, Ok(Ok(true))));
    }

    async fn write_snapshot(stream: &mut TcpStream, body: &[u8]) -> std::io::Result<()> {
        stream
            .write_all(&u32::try_from(body.len()).unwrap_or(u32::MAX).to_be_bytes())
            .await?;
        stream.write_all(body).await
    }

    #[tokio::test]
    async fn relays_pcapng_snapshots_including_empty_and_out_of_order_flushes() {
        let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await else {
            panic!("listener bind failed");
        };
        let Ok(address) = listener.local_addr() else {
            panic!("listener address missing");
        };
        let snapshots = vec![
            pcap::test_pcapng_snapshot(&[]),
            pcap::test_pcapng_snapshot(&[(10, b"first"), (30, b"third")]),
            pcap::test_pcapng_snapshot(&[
                (10, b"first"),
                (20, b"second"),
                (30, b"third"),
                (40, b"fourth"),
            ]),
        ];
        let server = tokio::spawn(async move {
            let Ok((mut stream, _)) = listener.accept().await else {
                return Ok::<bool, std::io::Error>(false);
            };
            let mut reader = BufReader::new(&mut stream);
            let mut token = String::new();
            reader.read_line(&mut token).await?;
            drop(reader);
            stream.write_all(&[1]).await?;
            for snapshot in snapshots {
                write_snapshot(&mut stream, &snapshot).await?;
            }
            Ok(true)
        });
        let Ok(client) = TcpStream::connect(address).await else {
            panic!("client connect failed");
        };
        let Ok(session) = open_stream(client, "fixture-token").await else {
            panic!("ready helper was rejected");
        };
        for expected in [b"first".as_slice(), b"third", b"second", b"fourth"] {
            let Ok(Some(frame)) = session.next_frame().await else {
                panic!("relayed pcapng frame missing");
            };
            assert_eq!(frame.bytes(), expected);
        }
        assert!(matches!(server.await, Ok(Ok(true))));
    }

    #[tokio::test]
    async fn dropping_the_session_signals_the_helper_to_stop() {
        let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await else {
            panic!("listener bind failed");
        };
        let Ok(address) = listener.local_addr() else {
            panic!("listener address missing");
        };
        let server = tokio::spawn(async move {
            let Ok((mut stream, _)) = listener.accept().await else {
                return Ok::<_, std::io::Error>((0, 0));
            };
            let mut reader = BufReader::new(&mut stream);
            let mut token = String::new();
            reader.read_line(&mut token).await?;
            drop(reader);
            stream.write_all(&[1]).await?;
            let mut byte = [0_u8; 1];
            let read = stream.read(&mut byte).await?;
            Ok((read, byte[0]))
        });
        let Ok(client) = TcpStream::connect(address).await else {
            panic!("client connect failed");
        };
        let Ok(session) = open_stream(client, "fixture-token").await else {
            panic!("ready helper was rejected");
        };
        drop(session);
        let Ok(Ok((read, byte))) = server.await else {
            panic!("helper did not stop");
        };
        assert!(read == 0 || (read == 1 && byte == 0));
    }

    #[test]
    fn maps_capture_handshake_errors_to_clear_messages() {
        assert_eq!(
            accept_error(AcceptError::Channel("x".into())),
            "内置抓包握手通道失败：x"
        );
        assert_eq!(
            accept_error(AcceptError::Spawn("x".into())),
            "无法发起内置抓包权限请求：x"
        );
        assert_eq!(
            accept_error(AcceptError::Thread),
            "无法完成内置抓包权限请求"
        );
        assert_eq!(
            accept_error(AcceptError::Launch("已取消内置抓包管理员权限请求".into())),
            "已取消内置抓包管理员权限请求"
        );
        assert_eq!(
            accept_error(AcceptError::Timeout),
            "等待内置抓包辅助进程连接超时"
        );
        assert_eq!(
            accept_error(AcceptError::EarlyExit),
            "内置抓包辅助进程在连接前退出"
        );
    }
}
