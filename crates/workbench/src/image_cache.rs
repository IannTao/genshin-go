//! Trusted, on-demand image loading with a bounded on-disk LRU cache.
//!
//! Only HTTPS images on trusted `MiHoYo` CDN hosts are fetched. Tests may point
//! `GENSHIN_GO_IMAGE_CACHE_ORIGIN` at a loopback origin, which replaces the
//! production whitelist. Failures become inline SVG placeholders with a
//! classified failure reason, short-lived negative cache entries, and bounded
//! concurrent fetches deduplicated per URL. Cache hits update the index in
//! memory and only persist on a batch interval, explicit flush, or exit.

#![expect(dead_code, reason = "游戏资料库与系统设置任务将依次接入该图片缓存服务")]

use crate::local_db::{AppDataDir, atomic_write};
use genshin_go_core::http::{Client, Config as HttpConfig, Error as HttpError, Transport};
use nsh_core::element::ImageSrc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    future::Future,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Semaphore, watch};
use url::Url;

const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
const MAX_CONCURRENT_FETCHES: usize = 6;
const MAX_NEGATIVE_ENTRIES: usize = 4096;
const NEGATIVE_TTL_NOT_FOUND_SECS: u64 = 300;
const NEGATIVE_TTL_NETWORK_SECS: u64 = 30;
const NEGATIVE_TTL_HTTP_SECS: u64 = 120;
const NEGATIVE_TTL_DECODE_SECS: u64 = 300;
const HIT_BATCH_LIMIT: u32 = 32;
const HIT_FLUSH_INTERVAL: Duration = Duration::from_secs(30);
const INDEX_FILE: &str = "index.json";
const OBJECTS_DIR: &str = "objects";
const TRUSTED_HOST_SUFFIXES: [&str; 5] = [
    "mihoyo.com",
    "miyoushe.com",
    "hoyoverse.com",
    "hoyolab.com",
    "yuanshen.com",
];
const IMAGE_EXTENSIONS: [&str; 4] = ["png", "jpg", "gif", "webp"];

/// Selects one of the user-selectable image cache size limits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
pub(crate) enum CacheLimit {
    Mb128,
    Mb256,
    Mb512,
    Mb1024,
}

const LIMIT_MEGABYTES: [u64; 4] = [128, 256, 512, 1024];

impl CacheLimit {
    /// Every limit offered by the settings page.
    pub(crate) const ALL: [Self; 4] = [Self::Mb128, Self::Mb256, Self::Mb512, Self::Mb1024];

    /// The default limit used for a fresh cache.
    pub(crate) const DEFAULT: Self = Self::Mb256;

    /// Returns the limit in megabytes.
    pub(crate) const fn megabytes(self) -> u64 {
        LIMIT_MEGABYTES[self as usize]
    }

    /// Returns the matching limit, or `None` when `megabytes` is not offered.
    pub(crate) const fn from_megabytes(megabytes: u64) -> Option<Self> {
        let mut index = 0;
        while index < LIMIT_MEGABYTES.len() {
            if LIMIT_MEGABYTES[index] == megabytes {
                return Some(Self::ALL[index]);
            }
            index += 1;
        }
        None
    }

    /// Returns the matching limit, or `None` for an arbitrary byte budget.
    pub(crate) const fn from_bytes(bytes: u64) -> Option<Self> {
        let mut index = 0;
        while index < LIMIT_MEGABYTES.len() {
            if LIMIT_MEGABYTES[index].saturating_mul(megabyte()) == bytes {
                return Some(Self::ALL[index]);
            }
            index += 1;
        }
        None
    }
}

struct CategoryMeta {
    label: &'static str,
    glyph: &'static str,
    accent: &'static str,
}

const CATEGORY_METADATA: [CategoryMeta; 9] = [
    CategoryMeta {
        label: "角色",
        glyph: "角",
        accent: "#305396",
    },
    CategoryMeta {
        label: "武器",
        glyph: "武",
        accent: "#7C4F20",
    },
    CategoryMeta {
        label: "圣遗物",
        glyph: "圣",
        accent: "#6D3B82",
    },
    CategoryMeta {
        label: "材料",
        glyph: "材",
        accent: "#216856",
    },
    CategoryMeta {
        label: "秘境",
        glyph: "秘",
        accent: "#255A75",
    },
    CategoryMeta {
        label: "敌人",
        glyph: "敌",
        accent: "#823434",
    },
    CategoryMeta {
        label: "食物",
        glyph: "食",
        accent: "#7E4F1E",
    },
    CategoryMeta {
        label: "合成",
        glyph: "合",
        accent: "#416327",
    },
    CategoryMeta {
        label: "成就",
        glyph: "成",
        accent: "#765819",
    },
];

/// Identifies the kind of entry an image stands for, used by the placeholder icon.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
pub(crate) enum ImageCategory {
    Character,
    Weapon,
    Artifact,
    Material,
    Domain,
    Enemy,
    Food,
    Craft,
    Achievement,
}

