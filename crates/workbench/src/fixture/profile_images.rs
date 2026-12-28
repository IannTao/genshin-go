//! Loopback image server for the isolated profile fixture.
//!
//! Returns real opaque PNG bytes for every official image path requested by
//! `ImageCache` in loopback mode, and records each response so contract tests
//! can prove requests actually hit the local server instead of a placeholder.

use crate::daily_note_fixture_images::{AVATARS, SLOT_ICONS};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

struct RequestRow {
    status: u16,
    target: String,
}

struct State {
    failed: AtomicBool,
    requests: Mutex<Vec<RequestRow>>,
}

struct Server {
    origin: String,
    state: Arc<State>,
}

static SERVER: OnceLock<Result<Server, String>> = OnceLock::new();
static IMAGES: OnceLock<Vec<Vec<u8>>> = OnceLock::new();

fn images() -> Result<&'static [Vec<u8>], String> {
    let decoded = IMAGES.get_or_init(|| {
        AVATARS
            .iter()
            .chain(SLOT_ICONS.iter().map(|(_, encoded)| encoded))
            .filter_map(|encoded| STANDARD.decode(encoded).ok())
            .collect()
    });
    if decoded.is_empty() {
        Err("loopback fixture has no PNG images".to_owned())
    } else {
        Ok(decoded)
    }
}

fn server() -> Result<&'static Server, String> {
    let result = SERVER.get_or_init(|| {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|error| error.to_string())?;
        let address = listener.local_addr().map_err(|error| error.to_string())?;
        let state = Arc::new(State {
            failed: AtomicBool::new(false),
            requests: Mutex::new(Vec::new()),
        });
        let thread_state = Arc::clone(&state);
        thread::Builder::new()
            .name("profile-loopback-images".into())
            .spawn(move || accept_loop(listener, thread_state))
            .map_err(|error| error.to_string())?;
        Ok(Server {
            origin: format!("http://{address}"),
            state,
        })
    });
    result.as_ref().map_err(Clone::clone)
}

fn accept_loop(listener: TcpListener, state: Arc<State>) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            continue;
        };
        let state = Arc::clone(&state);
        let _ = thread::Builder::new()
            .name("profile-loopback-conn".into())
            .spawn(move || {
                let _ = handle(stream, &state);
            });
    }
}

fn handle(mut stream: TcpStream, state: &State) -> Result<(), String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let mut head = Vec::new();
    let mut chunk = [0_u8; 1024];
    loop {
        let read = stream.read(&mut chunk).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        head.extend_from_slice(&chunk[..read]);
        if head.windows(4).any(|window| window == b"\r\n\r\n") || head.len() > 16 * 1024 {
            break;
        }
    }
    let text = String::from_utf8_lossy(&head);
    let target = text
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_owned();
    let path = target.split('?').next().unwrap_or_default();
    let is_image = ["png", "jpg", "jpeg", "gif", "webp"]
        .iter()
        .any(|extension| {
            path.to_ascii_lowercase()
                .ends_with(&format!(".{extension}"))
        });
    let status = if !state.failed.load(Ordering::SeqCst) && is_image {
        200
    } else {
        404
    };
    if let Ok(mut log) = state.requests.lock() {
        log.push(RequestRow {
            status,
            target: target.clone(),
        });
    }
    let bytes = if status == 200 {
        let images = images()?;
        let hash = path.bytes().fold(0_usize, |acc, byte| {
            acc.wrapping_mul(31).wrapping_add(usize::from(byte))
        });
        &images[hash % images.len()]
    } else {
        &[][..]
    };
    let reason = if status == 200 { "OK" } else { "Not Found" };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    stream
        .write_all(header.as_bytes())
        .map_err(|error| error.to_string())?;
    if !bytes.is_empty() {
        stream.write_all(bytes).map_err(|error| error.to_string())?;
    }
    stream.flush().map_err(|error| error.to_string())?;
    let _ = stream.shutdown(std::net::Shutdown::Both);
    Ok(())
}

pub(crate) fn loopback_origin() -> Result<String, String> {
    Ok(server()?.origin.clone())
}

pub(crate) fn dead_origin() -> Result<String, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|error| error.to_string())?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    drop(listener);
    Ok(format!("http://{address}"))
}

pub(crate) fn set_failed(failed: bool) {
    if let Ok(server) = server() {
        server.state.failed.store(failed, Ordering::SeqCst);
    }
}

pub(crate) fn reset_requests() {
    if let Ok(server) = server()
        && let Ok(mut log) = server.state.requests.lock()
    {
        log.clear();
    }
}

pub(super) fn request_log() -> String {
    let Ok(server) = server() else {
        return String::new();
    };
    let Ok(log) = server.state.requests.lock() else {
        return String::new();
    };
    log.iter()
        .map(|row| format!("{} {}", row.status, row.target))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn served_count() -> u32 {
    let Ok(server) = server() else {
        return 0;
    };
    let Ok(log) = server.state.requests.lock() else {
        return 0;
    };
    u32::try_from(log.iter().filter(|row| row.status == 200).count()).unwrap_or(u32::MAX)
}

pub(super) fn not_found_count() -> u32 {
    let Ok(server) = server() else {
        return 0;
    };
    let Ok(log) = server.state.requests.lock() else {
        return 0;
    };
    u32::try_from(log.iter().filter(|row| row.status != 200).count()).unwrap_or(u32::MAX)
}
