//! Shared bounded HTTP transport seam for self-hosted resource downloads.
//!
//! One call fetches a complete response body under a fixed byte cap. The
//! adapter classifies every failure into [`Error`]; both connect/read timeouts
//! and HTTP `408`/`504` collapse into [`Error::Timeout`].

use std::{fmt, future::Future, sync::Arc, time::Duration};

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
    /// Optional explicit proxy URL; `None` keeps the environment/system proxy.
    pub proxy: Option<String>,
    /// Retries a failed proxied connection directly without any proxy when enabled.
    pub proxy_fallback: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            user_agent: "Genshin-Go".to_owned(),
            redirect_limit: 5,
            connect_timeout: Duration::from_secs(8),
            timeout: Some(Duration::from_secs(30)),
            proxy: None,
            proxy_fallback: false,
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
///
/// Clones share one lazily built reqwest client (and its connection pool), so
/// callers reuse connections instead of rebuilding a client per fetch.
#[derive(Clone)]
pub struct Client {
    inner: Arc<ClientInner>,
}

struct ClientInner {
    config: Config,
    #[cfg(target_os = "windows")]
    clients: std::sync::OnceLock<Result<BuiltClients, Error>>,
}

impl fmt::Debug for Client {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Client")
            .field("config", &self.inner.config)
            .finish()
    }
}

impl Default for Client {
    fn default() -> Self {
        Self::new(Config::default())
    }
}

impl Client {
    /// Creates one adapter with explicit client settings.
    pub fn new(config: Config) -> Self {
        Self {
            inner: Arc::new(ClientInner {
                config,
                #[cfg(target_os = "windows")]
                clients: std::sync::OnceLock::new(),
            }),
        }
    }
}

#[cfg(target_os = "windows")]
struct BuiltClients {
    primary: reqwest::Client,
    direct: Option<reqwest::Client>,
}

#[cfg(target_os = "windows")]
fn build_client(config: &Config, direct: bool) -> Result<reqwest::Client, Error> {
    let mut builder = reqwest::Client::builder()
        .user_agent(config.user_agent.as_str())
        .redirect(reqwest::redirect::Policy::limited(config.redirect_limit))
        .connect_timeout(config.connect_timeout);
    if let Some(timeout) = config.timeout {
        builder = builder.timeout(timeout);
    }
    if direct {
        builder = builder.no_proxy();
    } else if let Some(proxy) = config
        .proxy
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let proxy = reqwest::Proxy::all(proxy).map_err(|error| {
            log::warn!("配置网络代理失败：{error}");
            Error::Client
        })?;
        builder = builder.proxy(proxy);
    }
    builder.build().map_err(|error| {
        log::warn!("创建网络客户端失败：{error}");
        Error::Client
    })
}

#[cfg(target_os = "windows")]
fn build_clients(config: &Config) -> Result<BuiltClients, Error> {
    let primary = build_client(config, false)?;
    let direct = if config.proxy_fallback {
        Some(build_client(config, true)?)
    } else {
        None
    };
    Ok(BuiltClients { primary, direct })
}

#[cfg(target_os = "windows")]
impl Client {
    fn clients(&self) -> Result<&BuiltClients, Error> {
        match self
            .inner
            .clients
            .get_or_init(|| build_clients(&self.inner.config))
        {
            Ok(clients) => Ok(clients),
            Err(error) => Err(*error),
        }
    }

    fn proxy_configured(&self) -> bool {
        self.inner
            .config
            .proxy
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
            || [
                "HTTPS_PROXY",
                "https_proxy",
                "HTTP_PROXY",
                "http_proxy",
                "ALL_PROXY",
                "all_proxy",
            ]
            .into_iter()
            .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
    }

    fn should_fallback(&self, error: Error) -> bool {
        self.inner.config.proxy_fallback && matches!(error, Error::Connect | Error::Timeout)
    }

    async fn with_fallback<T, F, Fut>(&self, send: F) -> Result<T, Error>
    where
        F: Fn(reqwest::Client) -> Fut + Send,
        Fut: Future<Output = Result<T, Error>> + Send,
    {
        let clients = self.clients()?;
        match send(clients.primary.clone()).await {
            Err(error) if self.should_fallback(error) => {
                let Some(direct) = clients.direct.as_ref() else {
                    return Err(error);
                };
                if self.proxy_configured() {
                    log::warn!("网络请求经代理失败（{error}），改用 no_proxy 直连重试");
                } else {
                    log::warn!("网络连接失败（{error}），改用 no_proxy 直连重试");
                }
                send(direct.clone()).await.inspect_err(|direct_error| {
                    log::warn!("no_proxy 直连重试失败（{direct_error}）");
                })
            }
            result => result,
        }
    }
}