impl ImageCategory {
    const fn meta(self) -> &'static CategoryMeta {
        &CATEGORY_METADATA[self as usize]
    }

    const fn label(self) -> &'static str {
        self.meta().label
    }

    const fn glyph(self) -> &'static str {
        self.meta().glyph
    }

    const fn accent(self) -> &'static str {
        self.meta().accent
    }
}

struct ElementMeta {
    label: &'static str,
    color: &'static str,
}

const ELEMENT_METADATA: [ElementMeta; 8] = [
    ElementMeta {
        label: "火",
        color: "#B83424",
    },
    ElementMeta {
        label: "水",
        color: "#205FA8",
    },
    ElementMeta {
        label: "风",
        color: "#1B6D54",
    },
    ElementMeta {
        label: "雷",
        color: "#69379B",
    },
    ElementMeta {
        label: "草",
        color: "#3B6916",
    },
    ElementMeta {
        label: "冰",
        color: "#1B6B82",
    },
    ElementMeta {
        label: "岩",
        color: "#80570F",
    },
    ElementMeta {
        label: "物理",
        color: "#4B5463",
    },
];

/// Identifies the element an entry belongs to, used by the placeholder icon.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
pub(crate) enum ImageElement {
    Pyro,
    Hydro,
    Anemo,
    Electro,
    Dendro,
    Cryo,
    Geo,
    Physical,
}

impl ImageElement {
    const fn meta(self) -> &'static ElementMeta {
        &ELEMENT_METADATA[self as usize]
    }

    const fn label(self) -> &'static str {
        self.meta().label
    }

    const fn color(self) -> &'static str {
        self.meta().color
    }
}

/// Describes the fallback icon shown when an image cannot be loaded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Placeholder {
    category: ImageCategory,
    element: Option<ImageElement>,
    rarity: Option<u8>,
}

impl Placeholder {
    /// Creates a placeholder for `category` without element or rarity styling.
    pub(crate) const fn new(category: ImageCategory) -> Self {
        Self {
            category,
            element: None,
            rarity: None,
        }
    }

    /// Adds the entry's element accent.
    #[must_use]
    pub(crate) const fn with_element(mut self, element: ImageElement) -> Self {
        self.element = Some(element);
        self
    }

    /// Adds the entry's rarity (1–5); other values are ignored.
    #[must_use]
    pub(crate) const fn with_rarity(mut self, rarity: u8) -> Self {
        self.rarity = if rarity >= 1 && rarity <= 5 {
            Some(rarity)
        } else {
            None
        };
        self
    }

    /// Returns the inline SVG placeholder as a renderable image source.
    pub(crate) fn into_src(self) -> ImageSrc {
        ImageSrc::svg_markup(&self.svg())
    }

    /// Renders the deterministic inline SVG icon.
    fn svg(self) -> String {
        let accent = self
            .element
            .map_or_else(|| self.category.accent(), ImageElement::color);
        let (background, frame) = rarity_palette(self.rarity);
        let mut aria_parts = vec![self.category.label().to_owned()];
        if let Some(rarity) = self.rarity {
            aria_parts.push(format!("{rarity} 星"));
        }
        if let Some(element) = self.element {
            aria_parts.push(element.label().to_owned());
        }
        let aria_label = aria_parts.join(" · ");
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 128 128" role="img" aria-label="{aria_label}"><rect width="128" height="128" fill="{background}"/><rect x="3" y="3" width="122" height="122" rx="10" fill="none" stroke="{frame}" stroke-width="4"/><circle cx="64" cy="64" r="42" fill="{accent}"/><text x="64" y="82" text-anchor="middle" font-family="sans-serif" font-size="52" font-weight="700" fill="#FFFFFF">{glyph}</text></svg>"##,
            glyph = self.category.glyph(),
        )
    }
}

const fn rarity_palette(rarity: Option<u8>) -> (&'static str, &'static str) {
    match rarity {
        Some(1) => ("#3F4856", "#7C8798"),
        Some(2) => ("#215838", "#4F9C6D"),
        Some(3) => ("#244B7E", "#4C7FBF"),
        Some(4) => ("#53337A", "#9B6BC4"),
        Some(_) => ("#6A4B0E", "#C89B3C"),
        None => ("#2E3440", "#566070"),
    }
}

/// Classifies why an image could not be loaded, for diagnostics and short negative caching.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ImageFailure {
    InvalidUrl,
    OriginRejected,
    OriginDisabled,
    Offline,
    Timeout,
    HttpStatus(u16),
    TooLarge,
    Response,
    Client,
    Unsupported,
    Decode,
    CacheWrite,
}

