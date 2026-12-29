//! Shared hot-update lifecycle for self-hosted versioned resource documents.
//!
//! One [`Store`] owns the bundled raw-deflate baseline, the TTL cache wrapper,
//! checksum-strict parsing, atomic cache replacement, and the fallback to the
//! previous cache or baseline when an update cannot be applied. Formats stay
//! separate: each channel supplies its own [`Format`] parser, release URL, and
//! cache path, so the `genshin-db` and `game-data` channels keep independent
//! publication and document shapes while sharing this lifecycle.

use crate::{
    http::{self, Transport},
    local_db::atomic_write,
};
use serde::{Deserialize, Serialize};
use std::{
    fmt::{self, Write as _},
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

/// One self-hosted document format loaded through the shared lifecycle.
pub trait Format {
    /// Validated payload parsed from one plain document.
    type Data: Send + Sync + 'static;

    /// Parses and validates one plain document, including its trailing checksum.
    fn parse(bytes: &[u8]) -> Result<Self::Data, String>;

    /// Returns the game version recorded in one parsed payload.
    fn version(data: &Self::Data) -> &str;

    /// Rejects a candidate document that must not replace the bundled
    /// baseline, such as an older generation timestamp.
    fn validate_against_baseline(_data: &Self::Data, _baseline: &Self::Data) -> Result<(), String> {
        Ok(())
    }
}

/// Player-facing names used in fallback warnings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Labels {
    /// Name of the resource, such as `游戏资料包`.
    pub name: &'static str,
    /// Name of the bundled baseline, such as `内置资料包`.
    pub baseline: &'static str,
}

/// One resource's cache path, release URL, baseline, and bounds.
#[derive(Clone, Copy, Debug)]
pub struct Config<'a> {
    /// Local cache file.
    pub cache_path: &'a Path,
    /// Versioned self-hosted release asset.
    pub url: &'a str,
    /// Raw-deflate bundle embedded in the executable.
    pub bundled: &'static [u8],
    /// Player-facing labels used in fallback warnings.
    pub labels: Labels,
    /// Cache lifetime in seconds.
    pub ttl_secs: u64,
    /// Maximum accepted document size.
    pub max_bytes: usize,
}

/// Where one loaded resource came from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    /// Fetched from the self-hosted release during this load.
    Downloaded,
    /// Read from the local cache.
    Cache,
    /// Read from the bundled baseline.
    Bundled,
}

/// Cache metadata read without parsing the resource document.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Meta {
    /// Time the cache was written.
    pub fetched_at: u64,
    /// Game version recorded by the cached document.
    pub version: String,
}

/// Provenance resolved without parsing the resource document.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Pending {
    /// A cache wrapper with its timestamp and version.
    Cache(Meta),
    /// The bundled baseline with its version, when the header exposes one.
    Baseline {
        /// Version recorded by the bundled document.
        version: String,
    },
}

/// One validated cached document.
pub struct Cached<D> {
    /// Time the cache was written.
    pub fetched_at: u64,
    /// Game version recorded by the document.
    pub version: String,
    /// Parsed payload.
    pub data: Arc<D>,
}

/// One loaded resource snapshot with its provenance and warning.
pub struct Loaded<D> {
    /// Parsed payload.
    pub data: Arc<D>,
    /// Where the payload came from.
    pub source: Source,
    /// Cache timestamp, present when the payload came from a cache or download.
    pub fetched_at: Option<u64>,
    /// Game version recorded by the payload.
    pub version: String,
    /// Player-facing fallback warning, when the update could not be applied.
    pub warning: Option<String>,
}

/// Broad category of one hot-update failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// The bounded transport timed out, including HTTP `408`/`504`.
    Timeout,
    /// Another transport failure.
    Transport,
    /// The downloaded or cached document failed validation.
    Invalid,
    /// The local cache could not be read or decoded.
    CacheRead,
    /// The local cache could not be replaced atomically.
    CacheWrite,
    /// The bundled baseline could not be inflated or parsed.
    Baseline,
}

/// Typed failure of one cache read, update, or fallback.
#[derive(Debug)]
pub enum Error {
    /// The bounded transport failed.
    Transport(http::Error),
    /// The document failed format, version, checksum, or content validation.
    Invalid(String),
    /// The local cache could not be read or decoded.
    CacheRead(String),
    /// The local cache could not be replaced.
    CacheWrite(String),
    /// The bundled baseline could not be inflated or parsed.
    Baseline(String),
}

