//! Trusted, on-demand image loading with a bounded on-disk LRU cache.
//!
//! Only HTTPS images on trusted `MiHoYo` CDN hosts are fetched. Tests may point
//! `GENSHIN_GO_IMAGE_CACHE_ORIGIN` at a loopback origin, which replaces the
//! production whitelist. Every failure (unsupported URL, network error, bad
//! payload or cache write) silently becomes an inline SVG placeholder so the
//! interface never shows cache or loading internals.

#![expect(dead_code, reason = "游戏资料库与系统设置任务将依次接入该图片缓存服务")]

use crate::local_db::{AppDataDir, atomic_write};
use genshin_go_core::http::{Client, Config as HttpConfig, Error as HttpError, Transport};
use nsh_core::element::ImageSrc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    future::Future,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use url::Url;

const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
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

/// Represents a loaded image: either a file in the disk cache or an inline placeholder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ImageOutcome {
    Cached(PathBuf),
    Placeholder(String),
}

impl ImageOutcome {
    /// Converts the outcome into the source a view can render.
    pub(crate) fn into_src(self) -> ImageSrc {
        match self {
            Self::Cached(path) => ImageSrc::from(path.to_string_lossy().into_owned()),
            Self::Placeholder(svg) => ImageSrc::svg_markup(&svg),
        }
    }

    /// Returns the cached file, when the image came from disk.
    pub(crate) fn cached_path(&self) -> Option<&Path> {
        match self {
            Self::Cached(path) => Some(path),
            Self::Placeholder(_) => None,
        }
    }

    /// Reports whether the outcome is the inline placeholder.
    pub(crate) fn is_placeholder(&self) -> bool {
        matches!(self, Self::Placeholder(_))
    }
}

/// Provides the runtime image cache; it is cheap to clone and safe to share.
#[derive(Clone)]
pub(crate) struct ImageCache {
    inner: Arc<Inner>,
}

struct Inner {
    objects: PathBuf,
    index_path: PathBuf,
    origin: OriginPolicy,
    state: Mutex<IndexFile>,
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
            Self::Production => {
                url.scheme() == "https" && url.host_str().is_some_and(is_trusted_host)
            }
            Self::Loopback(origin) => origin.allows(url),
            Self::Disabled => false,
        }
    }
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
}

impl ImageCache {
    /// Opens the cache under `<应用数据目录>/image-cache`.
    pub(crate) fn open(app_data: &AppDataDir) -> Self {
        Self::open_with(&app_data.image_cache_dir(), configured_policy(), None)
    }