impl ImageFailure {
    /// Returns the stable machine-readable reason code exposed to bridges.
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::InvalidUrl => "invalid_url",
            Self::OriginRejected => "origin_rejected",
            Self::OriginDisabled => "origin_disabled",
            Self::Offline => "offline",
            Self::Timeout => "timeout",
            Self::HttpStatus(404 | 410) => "not_found",
            Self::HttpStatus(_) => "http_status",
            Self::TooLarge => "too_large",
            Self::Response => "response_failed",
            Self::Client => "client_unavailable",
            Self::Unsupported => "unsupported",
            Self::Decode => "decode_failed",
            Self::CacheWrite => "cache_write_failed",
        }
    }

    /// Returns the short negative-cache lifetime in seconds, or `None` when not cacheable.
    const fn negative_ttl(self) -> Option<u64> {
        match self {
            Self::HttpStatus(404 | 410) => Some(NEGATIVE_TTL_NOT_FOUND_SECS),
            Self::HttpStatus(_) => Some(NEGATIVE_TTL_HTTP_SECS),
            Self::Timeout | Self::Offline | Self::Response | Self::Client => {
                Some(NEGATIVE_TTL_NETWORK_SECS)
            }
            Self::Decode | Self::TooLarge => Some(NEGATIVE_TTL_DECODE_SECS),
            Self::InvalidUrl
            | Self::OriginRejected
            | Self::OriginDisabled
            | Self::Unsupported
            | Self::CacheWrite => None,
        }
    }

    const fn from_http(error: HttpError) -> Self {
        match error {
            HttpError::Timeout => Self::Timeout,
            HttpError::Connect => Self::Offline,
            HttpError::Status(status) => Self::HttpStatus(status),
            HttpError::TooLarge { .. } => Self::TooLarge,
            HttpError::Response => Self::Response,
            HttpError::Client => Self::Client,
            HttpError::Unsupported => Self::Unsupported,
        }
    }
}

/// Represents a loaded image: either a file in the disk cache or an inline placeholder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ImageOutcome {
    Cached(PathBuf),
    Placeholder { svg: String, failure: ImageFailure },
}

impl ImageOutcome {
    /// Converts the outcome into the source a view can render.
    pub(crate) fn into_src(self) -> ImageSrc {
        match self {
            Self::Cached(path) => ImageSrc::from(path.to_string_lossy().into_owned()),
            Self::Placeholder { svg, .. } => ImageSrc::svg_markup(&svg),
        }
    }

    /// Returns the cached file, when the image came from disk.
    pub(crate) fn cached_path(&self) -> Option<&Path> {
        match self {
            Self::Cached(path) => Some(path),
            Self::Placeholder { .. } => None,
        }
    }

    /// Reports whether the outcome is the inline placeholder.
    pub(crate) fn is_placeholder(&self) -> bool {
        matches!(self, Self::Placeholder { .. })
    }

    /// Returns the classified failure when the outcome is an inline placeholder.
    pub(crate) const fn failure(&self) -> Option<ImageFailure> {
        match self {
            Self::Placeholder { failure, .. } => Some(*failure),
            Self::Cached(_) => None,
        }
    }
}

/// Provides the runtime image cache; it is cheap to clone and safe to share.
#[derive(Clone)]
pub(crate) struct ImageCache {
    inner: Arc<Inner>,
}

type InflightSignal = Result<(), ImageFailure>;
type InflightReceiver = watch::Receiver<Option<InflightSignal>>;
type InflightSender = watch::Sender<Option<InflightSignal>>;
type InflightMap = HashMap<String, InflightReceiver>;

struct Inner {
    objects: PathBuf,
    index_path: PathBuf,
    origin: OriginPolicy,
    state: Mutex<IndexState>,
    negative: Mutex<HashMap<String, NegativeEntry>>,
    inflight: Mutex<InflightMap>,
    semaphore: Semaphore,
    http: Client,
    #[cfg(test)]
    persist_writes: std::sync::atomic::AtomicUsize,
}

struct IndexState {
    index: IndexFile,
    dirty: bool,
    hits_since_persist: u32,
    dirty_since: Option<Instant>,
}

#[derive(Clone, Copy)]
struct NegativeEntry {
    failure: ImageFailure,
    expires_at: u64,
}

#[derive(Clone, Debug)]
enum OriginPolicy {
    Production,
    Loopback(TrustedOrigin),
    Disabled,
}

impl OriginPolicy {
    fn allows(&self, url: &Url) -> bool {
        match self {
            Self::Production => trusted_official_url(url),
            Self::Loopback(origin) => origin.allows(url) || trusted_official_url(url),
            Self::Disabled => false,
        }
    }

    /// Returns the URL actually requested from the network while the cache key
    /// stays the original official URL.
    ///
    /// The loopback test origin mirrors trusted official HTTPS URLs by path so
    /// real image rendering can be exercised offline without weakening the
    /// production host whitelist: untrusted hosts are still rejected by
    /// [`Self::allows`] before this is called.
    fn request_url(&self, url: &Url) -> String {
        match self {
            Self::Loopback(origin) if !origin.allows(url) => {
                let mut path = url.path().to_owned();
                if let Some(query) = url.query() {
                    path.push('?');
                    path.push_str(query);
                }
                origin.absolute(&path)
            }
            Self::Production | Self::Loopback(_) | Self::Disabled => url.as_str().to_owned(),
        }
    }
}