impl Error {
    /// Returns the broad category used for player-facing fallback copy.
    pub const fn kind(&self) -> Kind {
        match self {
            Self::Transport(http::Error::Timeout) => Kind::Timeout,
            Self::Transport(_) => Kind::Transport,
            Self::Invalid(_) => Kind::Invalid,
            Self::CacheRead(_) => Kind::CacheRead,
            Self::CacheWrite(_) => Kind::CacheWrite,
            Self::Baseline(_) => Kind::Baseline,
        }
    }
}

impl From<http::Error> for Error {
    fn from(error: http::Error) -> Self {
        Self::Transport(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(error) => error.fmt(formatter),
            Self::Invalid(message)
            | Self::CacheRead(message)
            | Self::CacheWrite(message)
            | Self::Baseline(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Transport(error) => Some(error),
            Self::Invalid(_) | Self::CacheRead(_) | Self::CacheWrite(_) | Self::Baseline(_) => None,
        }
    }
}

/// One versioned resource with a bundled baseline and a TTL cache.
pub struct Store<F: Format> {
    cache_path: PathBuf,
    url: String,
    bundled: &'static [u8],
    labels: Labels,
    ttl_secs: u64,
    max_bytes: usize,
    baseline: OnceLock<Result<Arc<F::Data>, String>>,
}

impl<F: Format> Store<F> {
    /// Creates one store from an explicit cache path, release URL, and bundle.
    pub fn new(config: Config<'_>) -> Self {
        Self {
            cache_path: config.cache_path.to_path_buf(),
            url: config.url.to_owned(),
            bundled: config.bundled,
            labels: config.labels,
            ttl_secs: config.ttl_secs,
            max_bytes: config.max_bytes,
            baseline: OnceLock::new(),
        }
    }

    /// Returns the local cache path owned by this store.
    pub fn cache_path(&self) -> &Path {
        &self.cache_path
    }

    /// Returns the release URL used by [`Store::refresh`].
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Inflates the bundled baseline without parsing it.
    pub fn baseline_bytes(&self) -> Result<Vec<u8>, String> {
        inflate_baseline(self.bundled, self.max_bytes)
    }

    /// Returns the parsed bundled baseline, inflating it once on first use.
    pub fn baseline(&self) -> Result<Arc<F::Data>, String> {
        self.baseline
            .get_or_init(|| {
                self.baseline_bytes()
                    .and_then(|bytes| F::parse(&bytes))
                    .map(Arc::new)
            })
            .clone()
    }

    /// Returns the bundled baseline version by inflating only its first block.
    pub fn baseline_version(&self) -> Option<String> {
        use std::io::Read as _;

        let mut head = [0_u8; 512];
        let mut decoder = flate2::read::DeflateDecoder::new(self.bundled);
        let mut filled = 0_usize;
        while filled < head.len() {
            match decoder.read(&mut head[filled..]) {
                Ok(0) | Err(_) => break,
                Ok(read) => filled += read,
            }
        }
        document_version(&head[..filled])
    }

    /// Resolves cache metadata or the baseline version without parsing the document.
    pub fn peek(&self) -> Result<Pending, Error> {
        match self.read_cache_file()? {
            Some(cache) => Ok(Pending::Cache(cache_meta(&cache)?)),
            None => Ok(Pending::Baseline {
                version: self.baseline_version().unwrap_or_default(),
            }),
        }
    }

    /// Reads and validates the cached document.
    pub fn read_cache(&self) -> Result<Option<Cached<F::Data>>, Error> {
        let Some(cache) = self.read_cache_file()? else {
            return Ok(None);
        };
        let meta = cache_meta(&cache)?;
        let data = F::parse(trim_newlines(cache.document.as_bytes()))
            .map_err(|error| Error::CacheRead(format!("本地缓存内容无效：{error}")))?;
        Ok(Some(Cached {
            fetched_at: meta.fetched_at,
            version: meta.version,
            data: Arc::new(data),
        }))
    }

    /// Reports whether a cache timestamp is missing, from the future, or expired.
    pub fn needs_refresh(&self, fetched_at: Option<u64>, now: u64) -> bool {
        fetched_at.is_none_or(|fetched_at| {
            now < fetched_at || now.saturating_sub(fetched_at) >= self.ttl_secs
        })
    }