    fn open_with(root: &Path, origin: OriginPolicy, limit_bytes: Option<u64>) -> Self {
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
                state: Mutex::new(index),
            }),
        };
        remove_files(&removed);
        cache
    }

    /// Loads `url`, returning a cached file or an inline SVG placeholder.
    pub(crate) async fn load(&self, url: &str, placeholder: Placeholder) -> ImageOutcome {
        self.load_with(url, placeholder, unix_now(), fetch_url)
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
            log::warn!("图片地址无效，改用占位图：{url}");
            return placeholder_outcome(placeholder);
        };
        if !self.inner.allows(&parsed) {
            log::warn!("图片地址不在官方白名单内，已跳过：{url}");
            return placeholder_outcome(placeholder);
        }
        if let Some(path) = self.cache_hit(url, now) {
            return ImageOutcome::Cached(path);
        }
        let limit_bytes = self.limit_bytes();
        let bytes = match fetch(url.to_owned()).await {
            Ok(bytes) => bytes,
            Err(error) => {
                log::warn!("图片加载失败（{error}），改用占位图：{url}");
                return placeholder_outcome(placeholder);
            }
        };
        let Some(extension) = image_extension(&bytes) else {
            log::warn!("图片内容无法识别，改用占位图：{url}");
            return placeholder_outcome(placeholder);
        };
        if bytes.len() as u64 > limit_bytes {
            log::warn!("图片超过缓存容量上限，改用占位图：{url}");
            return placeholder_outcome(placeholder);
        }
        if let Some(path) = self.cache_hit(url, now) {
            return ImageOutcome::Cached(path);
        }
        if let Some(path) = self.store(url, &bytes, extension, now) {
            ImageOutcome::Cached(path)
        } else {
            log::warn!("图片无法写入缓存，改用占位图：{url}");
            placeholder_outcome(placeholder)
        }
    }

    /// Seeds one cached image for deterministic UI tests without any network.
    #[cfg(test)]
    pub(crate) fn preload_for_test(&self, url: &str, bytes: &[u8]) -> Option<PathBuf> {
        let extension = image_extension(bytes)?;
        self.store(url, bytes, extension, unix_now())
    }

    /// Returns the bytes used by cached images.
    pub(crate) fn used_bytes(&self) -> u64 {
        let Ok(state) = self.inner.state.lock() else {
            return 0;
        };
        total_bytes(&state)
    }

    /// Returns the active capacity limit.
    pub(crate) fn limit(&self) -> CacheLimit {
        let Ok(state) = self.inner.state.lock() else {
            return CacheLimit::DEFAULT;
        };
        CacheLimit::from_bytes(state.limit_bytes).unwrap_or(CacheLimit::DEFAULT)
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
        let mut candidate = state.clone();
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
        let mut candidate = state.clone();
        candidate.entries.clear();
        let removed = object_files(&self.inner.objects);
        self.commit(&mut state, candidate)
            .map_err(|_| "无法清理图片".to_owned())?;
        drop(state);
        remove_files(&removed);
        Ok(())
    }

    fn commit(&self, state: &mut IndexFile, candidate: IndexFile) -> Result<(), String> {
        persist(&self.inner.index_path, &candidate)?;
        *state = candidate;
        Ok(())
    }

    fn cache_hit(&self, url: &str, now: u64) -> Option<PathBuf> {
        let mut state = self.inner.state.lock().ok()?;
        let entry = state.entries.get(url)?;
        let path = self.inner.objects.join(entry.file_name());
        let valid = fs::metadata(&path)
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() == entry.bytes);
        if !valid {
            state.entries.remove(url);
            let _ = persist(&self.inner.index_path, &state);
            let _ = fs::remove_file(&path);
            return None;
        }
        if let Some(entry) = state.entries.get_mut(url) {
            entry.last_accessed = now;
        }
        let _ = persist(&self.inner.index_path, &state);
        Some(path)
    }

    fn store(&self, url: &str, bytes: &[u8], extension: &str, now: u64) -> Option<PathBuf> {
        // Serialize object writes with index updates: two rows often request
        // the same icon concurrently, and replacing the same file while the
        // image decoder reads it can fail on Windows. If a concurrent load
        // already stored this URL, reuse that object instead of rewriting it.
        let mut state = self.inner.state.lock().ok()?;
        if let Some(existing) = state.entries.get(url) {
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
        let mut candidate = state.clone();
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
        self.inner.state.lock().map_or(0, |state| state.limit_bytes)
    }
}

impl Inner {
    fn allows(&self, url: &Url) -> bool {
        self.origin.allows(url)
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

fn placeholder_outcome(placeholder: Placeholder) -> ImageOutcome {
    ImageOutcome::Placeholder(placeholder.svg())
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

async fn fetch_url(url: String) -> Result<Vec<u8>, HttpError> {
    let client = Client::new(HttpConfig {
        user_agent: "Genshin-Go".to_owned(),
        redirect_limit: 0,
        connect_timeout: std::time::Duration::from_secs(8),
        timeout: Some(std::time::Duration::from_secs(15)),
    });
    let bytes = client.get(&url, MAX_IMAGE_BYTES).await?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(HttpError::TooLarge {
            limit: MAX_IMAGE_BYTES,
        });
    }
    Ok(bytes)
}

#[cfg(all(test, target_os = "windows"))]
mod tests;