fn trusted_official_url(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str().is_some_and(is_trusted_host)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexFile {
    #[serde(default = "default_limit_bytes")]
    limit_bytes: u64,
    #[serde(default)]
    entries: BTreeMap<String, CacheEntry>,
}

fn default_limit_bytes() -> u64 {
    CacheLimit::DEFAULT.megabytes().saturating_mul(megabyte())
}

impl Default for IndexFile {
    fn default() -> Self {
        Self {
            limit_bytes: default_limit_bytes(),
            entries: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CacheEntry {
    key: String,
    extension: String,
    bytes: u64,
    #[serde(default)]
    last_accessed: u64,
}

impl CacheEntry {
    fn file_name(&self) -> String {
        format!("{}.{}", self.key, self.extension)
    }
}

#[derive(Clone, Debug)]
struct TrustedOrigin {
    scheme: String,
    host: String,
    port: Option<u16>,
}

impl TrustedOrigin {
    fn from_origin_str(value: &str) -> Option<Self> {
        let url = Url::parse(value.trim()).ok()?;
        if !matches!(url.scheme(), "http" | "https") {
            return None;
        }
        if !url.path().is_empty() && url.path() != "/" {
            return None;
        }
        if url.query().is_some() || url.fragment().is_some() {
            return None;
        }
        let host = url.host_str()?;
        if !is_loopback_host(host) {
            return None;
        }
        Some(Self {
            scheme: url.scheme().to_owned(),
            host: host.to_owned(),
            port: url.port_or_known_default(),
        })
    }

    fn allows(&self, url: &Url) -> bool {
        url.scheme() == self.scheme
            && url.host_str() == Some(self.host.as_str())
            && url.port_or_known_default() == self.port
    }

    fn absolute(&self, path_and_query: &str) -> String {
        let host = if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        let port = self
            .port
            .map_or_else(String::new, |port| format!(":{port}"));
        format!("{}://{host}{port}{path_and_query}", self.scheme)
    }
}

impl ImageCache {
    /// Opens the cache under `<应用数据目录>/image-cache`.
    pub(crate) fn open(app_data: &AppDataDir) -> Self {
        Self::open_configured(app_data, None)
    }

    /// Opens the cache with an explicit origin override used by isolated fixtures.
    /// `None` falls back to `GENSHIN_GO_IMAGE_CACHE_ORIGIN`.
    pub(crate) fn open_configured(app_data: &AppDataDir, origin_override: Option<&str>) -> Self {
        let policy = origin_override.map_or_else(configured_policy, policy_from_value);
        Self::open_with(&app_data.image_cache_dir(), policy, None)
    }

    fn open_with(root: &Path, origin: OriginPolicy, limit_bytes: Option<u64>) -> Self {
        Self::open_with_client(root, origin, limit_bytes, default_http_client())
    }

    /// Opens a loopback-only cache for offline contract tests.
    #[cfg(test)]
    pub(crate) fn open_loopback_for_test(root: &Path, origin: &str) -> Option<Self> {
        let origin = TrustedOrigin::from_origin_str(origin)?;
        Some(Self::open_with(root, OriginPolicy::Loopback(origin), None))
    }

    fn open_with_client(
        root: &Path,
        origin: OriginPolicy,
        limit_bytes: Option<u64>,
        http: Client,
    ) -> Self {
        let index_path = root.join(INDEX_FILE);
        let objects = root.join(OBJECTS_DIR);
        let mut index = read_index(&index_path);
        if let Some(limit_bytes) = limit_bytes {
            index.limit_bytes = limit_bytes;
        }
        index.entries.retain(|_, entry| {
            fs::metadata(objects.join(entry.file_name()))
                .is_ok_and(|metadata| metadata.is_file() && metadata.len() == entry.bytes)
        });
        let limit = index.limit_bytes;
        let removed = evict_entries(&objects, &mut index, limit, None);
        if !removed.is_empty() {
            let _ = persist(&index_path, &index);
        }
        let cache = Self {
            inner: Arc::new(Inner {
                objects,
                index_path,
                origin,
                state: Mutex::new(IndexState {
                    index,
                    dirty: false,
                    hits_since_persist: 0,
                    dirty_since: None,
                }),
                negative: Mutex::new(HashMap::new()),
                inflight: Mutex::new(HashMap::new()),
                semaphore: Semaphore::new(MAX_CONCURRENT_FETCHES),
                http,
                #[cfg(test)]
                persist_writes: std::sync::atomic::AtomicUsize::new(0),
            }),
        };
        remove_files(&removed);
        cache
    }

    /// Returns an already cached file for `url` without consulting the network
    /// origin policy. Local real-time note icons use this so offline startup
    /// keeps showing previously cached official artwork.
    pub(crate) fn cached_path_if_present(&self, url: &str) -> Option<PathBuf> {
        let state = self.inner.state.lock().ok()?;
        let entry = state.index.entries.get(url)?;
        let path = self.inner.objects.join(entry.file_name());
        fs::metadata(&path)
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() == entry.bytes)
            .then_some(path)
    }

    /// Loads `url`, returning a cached file or an inline SVG placeholder.
    pub(crate) async fn load(&self, url: &str, placeholder: Placeholder) -> ImageOutcome {
        let client = self.inner.http.clone();
        self.load_with(url, placeholder, unix_now(), move |url| async move {
            let bytes = client.get(&url, MAX_IMAGE_BYTES).await?;
            if bytes.len() > MAX_IMAGE_BYTES {
                return Err(HttpError::TooLarge {
                    limit: MAX_IMAGE_BYTES,
                });
            }
            Ok(bytes)
        })
        .await
    }

    async fn load_with<F, Fut>(
        &self,
        url: &str,
        placeholder: Placeholder,
        now: u64,
        fetch: F,
    ) -> ImageOutcome
    where
        F: FnOnce(String) -> Fut,
        Fut: Future<Output = Result<Vec<u8>, HttpError>>,
    {
        let Ok(parsed) = Url::parse(url) else {
            log::warn!("图片地址无效[invalid_url]，已使用占位图：{url}");
            return placeholder_outcome(placeholder, ImageFailure::InvalidUrl);
        };
        if !self.inner.allows(&parsed) {
            let failure = match self.inner.origin {
                OriginPolicy::Disabled => ImageFailure::OriginDisabled,
                OriginPolicy::Production | OriginPolicy::Loopback(_) => {
                    ImageFailure::OriginRejected
                }
            };
            log::warn!("图片地址不在允许来源内[{}]，已跳过：{url}", failure.code());
            return placeholder_outcome(placeholder, failure);
        }
        if let Some(path) = self.cache_hit(url, now) {
            return ImageOutcome::Cached(path);
        }
        if let Some(failure) = self.negative_hit(url, now) {
            log::debug!("图片负缓存命中[{}]，继续使用占位图：{url}", failure.code());
            return placeholder_outcome(placeholder, failure);
        }
        let request_url = self.inner.origin.request_url(&parsed);
        let Ok(permit) = self.inner.semaphore.acquire().await else {
            return placeholder_outcome(placeholder, ImageFailure::Response);
        };
        if let Some(path) = self.cache_hit(url, now) {
            return ImageOutcome::Cached(path);
        }
        if let Some(failure) = self.negative_hit(url, now) {
            log::debug!("图片负缓存命中[{}]，继续使用占位图：{url}", failure.code());
            return placeholder_outcome(placeholder, failure);
        }
        match self.begin_fetch(url) {
            FetchRole::Follower(rx) => {
                drop(permit);
                let signal = wait_for_inflight(rx).await;
                if let Some(path) = self.cache_hit(url, now) {
                    return ImageOutcome::Cached(path);
                }
                let failure = match signal {
                    Ok(()) => self
                        .negative_hit(url, now)
                        .unwrap_or(ImageFailure::CacheWrite),
                    Err(failure) => failure,
                };
                placeholder_outcome(placeholder, failure)
            }
            FetchRole::Leader(tx) => {
                let outcome = self
                    .fetch_and_store(url, request_url, placeholder, now, fetch)
                    .await;
                let signal = match &outcome {
                    ImageOutcome::Cached(_) => Ok(()),
                    ImageOutcome::Placeholder { failure, .. } => Err(*failure),
                };
                self.finish_fetch(url, tx, signal);
                outcome
            }
        }
    }

    async fn fetch_and_store<F, Fut>(
        &self,
        url: &str,
        request_url: String,
        placeholder: Placeholder,
        now: u64,
        fetch: F,
    ) -> ImageOutcome
    where
        F: FnOnce(String) -> Fut,
        Fut: Future<Output = Result<Vec<u8>, HttpError>>,
    {
        let bytes = match fetch(request_url).await {
            Ok(bytes) => bytes,
            Err(error) => {
                let failure = ImageFailure::from_http(error);
                self.remember_negative(url, failure, now);
                log::warn!(
                    "图片加载失败[{}]（{error}），已使用占位图：{url}",
                    failure.code()
                );
                return placeholder_outcome(placeholder, failure);
            }
        };
        let Some(extension) = image_extension(&bytes) else {
            let failure = ImageFailure::Decode;
            self.remember_negative(url, failure, now);
            log::warn!("图片内容无法识别[decode_failed]，已使用占位图：{url}");
            return placeholder_outcome(placeholder, failure);
        };
        let limit_bytes = self.limit_bytes();
        if bytes.len() as u64 > limit_bytes {
            let failure = ImageFailure::TooLarge;
            self.remember_negative(url, failure, now);
            log::warn!("图片超过缓存容量上限[too_large]，已使用占位图：{url}");
            return placeholder_outcome(placeholder, failure);
        }
        if let Some(path) = self.cache_hit(url, now) {
            self.clear_negative(url);
            return ImageOutcome::Cached(path);
        }
        if let Some(path) = self.store(url, &bytes, extension, now) {
            self.clear_negative(url);
            ImageOutcome::Cached(path)
        } else {
            log::warn!("图片无法写入缓存[cache_write_failed]，已使用占位图：{url}");
            placeholder_outcome(placeholder, ImageFailure::CacheWrite)
        }
    }

    /// Seeds one cached image for deterministic UI tests without any network.
    #[cfg(test)]
    pub(crate) fn preload_for_test(&self, url: &str, bytes: &[u8]) -> Option<PathBuf> {
        let extension = image_extension(bytes)?;
        self.store(url, bytes, extension, unix_now())
    }

    /// Persists pending cache-hit access timestamps immediately.
    pub(crate) fn flush(&self) -> Result<(), String> {
        let mut state = self
            .inner
            .state
            .lock()
            .map_err(|_| "图片缓存暂不可用".to_owned())?;
        if !state.dirty {
            return Ok(());
        }
        self.inner
            .persist(&state.index)
            .map_err(|_| "无法保存图片缓存索引".to_owned())?;
        state.dirty = false;
        state.hits_since_persist = 0;
        state.dirty_since = None;
        Ok(())
    }

    /// Returns the bytes used by cached images.
    pub(crate) fn used_bytes(&self) -> u64 {
        let Ok(state) = self.inner.state.lock() else {
            return 0;
        };
        total_bytes(&state.index)
    }

    /// Returns the active capacity limit.
    pub(crate) fn limit(&self) -> CacheLimit {
        let Ok(state) = self.inner.state.lock() else {
            return CacheLimit::DEFAULT;
        };
        CacheLimit::from_bytes(state.index.limit_bytes).unwrap_or(CacheLimit::DEFAULT)
    }

    /// Persists a new capacity limit and evicts until the cache fits.
    pub(crate) fn set_limit(&self, limit: CacheLimit) -> Result<(), String> {
        self.set_limit_bytes(limit.megabytes().saturating_mul(megabyte()))
    }

    fn set_limit_bytes(&self, limit_bytes: u64) -> Result<(), String> {
        let mut state = self
            .inner
            .state
            .lock()
            .map_err(|_| "图片设置暂时不可用".to_owned())?;
        let mut candidate = state.index.clone();
        candidate.limit_bytes = limit_bytes;
        let removed = evict_entries(&self.inner.objects, &mut candidate, limit_bytes, None);
        self.commit(&mut state, candidate)
            .map_err(|_| "无法保存图片空间上限".to_owned())?;
        drop(state);
        remove_files(&removed);
        Ok(())
    }

    /// Deletes every cached image and resets the used-space count.
    pub(crate) fn clear(&self) -> Result<(), String> {
        let mut state = self
            .inner
            .state
            .lock()
            .map_err(|_| "图片设置暂时不可用".to_owned())?;
        let mut candidate = state.index.clone();
        candidate.entries.clear();
        let removed = object_files(&self.inner.objects);
        self.commit(&mut state, candidate)
            .map_err(|_| "无法清理图片".to_owned())?;
        drop(state);
        self.clear_all_negative();
        remove_files(&removed);
        Ok(())
    }

    fn commit(&self, state: &mut IndexState, candidate: IndexFile) -> Result<(), String> {
        self.inner.persist(&candidate)?;
        state.index = candidate;
        state.dirty = false;
        state.hits_since_persist = 0;
        state.dirty_since = None;
        Ok(())
    }

    fn cache_hit(&self, url: &str, now: u64) -> Option<PathBuf> {
        let mut state = self.inner.state.lock().ok()?;
        let entry = state.index.entries.get(url)?;
        let path = self.inner.objects.join(entry.file_name());
        let valid = fs::metadata(&path)
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() == entry.bytes);
        if !valid {
            state.index.entries.remove(url);
            if self.inner.persist(&state.index).is_ok() {
                state.dirty = false;
                state.hits_since_persist = 0;
                state.dirty_since = None;
            } else {
                state.dirty = true;
            }
            let _ = fs::remove_file(&path);
            return None;
        }
        if let Some(entry) = state.index.entries.get_mut(url) {
            entry.last_accessed = now;
        }
        state.dirty = true;
        state.hits_since_persist = state.hits_since_persist.saturating_add(1);
        state.dirty_since.get_or_insert_with(Instant::now);
        let should_flush = state.hits_since_persist >= HIT_BATCH_LIMIT
            || state
                .dirty_since
                .is_some_and(|since| since.elapsed() >= HIT_FLUSH_INTERVAL);
        if should_flush {
            match self.inner.persist(&state.index) {
                Ok(()) => {
                    state.dirty = false;
                    state.hits_since_persist = 0;
                    state.dirty_since = None;
                }
                Err(error) => log::warn!("写入图片缓存索引失败：{error}"),
            }
        }
        Some(path)
    }

    fn store(&self, url: &str, bytes: &[u8], extension: &str, now: u64) -> Option<PathBuf> {
        // Serialize object writes with index updates: two rows often request
        // the same icon concurrently, and replacing the same file while the
        // image decoder reads it can fail on Windows. If a concurrent load
        // already stored this URL, reuse that object instead of rewriting it.
        let mut state = self.inner.state.lock().ok()?;
        if let Some(existing) = state.index.entries.get(url) {
            let existing_path = self.inner.objects.join(existing.file_name());
            if existing.bytes == bytes.len() as u64
                && fs::metadata(&existing_path)
                    .is_ok_and(|metadata| metadata.is_file() && metadata.len() == existing.bytes)
            {
                return Some(existing_path);
            }
        }
        let key = cache_key(url);
        let entry = CacheEntry {
            key,
            extension: extension.to_owned(),
            bytes: bytes.len() as u64,
            last_accessed: now,
        };
        let path = self.inner.objects.join(entry.file_name());
        if atomic_write(&path, bytes).is_err() {
            return None;
        }
        let mut candidate = state.index.clone();
        let previous = candidate.entries.insert(url.to_owned(), entry);
        let limit = candidate.limit_bytes;
        let removed = evict_entries(&self.inner.objects, &mut candidate, limit, Some(url));
        if !candidate.entries.contains_key(url) {
            let _ = fs::remove_file(&path);
            return None;
        }
        if self.commit(&mut state, candidate).is_err() {
            let _ = fs::remove_file(&path);
            return None;
        }
        drop(state);
        if let Some(previous) = previous {
            let previous_path = self.inner.objects.join(previous.file_name());
            if previous_path != path {
                let _ = fs::remove_file(previous_path);
            }
        }
        remove_files(&removed);
        Some(path)
    }

    fn limit_bytes(&self) -> u64 {
        self.inner
            .state
            .lock()
            .map_or(0, |state| state.index.limit_bytes)
    }

    fn negative_hit(&self, url: &str, now: u64) -> Option<ImageFailure> {
        let mut negative = match self.inner.negative.lock() {
            Ok(negative) => negative,
            Err(poisoned) => poisoned.into_inner(),
        };
        let entry = *negative.get(url)?;
        if entry.expires_at <= now {
            negative.remove(url);
            return None;
        }
        Some(entry.failure)
    }

    fn remember_negative(&self, url: &str, failure: ImageFailure, now: u64) {
        let Some(ttl) = failure.negative_ttl() else {
            return;
        };
        let expires_at = now.saturating_add(ttl);
        let mut negative = match self.inner.negative.lock() {
            Ok(negative) => negative,
            Err(poisoned) => poisoned.into_inner(),
        };
        negative.retain(|_, entry| entry.expires_at > now);
        if !negative.contains_key(url)
            && negative.len() >= MAX_NEGATIVE_ENTRIES
            && let Some(oldest) = negative
                .iter()
                .min_by_key(|(_, entry)| entry.expires_at)
                .map(|(key, _)| key.clone())
        {
            negative.remove(&oldest);
        }
        negative.insert(
            url.to_owned(),
            NegativeEntry {
                failure,
                expires_at,
            },
        );
    }

    fn clear_negative(&self, url: &str) {
        let mut negative = match self.inner.negative.lock() {
            Ok(negative) => negative,
            Err(poisoned) => poisoned.into_inner(),
        };
        negative.remove(url);
    }

    fn clear_all_negative(&self) {
        let mut negative = match self.inner.negative.lock() {
            Ok(negative) => negative,
            Err(poisoned) => poisoned.into_inner(),
        };
        negative.clear();
    }

    fn begin_fetch(&self, url: &str) -> FetchRole {
        let mut inflight = match self.inner.inflight.lock() {
            Ok(inflight) => inflight,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(rx) = inflight.get(url) {
            if rx.has_changed().is_err() {
                inflight.remove(url);
            } else {
                return FetchRole::Follower(rx.clone());
            }
        }
        let (tx, rx) = watch::channel(None);
        inflight.insert(url.to_owned(), rx);
        FetchRole::Leader(tx)
    }

    fn finish_fetch(&self, url: &str, tx: InflightSender, signal: InflightSignal) {
        let _ = tx.send(Some(signal));
        drop(tx);
        let mut inflight = match self.inner.inflight.lock() {
            Ok(inflight) => inflight,
            Err(poisoned) => poisoned.into_inner(),
        };
        inflight.remove(url);
    }
}

enum FetchRole {
    Leader(InflightSender),
    Follower(InflightReceiver),
}

async fn wait_for_inflight(mut rx: InflightReceiver) -> InflightSignal {
    loop {
        let current = *rx.borrow();
        if let Some(result) = current {
            return result;
        }
        if rx.changed().await.is_err() {
            return Err(ImageFailure::Response);
        }
    }
}

impl Inner {
    fn allows(&self, url: &Url) -> bool {
        self.origin.allows(url)
    }

    fn persist(&self, index: &IndexFile) -> Result<(), String> {
        #[cfg(test)]
        self.persist_writes
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        persist(&self.index_path, index)
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        let Ok(state) = self.state.lock() else {
            return;
        };
        if state.dirty
            && let Err(error) = self.persist(&state.index)
        {
            log::warn!("退出时保存图片缓存索引失败：{error}");
        }
    }
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "::1" | "[::1]" | "localhost")
}

pub(crate) fn is_trusted_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    TRUSTED_HOST_SUFFIXES
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

fn configured_policy() -> OriginPolicy {
    std::env::var("GENSHIN_GO_IMAGE_CACHE_ORIGIN")
        .map_or(OriginPolicy::Production, |value| policy_from_value(&value))
}

fn policy_from_value(value: &str) -> OriginPolicy {
    let value = value.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("off") || value.eq_ignore_ascii_case("none") {
        return OriginPolicy::Disabled;
    }
    TrustedOrigin::from_origin_str(value).map_or(OriginPolicy::Disabled, OriginPolicy::Loopback)
}

fn placeholder_outcome(placeholder: Placeholder, failure: ImageFailure) -> ImageOutcome {
    ImageOutcome::Placeholder {
        svg: placeholder.svg(),
        failure,
    }
}

const fn megabyte() -> u64 {
    1024 * 1024
}

fn cache_key(url: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(url.as_bytes());
    crate::hex::encode_lower(&hasher.finalize())
}

fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    let extension = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpg"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "gif"
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "webp"
    } else {
        return None;
    };
    match nsh_core::image::Natural::of(bytes) {
        Some(nsh_core::image::Natural::Pixels(width, height)) if width > 0 && height > 0 => {
            Some(extension)
        }
        _ => None,
    }
}

