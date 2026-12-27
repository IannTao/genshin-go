//! Shared bounded HTTP transport seam for self-hosted resource downloads.
//!
//! One call fetches a complete response body under a fixed byte cap. The
//! adapter classifies every failure into [`Error`]; both connect/read timeouts
//! and HTTP `408`/`504` collapse into [`Error::Timeout`].

use std::{fmt, future::Future, time::Duration};

/// Client settings shared by every bounded download.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    /// User agent sent with every request.
    pub user_agent: String,
    /// Maximum number of redirects followed.
    pub redirect_limit: usize,
    /// Connect timeout.
    pub connect_timeout: Duration,
    /// Whole-request timeout; `None` leaves long streaming transfers to their
    /// caller's idle timeout while still bounding the connect phase.
    pub timeout: Option<Duration>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            user_agent: "Genshin-Go".to_owned(),
            redirect_limit: 5,
            connect_timeout: Duration::from_secs(8),
            timeout: Some(Duration::from_secs(30)),
        }
    }
}

/// Structured failure of one bounded GET.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// The request exceeded the connect or whole-request timeout.
    Timeout,
    /// The server could not be reached.
    Connect,
    /// The server answered with a non-success status.
    Status(u16),
    /// The response body exceeded the caller's byte cap.
    TooLarge {
        /// Maximum body size the caller accepted.
        limit: usize,
    },
    /// The response body could not be read.
    Response,
    /// The HTTP client could not be built.
    Client,
    /// The platform has no HTTP adapter.
    Unsupported,
}

impl Error {
    /// Maps one HTTP status, collapsing `408` and `504` into [`Error::Timeout`].
    pub const fn from_status(status: u16) -> Self {
        match status {
            408 | 504 => Self::Timeout,
            _ => Self::Status(status),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeout => formatter.write_str("下载超时"),
            Self::Connect => formatter.write_str("无法连接下载服务器"),
            Self::Status(status) => write!(formatter, "下载服务器返回状态 {status}"),
            Self::TooLarge { limit } => {
                write!(formatter, "下载内容超过大小限制（上限 {limit} 字节）")
            }
            Self::Response => formatter.write_str("下载内容无法读取"),
            Self::Client => formatter.write_str("下载客户端无法配置"),
            Self::Unsupported => formatter.write_str("当前平台不支持网络下载"),
        }
    }
}

impl std::error::Error for Error {}

/// One bounded GET seam.
pub trait Transport {
    /// Fetches one URL body, failing when it exceeds `max_bytes`.
    fn get(
        &self,
        url: &str,
        max_bytes: usize,
    ) -> impl Future<Output = Result<Vec<u8>, Error>> + Send;
}

/// One accepted streaming response, already checked for a success status.
pub struct Response {
    status: u16,
    content_range_start: Option<u64>,
    content_length: Option<u64>,
    chunks: futures_util::stream::BoxStream<'static, Result<Vec<u8>, Error>>,
}

impl Response {
    /// Returns the HTTP success status (`200` or `206`).
    pub const fn status(&self) -> u16 {
        self.status
    }

    /// Returns the first byte offset advertised by a `206` `Content-Range`.
    pub const fn content_range_start(&self) -> Option<u64> {
        self.content_range_start
    }

    /// Returns the response body length advertised by `Content-Length`, when present.
    pub const fn content_length(&self) -> Option<u64> {
        self.content_length
    }

    /// Consumes the response into bounded body chunks.
    pub fn into_chunks(self) -> futures_util::stream::BoxStream<'static, Result<Vec<u8>, Error>> {
        self.chunks
    }
}

/// One bounded streaming GET seam, used by resumable and large downloads.
pub trait StreamTransport {
    /// Opens one GET response, optionally resuming at `range_start`, and
    /// enforces `max_bytes` across the response body.
    fn open(
        &self,
        url: &str,
        range_start: Option<u64>,
        max_bytes: usize,
    ) -> impl Future<Output = Result<Response, Error>> + Send;
}

/// Reqwest-backed transport adapter.
#[derive(Clone, Debug, Default)]
pub struct Client {
    config: Config,
}

impl Client {
    /// Creates one adapter with explicit client settings.
    pub fn new(config: Config) -> Self {
        Self { config }
    }
}

#[cfg(target_os = "windows")]
fn build_client(config: &Config) -> Result<reqwest::Client, Error> {
    let mut builder = reqwest::Client::builder()
        .user_agent(config.user_agent.as_str())
        .redirect(reqwest::redirect::Policy::limited(config.redirect_limit))
        .connect_timeout(config.connect_timeout);
    if let Some(timeout) = config.timeout {
        builder = builder.timeout(timeout);
    }
    builder.build().map_err(|error| {
        log::warn!("创建网络客户端失败：{error}");
        Error::Client
    })
}