    /// Downloads, validates, and atomically replaces the cache with one update.
    pub async fn refresh<T: Transport>(
        &self,
        now: u64,
        transport: &T,
    ) -> Result<Arc<F::Data>, Error> {
        let document = transport.get(&self.url, self.max_bytes).await?;
        let document = trim_newlines(&document);
        let text = std::str::from_utf8(document)
            .map_err(|error| Error::Invalid(format!("下载内容不是有效 UTF-8：{error}")))?;
        let data = F::parse(text.as_bytes()).map_err(Error::Invalid)?;
        let baseline = self.baseline().map_err(Error::Baseline)?;
        F::validate_against_baseline(&data, baseline.as_ref()).map_err(Error::Invalid)?;
        self.write_cache(now, text)?;
        Ok(Arc::new(data))
    }

    /// Loads a fresh cache or one update, falling back to cache or baseline.
    pub async fn load<T: Transport>(
        &self,
        now: u64,
        transport: &T,
    ) -> Result<Loaded<F::Data>, Error> {
        let cache = self.read_cache();
        let cache_error = cache.as_ref().err().map(ToString::to_string);
        let cached = cache.ok().flatten();
        if let Some(cached) = &cached
            && !self.needs_refresh(Some(cached.fetched_at), now)
        {
            return Ok(Loaded {
                data: Arc::clone(&cached.data),
                source: Source::Cache,
                fetched_at: Some(cached.fetched_at),
                version: cached.version.clone(),
                warning: None,
            });
        }

        match self.refresh(now, transport).await {
            Ok(data) => Ok(Loaded {
                version: F::version(data.as_ref()).to_owned(),
                data,
                source: Source::Downloaded,
                fetched_at: Some(now),
                warning: None,
            }),
            Err(error) => self.fallback(cached, cache_error, &error),
        }
    }

    fn fallback(
        &self,
        cached: Option<Cached<F::Data>>,
        cache_error: Option<String>,
        error: &Error,
    ) -> Result<Loaded<F::Data>, Error> {
        let mut message = format!("无法更新{}：{error}", self.labels.name);
        if let Some(cache_error) = cache_error {
            let _ = write!(message, "；本地缓存不可用：{cache_error}");
        }
        if let Some(cached) = cached {
            let warning = format!("{message}；已继续使用本地缓存（版本 {}）", cached.version);
            return Ok(Loaded {
                data: cached.data,
                source: Source::Cache,
                fetched_at: Some(cached.fetched_at),
                version: cached.version,
                warning: Some(warning),
            });
        }
        let data = self.baseline().map_err(Error::Baseline)?;
        let version = F::version(data.as_ref()).to_owned();
        Ok(Loaded {
            warning: Some(format!("{message}；已使用{}", self.labels.baseline)),
            data,
            source: Source::Bundled,
            fetched_at: None,
            version,
        })
    }

    fn cache_limit(&self) -> usize {
        self.max_bytes.saturating_mul(2)
    }

    fn read_cache_file(&self) -> Result<Option<CacheFile>, Error> {
        let bytes = match fs::read(&self.cache_path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(Error::CacheRead(format!(
                    "读取本地缓存失败：{}",
                    crate::player_error::io(&error)
                )));
            }
        };
        if bytes.len() > self.cache_limit() {
            return Err(Error::CacheRead("本地缓存超过大小限制".into()));
        }
        let cache: CacheFile = serde_json::from_slice(&bytes).map_err(|error| {
            Error::CacheRead(format!(
                "本地缓存格式无效：{}",
                crate::player_error::json(&error)
            ))
        })?;
        if cache.fetched_at == 0 {
            return Err(Error::CacheRead("本地缓存缺少下载时间".into()));
        }
        Ok(Some(cache))
    }

    fn write_cache(&self, fetched_at: u64, document: &str) -> Result<(), Error> {
        let cache = CacheFile {
            fetched_at,
            document: document.to_owned(),
        };
        let bytes = serde_json::to_vec(&cache).map_err(|error| {
            Error::CacheWrite(format!(
                "无法编码本地缓存：{}",
                crate::player_error::json(&error)
            ))
        })?;
        atomic_write(&self.cache_path, &bytes).map_err(Error::CacheWrite)
    }