fn read_index(path: &Path) -> IndexFile {
    let Ok(bytes) = fs::read(path) else {
        return IndexFile::default();
    };
    let Ok(mut index) = serde_json::from_slice::<IndexFile>(&bytes) else {
        return IndexFile::default();
    };
    if index.limit_bytes == 0 || index.limit_bytes > 4 * 1024 * megabyte() {
        index.limit_bytes = CacheLimit::DEFAULT.megabytes().saturating_mul(megabyte());
    }
    index.entries.retain(|url, entry| {
        entry.bytes > 0
            && entry.key == cache_key(url)
            && IMAGE_EXTENSIONS.contains(&entry.extension.as_str())
    });
    index
}

fn persist(path: &Path, index: &IndexFile) -> Result<(), String> {
    let bytes =
        serde_json::to_vec(index).map_err(|error| format!("序列化图片缓存索引失败：{error}"))?;
    atomic_write(path, &bytes)
}

/// Removes least-recently-used entries until the cache fits `limit_bytes`,
/// returning the files that the caller should delete after persistence.
/// `protect` keeps the entry just written from evicting itself on a time tie.
fn evict_entries(
    objects: &Path,
    index: &mut IndexFile,
    limit_bytes: u64,
    protect: Option<&str>,
) -> Vec<PathBuf> {
    let mut removed = Vec::new();
    while total_bytes(index) > limit_bytes {
        let victim = index
            .entries
            .iter()
            .filter(|(url, _)| protect != Some(url.as_str()))
            .min_by(|(left_url, left), (right_url, right)| {
                left.last_accessed
                    .cmp(&right.last_accessed)
                    .then_with(|| left_url.cmp(right_url))
            })
            .map(|(url, _)| url.clone());
        let Some(url) = victim else {
            break;
        };
        if let Some(entry) = index.entries.remove(&url) {
            removed.push(objects.join(entry.file_name()));
        }
    }
    removed
}

fn object_files(objects: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(objects) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    files
}

fn remove_files(paths: &[PathBuf]) {
    for path in paths {
        let _ = fs::remove_file(path);
    }
}

fn total_bytes(index: &IndexFile) -> u64 {
    index.entries.values().map(|entry| entry.bytes).sum()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn default_http_client() -> Client {
    Client::new(HttpConfig {
        user_agent: "Genshin-Go".to_owned(),
        redirect_limit: 0,
        connect_timeout: Duration::from_secs(5),
        timeout: Some(Duration::from_secs(10)),
        proxy: None,
        proxy_fallback: true,
    })
}

#[cfg(all(test, target_os = "windows"))]
mod tests;
