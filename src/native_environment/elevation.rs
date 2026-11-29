//! Shared localhost handshake for elevated Windows helper processes.

use std::{
    future::Future,
    net::Ipv4Addr,
    os::windows::io::{AsRawHandle, OwnedHandle},
    pin::Pin,
    time::Duration,
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::oneshot,
};
use windows::Win32::{
    Foundation::HANDLE,
    System::{
        Com::CoCreateGuid,
        Threading::{INFINITE, WaitForSingleObject},
    },
};

/// One pending elevated-helper connection.
pub(super) struct Handshake {
    listener: TcpListener,
    token: String,
}

/// Why an elevated helper did not become usable.
pub(super) enum AcceptError {
    /// The local listener could not be created or accepted a connection.
    Channel(String),
    /// The elevation worker thread could not be started.
    Spawn(String),
    /// The elevation worker stopped without reporting a result.
    Thread,
    /// The helper launch itself failed, usually because elevation was cancelled.
    Launch(String),
    /// The helper did not connect before the caller's timeout.
    Timeout,
    /// The helper process exited before connecting.
    EarlyExit,
}

impl Handshake {
    /// Binds a loopback listener and creates a fresh handshake token.
    pub(super) async fn bind(channel_prefix: &str) -> Result<Self, String> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|error| format!("{channel_prefix}{error}"))?;
        let token = handshake_token()?;
        Ok(Self { listener, token })
    }

    /// Starts the elevated helper on a worker thread and accepts its connection.
    pub(super) async fn accept(
        self,
        thread_name: &'static str,
        launch: impl FnOnce(u16, String) -> Result<Option<OwnedHandle>, String> + Send + 'static,
        timeout: Option<Duration>,
    ) -> Result<(TcpStream, String), AcceptError> {
        let port = self
            .listener
            .local_addr()
            .map_err(|error| AcceptError::Channel(error.to_string()))?
            .port();
        let token = self.token;
        let launch_token = token.clone();
        let (elevation_tx, elevation_rx) = oneshot::channel();
        std::thread::Builder::new()
            .name(thread_name.into())
            .spawn(move || {
                let _ = elevation_tx.send(launch(port, launch_token));
            })
            .map_err(|error| AcceptError::Spawn(error.to_string()))?;

        let helper = elevation_rx
            .await
            .map_err(|_| AcceptError::Thread)?
            .map_err(AcceptError::Launch)?;
        let exit_wait = helper_exit(helper);

        let accepted = if let Some(timeout) = timeout {
            tokio::select! {
                accepted = tokio::time::timeout(timeout, self.listener.accept()) => {
                    accepted
                        .map_err(|_| AcceptError::Timeout)?
                        .map_err(|error| AcceptError::Channel(error.to_string()))?
                }
                () = exit_wait => accept_briefly(&self.listener).await?,
            }
        } else {
            tokio::select! {
                accepted = self.listener.accept() => {
                    accepted.map_err(|error| AcceptError::Channel(error.to_string()))?
                }
                () = exit_wait => accept_briefly(&self.listener).await?,
            }
        };
        Ok((accepted.0, token))
    }
}

/// Gives a just-exited helper a brief window in case it already connected.
async fn accept_briefly(
    listener: &TcpListener,
) -> Result<(TcpStream, std::net::SocketAddr), AcceptError> {
    tokio::time::timeout(Duration::from_millis(100), listener.accept())
        .await
        .map_err(|_| AcceptError::EarlyExit)?
        .map_err(|error| AcceptError::Channel(error.to_string()))
}

/// Waits for the elevated helper process to exit without blocking the async runtime.
fn helper_exit(helper: Option<OwnedHandle>) -> Pin<Box<dyn Future<Output = ()>>> {
    let Some(helper) = helper else {
        return Box::pin(std::future::pending());
    };
    let (exit_tx, exit_rx) = oneshot::channel::<()>();
    if std::thread::Builder::new()
        .name("elevation-exit-wait".into())
        .spawn(move || {
            #[expect(
                unsafe_code,
                reason = "Waits for the elevated helper process to exit in case it fails before connecting"
            )]
            unsafe {
                let _ = WaitForSingleObject(HANDLE(helper.as_raw_handle()), INFINITE);
            }
            let _ = exit_tx.send(());
        })
        .is_ok()
    {
        Box::pin(async move {
            let _ = exit_rx.await;
        })
    } else {
        Box::pin(std::future::pending())
    }
}

#[expect(unsafe_code, reason = "Asks Windows for a fresh handshake identifier")]
fn handshake_token() -> Result<String, String> {
    unsafe { CoCreateGuid() }
        .map(|guid| format!("{guid:?}").trim_matches(['{', '}']).to_owned())
        .map_err(|error| format!("无法准备进程握手通道：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[tokio::test]
    async fn binds_loopback_with_a_hex_token() {
        let Ok(handshake) = Handshake::bind("测试握手：").await else {
            panic!("bind failed");
        };
        let Ok(addr) = handshake.listener.local_addr() else {
            panic!("missing listener address");
        };
        assert_eq!(addr.ip(), std::net::IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert_ne!(addr.port(), 0);
        assert_ne!(handshake.token, "");
        assert!(
            handshake
                .token
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
        );
    }

    #[tokio::test]
    async fn accepts_a_helper_that_uses_the_issued_token() {
        let Ok(handshake) = Handshake::bind("测试握手：").await else {
            panic!("bind failed");
        };
        let accepted = handshake
            .accept(
                "test-elevation",
                |port, token| {
                    let mut stream = std::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port))
                        .map_err(|error| error.to_string())?;
                    stream
                        .write_all(format!("{token}\n").as_bytes())
                        .map_err(|error| error.to_string())?;
                    Ok(None)
                },
                Some(Duration::from_secs(2)),
            )
            .await;
        let Ok((_stream, token)) = accepted else {
            panic!("helper connection was not accepted");
        };
        assert_ne!(token, "");
    }
}