    /// Writes one validated document to the cache for lifecycle tests.
    #[cfg(test)]
    pub(crate) fn seed_cache(&self, fetched_at: u64, document: &[u8]) -> Result<(), Error> {
        let document = std::str::from_utf8(document)
            .map_err(|error| Error::Invalid(format!("测试文档不是有效 UTF-8：{error}")))?;
        self.write_cache(fetched_at, document)
    }
}

/// One downloaded document wrapped with its download time.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct CacheFile {
    fetched_at: u64,
    document: String,
}

/// Reads `gameVersion` from the head of one resource document.
fn document_version(bytes: &[u8]) -> Option<String> {
    const MARKER: &[u8] = b"\"gameVersion\":\"";
    let start = bytes
        .windows(MARKER.len())
        .position(|window| window == MARKER)?
        + MARKER.len();
    let rest = &bytes[start..];
    let end = rest.iter().position(|&byte| byte == b'"')?;
    std::str::from_utf8(&rest[..end]).ok().map(str::to_owned)
}

fn cache_meta(cache: &CacheFile) -> Result<Meta, Error> {
    let version = document_version(trim_newlines(cache.document.as_bytes()))
        .ok_or_else(|| Error::CacheRead("本地缓存缺少版本信息".into()))?;
    Ok(Meta {
        fetched_at: cache.fetched_at,
        version,
    })
}

/// Inflates one bundled raw-deflate baseline under a caller-supplied size cap.
pub fn inflate_baseline(blob: &[u8], max_bytes: usize) -> Result<Vec<u8>, String> {
    let bytes = genshin_data::container::inflate_document(blob)
        .map_err(|error| format!("解压内置数据失败：{error}"))?;
    if bytes.len() > max_bytes {
        return Err("内置数据超过大小限制".into());
    }
    Ok(bytes)
}

fn trim_newlines(bytes: &[u8]) -> &[u8] {
    let mut end = bytes.len();
    while end > 0 && matches!(bytes[end - 1], b'\r' | b'\n') {
        end -= 1;
    }
    &bytes[..end]
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "fixture construction and assertions fail fast with their context"
)]
mod tests {
    use super::*;
    use crate::http::MemoryTransport;
    use genshin_data::container::{DocumentMeta, GameDataTable, GameDataTables};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDir {
        root: PathBuf,
    }