#[cfg(target_os = "windows")]
async fn get_bytes(
    client: &reqwest::Client,
    url: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, Error> {
    use futures_util::StreamExt as _;

    let response = client.get(url).send().await.map_err(classify)?;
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

#[cfg(target_os = "windows")]
async fn open_response(
    client: &reqwest::Client,
    url: &str,
    range_start: Option<u64>,
    max_bytes: usize,
) -> Result<Response, Error> {
    use futures_util::StreamExt as _;

    let mut request = client.get(url);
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

#[cfg(target_os = "windows")]
impl Transport for Client {
    fn get(
        &self,
        url: &str,
        max_bytes: usize,
    ) -> impl Future<Output = Result<Vec<u8>, Error>> + Send {
        let client = self.clone();
        let url = url.to_owned();
        async move {
            client
                .with_fallback(|http| {
                    let url = url.clone();
                    async move { get_bytes(&http, &url, max_bytes).await }
                })
                .await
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
        let client = self.clone();
        let url = url.to_owned();
        async move {
            client
                .with_fallback(|http| {
                    let url = url.clone();
                    async move { open_response(&http, &url, range_start, max_bytes).await }
                })
                .await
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

    #[test]
    fn default_config_keeps_proxy_fallback_opt_in() {
        let config = Config::default();
        assert!(config.proxy.is_none());
        assert!(!config.proxy_fallback);
    }

    #[test]
    fn cloned_clients_share_one_underlying_adapter() {
        let client = Client::new(Config::default());
        let clone = client.clone();
        assert!(Arc::ptr_eq(&client.inner, &clone.inner));
    }

    #[cfg(target_os = "windows")]
    async fn serve_once(
        payload: &'static [u8],
    ) -> Result<(std::net::SocketAddr, tokio::task::JoinHandle<()>), String> {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|error| error.to_string())?;
        let address = listener.local_addr().map_err(|error| error.to_string())?;
        let server = tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut request = [0_u8; 2048];
                let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut request).await;
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, header.as_bytes()).await;
                let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, payload).await;
                let _ = tokio::io::AsyncWriteExt::shutdown(&mut socket).await;
            }
        });
        Ok((address, server))
    }

    #[cfg(target_os = "windows")]
    #[tokio::test]
    async fn proxy_connect_failure_falls_back_to_direct_request() -> Result<(), String> {
        let (address, server) = serve_once(b"image-bytes").await?;
        let dead_proxy = {
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .map_err(|error| error.to_string())?;
            listener.local_addr().map_err(|error| error.to_string())?
        };
        let client = Client::new(Config {
            proxy: Some(format!("http://{dead_proxy}")),
            proxy_fallback: true,
            connect_timeout: Duration::from_secs(2),
            timeout: Some(Duration::from_secs(3)),
            ..Config::default()
        });
        let body = tokio::time::timeout(
            Duration::from_secs(5),
            client.get(&format!("http://{address}/probe"), 1024),
        )
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
        server.await.map_err(|error| error.to_string())?;
        assert_eq!(body, b"image-bytes");
        Ok(())
    }

    #[cfg(target_os = "windows")]
    #[tokio::test]
    async fn proxy_connect_failure_without_fallback_reports_connect_error() -> Result<(), String> {
        let dead_proxy = {
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .map_err(|error| error.to_string())?;
            listener.local_addr().map_err(|error| error.to_string())?
        };
        let client = Client::new(Config {
            proxy: Some(format!("http://{dead_proxy}")),
            proxy_fallback: false,
            connect_timeout: Duration::from_secs(2),
            timeout: Some(Duration::from_secs(3)),
            ..Config::default()
        });
        let result = tokio::time::timeout(
            Duration::from_secs(5),
            client.get("http://127.0.0.1:9/never", 1024),
        )
        .await
        .map_err(|error| error.to_string())?;
        assert!(matches!(result, Err(Error::Connect | Error::Timeout)));
        Ok(())
    }
}