#[cfg(target_os = "windows")]
impl Transport for Client {
    fn get(
        &self,
        url: &str,
        max_bytes: usize,
    ) -> impl Future<Output = Result<Vec<u8>, Error>> + Send {
        use futures_util::StreamExt as _;

        let config = self.config.clone();
        let url = url.to_owned();
        async move {
            let client = build_client(&config)?;
            let response = client.get(&url).send().await.map_err(classify)?;
            let status = response.status().as_u16();
            if !(200..300).contains(&status) {
                return Err(Error::from_status(status));
            }
            if response
                .content_length()
                .is_some_and(|length| length > max_bytes as u64)
            {
                return Err(Error::TooLarge { limit: max_bytes });
            }
            let mut stream = response.bytes_stream();
            let mut bytes = Vec::new();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(classify)?;
                if bytes.len().saturating_add(chunk.len()) > max_bytes {
                    return Err(Error::TooLarge { limit: max_bytes });
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(bytes)
        }
    }
}

#[cfg(target_os = "windows")]
impl StreamTransport for Client {
    fn open(
        &self,
        url: &str,
        range_start: Option<u64>,
        max_bytes: usize,
    ) -> impl Future<Output = Result<Response, Error>> + Send {
        use futures_util::StreamExt as _;

        let config = self.config.clone();
        let url = url.to_owned();
        async move {
            let client = build_client(&config)?;
            let mut request = client.get(&url);
            if let Some(offset) = range_start {
                request = request.header(reqwest::header::RANGE, format!("bytes={offset}-"));
            }
            let response = request.send().await.map_err(classify)?;
            let status = response.status().as_u16();
            if !(200..300).contains(&status) {
                return Err(Error::from_status(status));
            }
            if response
                .content_length()
                .is_some_and(|length| length > max_bytes as u64)
            {
                return Err(Error::TooLarge { limit: max_bytes });
            }
            let content_length = response.content_length();
            let content_range_start = response
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|value| value.to_str().ok())
                .and_then(content_range_start);
            let chunks = response
                .bytes_stream()
                .map(|chunk| match chunk {
                    Ok(chunk) => Ok(chunk.to_vec()),
                    Err(error) => Err(classify(error)),
                })
                .scan(0_usize, move |seen, chunk| {
                    let next = match chunk {
                        Ok(bytes) => {
                            if seen.saturating_add(bytes.len()) > max_bytes {
                                Some(Err(Error::TooLarge { limit: max_bytes }))
                            } else {
                                *seen = seen.saturating_add(bytes.len());
                                Some(Ok(bytes))
                            }
                        }
                        Err(error) => Some(Err(error)),
                    };
                    std::future::ready(next)
                })
                .boxed();
            Ok(Response {
                status,
                content_range_start,
                content_length,
                chunks,
            })
        }
    }
}

#[cfg(target_os = "windows")]
fn content_range_start(value: &str) -> Option<u64> {
    let rest = value.trim().strip_prefix("bytes ")?;
    let start = rest.split('-').next()?;
    start.parse().ok()
}

#[cfg(target_os = "windows")]
fn classify(error: reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::Timeout
    } else if error.is_connect() {
        Error::Connect
    } else {
        // Never log the request URL here: wish-history requests carry the
        // in-memory `authkey` query credential.
        log::warn!("网络请求失败：{}", error.without_url());
        Error::Response
    }
}

#[cfg(not(target_os = "windows"))]
impl Transport for Client {
    fn get(
        &self,
        _url: &str,
        _max_bytes: usize,
    ) -> impl Future<Output = Result<Vec<u8>, Error>> + Send {
        async { Err(Error::Unsupported) }
    }
}

#[cfg(not(target_os = "windows"))]
impl StreamTransport for Client {
    fn open(
        &self,
        _url: &str,
        _range_start: Option<u64>,
        _max_bytes: usize,
    ) -> impl Future<Output = Result<Response, Error>> + Send {
        async { Err(Error::Unsupported) }
    }
}

/// In-memory transport adapter for lifecycle tests.
#[cfg(test)]
pub(crate) struct MemoryTransport {
    replies: std::sync::Mutex<std::collections::VecDeque<Result<Vec<u8>, Error>>>,
    calls: std::sync::atomic::AtomicUsize,
}

#[cfg(test)]
impl MemoryTransport {
    /// Serves each reply in order; a missing reply reports a transport failure.
    pub(crate) fn new(replies: impl IntoIterator<Item = Result<Vec<u8>, Error>>) -> Self {
        Self {
            replies: std::sync::Mutex::new(replies.into_iter().collect()),
            calls: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    /// Serves one successful response body.
    pub(crate) fn body(bytes: impl Into<Vec<u8>>) -> Self {
        Self::new([Ok(bytes.into())])
    }

    /// Serves one HTTP status through the shared status mapping.
    pub(crate) fn status(status: u16) -> Self {
        Self::new([Err(Error::from_status(status))])
    }

    /// Serves one transport timeout.
    pub(crate) fn timeout() -> Self {
        Self::new([Err(Error::Timeout)])
    }

    /// Serves one connection failure.
    pub(crate) fn connect_failure() -> Self {
        Self::new([Err(Error::Connect)])
    }

    /// Returns how many times the seam was called.
    pub(crate) fn calls(&self) -> usize {
        self.calls.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn next_reply(&self) -> Result<Vec<u8>, Error> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let mut replies = match self.replies.lock() {
            Ok(replies) => replies,
            Err(poisoned) => poisoned.into_inner(),
        };
        replies.pop_front().unwrap_or(Err(Error::Response))
    }
}

#[cfg(test)]
impl Transport for MemoryTransport {
    fn get(
        &self,
        _url: &str,
        _max_bytes: usize,
    ) -> impl Future<Output = Result<Vec<u8>, Error>> + Send {
        let reply = self.next_reply();
        async move { reply }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gateway_and_request_timeouts_map_to_timeout() {
        assert_eq!(Error::from_status(408), Error::Timeout);
        assert_eq!(Error::from_status(504), Error::Timeout);
        assert_eq!(Error::from_status(503), Error::Status(503));
    }
}