    impl TempDir {
        fn new(name: &str) -> Self {
            let unique = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock after the Unix epoch")
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "genshin-go-resource-{name}-{}-{unique}",
                std::process::id()
            ));
            fs::create_dir_all(&root).expect("creates the temporary directory");
            Self { root }
        }

        fn cache_path(&self) -> PathBuf {
            self.root.join("resource.json")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    struct DocumentFormat;

    impl Format for DocumentFormat {
        type Data = String;

        fn parse(bytes: &[u8]) -> Result<String, String> {
            let table = GameDataTable::from_bytes(bytes).map_err(|error| error.to_string())?;
            Ok(table.meta().game_version.clone())
        }

        fn version(data: &String) -> &str {
            data
        }
    }

    fn document(version: &str) -> Vec<u8> {
        GameDataTable::new(
            DocumentMeta {
                game_version: version.to_owned(),
                source_revision: "test".to_owned(),
                generated_at: "test".to_owned(),
            },
            GameDataTables::default(),
        )
        .to_bytes()
        .expect("encodes a sealed test document")
    }

    fn baseline(version: &str) -> &'static [u8] {
        genshin_data::container::deflate_document(&document(version))
            .expect("deflates the test baseline")
            .leak()
    }

    fn store(cache_path: &Path, baseline: &'static [u8]) -> Store<DocumentFormat> {
        Store::new(Config {
            cache_path,
            url: "https://example.invalid/resource.json",
            bundled: baseline,
            labels: Labels {
                name: "测试资源",
                baseline: "内置基线",
            },
            ttl_secs: 100,
            max_bytes: 1024 * 1024,
        })
    }

    #[tokio::test]
    async fn valid_update_writes_the_cache_and_returns_the_new_version() {
        let dir = TempDir::new("refresh");
        let resource = store(&dir.cache_path(), baseline("1.0"));
        let transport = MemoryTransport::body(document("2.0"));

        let data = resource
            .refresh(1_000, &transport)
            .await
            .expect("valid update applies");
        assert_eq!(data.as_str(), "2.0");

        let cached = resource
            .read_cache()
            .expect("reads the cache")
            .expect("update wrote the cache");
        assert_eq!(cached.fetched_at, 1_000);
        assert_eq!(cached.version, "2.0");
        assert_eq!(cached.data.as_str(), "2.0");
    }

    #[tokio::test]
    async fn invalid_pack_is_rejected_and_keeps_the_previous_cache() {
        let dir = TempDir::new("invalid");
        let resource = store(&dir.cache_path(), baseline("1.0"));
        resource
            .seed_cache(500, &document("1.0"))
            .expect("seeds the previous cache");
        let mut tampered = document("2.0");
        let last = tampered.len() - 2;
        tampered[last] ^= 1;
        let transport = MemoryTransport::body(tampered);

        let loaded = resource
            .load(1_000, &transport)
            .await
            .expect("falls back to the previous cache");
        assert_eq!(loaded.source, Source::Cache);
        assert_eq!(loaded.version, "1.0");
        let warning = loaded.warning.expect("reports the rejected update");
        assert!(warning.contains("无法更新测试资源"), "{warning}");
        assert!(warning.contains("本地缓存"), "{warning}");

        let cached = resource
            .read_cache()
            .expect("reads the cache")
            .expect("cache remains");
        assert_eq!(cached.fetched_at, 500);
        assert_eq!(cached.version, "1.0");
    }

    #[tokio::test]
    async fn gateway_timeouts_and_transport_timeouts_classify_as_timeout() {
        for transport in [
            MemoryTransport::status(408),
            MemoryTransport::status(504),
            MemoryTransport::timeout(),
        ] {
            let dir = TempDir::new("timeout");
            let resource = store(&dir.cache_path(), baseline("1.0"));
            resource
                .seed_cache(500, &document("1.0"))
                .expect("seeds the previous cache");

            let error = resource
                .refresh(1_000, &transport)
                .await
                .expect_err("times out instead of updating");
            assert_eq!(error.kind(), Kind::Timeout);

            let fallback_transport = MemoryTransport::timeout();
            let loaded = resource
                .load(1_000, &fallback_transport)
                .await
                .expect("falls back to the previous cache");
            assert_eq!(loaded.source, Source::Cache);
            let warning = loaded.warning.expect("reports the timeout");
            assert!(warning.contains("下载超时"), "{warning}");
        }
    }

    #[tokio::test]
    async fn first_run_offline_uses_the_bundled_baseline() {
        let dir = TempDir::new("first-run");
        let resource = store(&dir.cache_path(), baseline("1.0"));
        let transport = MemoryTransport::connect_failure();

        let loaded = resource
            .load(1_000, &transport)
            .await
            .expect("falls back to the baseline");
        assert_eq!(loaded.source, Source::Bundled);
        assert_eq!(loaded.version, "1.0");
        let warning = loaded.warning.expect("reports the offline fallback");
        assert!(warning.contains("内置基线"), "{warning}");
    }

    #[tokio::test]
    async fn fresh_cache_is_reused_without_calling_the_transport() {
        let dir = TempDir::new("fresh");
        let resource = store(&dir.cache_path(), baseline("1.0"));
        resource
            .seed_cache(500, &document("1.0"))
            .expect("seeds the cache");
        let transport = MemoryTransport::connect_failure();

        let loaded = resource
            .load(550, &transport)
            .await
            .expect("uses the fresh cache");
        assert_eq!(loaded.source, Source::Cache);
        assert_eq!(loaded.version, "1.0");
        assert_eq!(transport.calls(), 0);
    }

    #[tokio::test]
    async fn expired_cache_downloads_a_new_document() {
        let dir = TempDir::new("expired");
        let resource = store(&dir.cache_path(), baseline("1.0"));
        resource
            .seed_cache(500, &document("1.0"))
            .expect("seeds the cache");
        let transport = MemoryTransport::body(document("2.0"));

        let loaded = resource
            .load(600, &transport)
            .await
            .expect("refreshes the expired cache");
        assert_eq!(loaded.source, Source::Downloaded);
        assert_eq!(loaded.version, "2.0");
        assert_eq!(transport.calls(), 1);
    }
}
