use futures_util::{StreamExt, stream};
use prost::Message;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    future::Future,
    io::{Read, SeekFrom},
    path::Path,
    pin::Pin,
    time::Duration,
};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

const BRANCHES: &str = "https://hyp-api.mihoyo.com/hyp/hyp-connect/api/getGameBranches?launcher_id=jGHBHlcOq1&game_ids%5B%5D=1Z8W5NHUQb";
const BUILD: &str = "https://api-takumi.mihoyo.com/downloader/sophon_chunk/api/getBuild";
const PATCH_BUILD: &str = "https://api-takumi.mihoyo.com/downloader/sophon_chunk/api/getPatchBuild";
const MANIFEST_LIMIT: u64 = 64 * 1024 * 1024;
const CHUNK_LIMIT: u64 = 16 * 1024 * 1024;
const CONCURRENCY: usize = 12;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
/// Maximum silence between response bytes, not a cap on the whole response.
const READ_IDLE_TIMEOUT: Duration = Duration::from_secs(25);

#[derive(Deserialize)]
struct Response<T> {
    retcode: i32,
    message: String,
    data: Option<T>,
}

#[derive(Deserialize)]
struct Branches {
    game_branches: Vec<Game>,
}

#[derive(Deserialize)]
struct Game {
    #[serde(rename = "game")]
    identity: GameEntry,
    main: Branch,
    #[serde(default)]
    pre_download: Option<Branch>,
}

#[derive(Deserialize)]
struct GameEntry {
    id: String,
    biz: String,
}

#[derive(Deserialize)]
struct Branch {
    #[serde(rename = "branch")]
    name: String,
    package_id: String,
    password: String,
    tag: String,
}

/// Official release branch plus the optional early pre-download branch.
pub(crate) struct Releases {
    pub(crate) main: Release,
    pub(crate) pre_download: Option<Release>,
}

/// Official release channel shared by full and incremental downloads.
#[derive(Clone)]
pub(crate) struct Release {
    pub(super) branch: String,
    pub(super) package_id: String,
    pub(super) password: String,
    pub(crate) tag: String,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Build {
    pub(crate) tag: String,
    #[serde(rename = "build_id")]
    id: String,
    pub(crate) manifests: Vec<Category>,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Category {
    pub(crate) matching_field: String,
    manifest: ManifestId,
    manifest_download: Download,
    chunk_download: Download,
}

#[derive(Deserialize, Serialize)]
struct Download {
    url_prefix: String,
    url_suffix: String,
    compression: u32,
    encryption: u32,
}

impl Download {
    fn url(&self, id: &str) -> Result<Url, String> {
        self.url_with_compression(id, 1)
    }

    /// Builds a CDN URL for a resource that must use `compression` (0 raw, 1 zstd).
    fn url_with_compression(&self, id: &str, compression: u32) -> Result<Url, String> {
        let valid_id = !id.is_empty()
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        if !valid_id || self.compression != compression || self.encryption != 0 {
            return Err("官方资源使用了未知的 Sophon 下载格式".into());
        }
        let url = Url::parse(&format!("{}/{id}{}", self.url_prefix, self.url_suffix))
            .map_err(|error| error.to_string())?;
        if url.scheme() != "https"
            || url.host_str() != Some("autopatchcn.yuanshen.com")
            || !url.path().starts_with("/client_app/sophon/")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
        {
            return Err("官方资源地址不在国服 Sophon CDN 上".into());
        }
        Ok(url)
    }
}

#[derive(Deserialize, Serialize)]
struct ManifestId {
    id: String,
    checksum: String,
    compressed_size: String,
    uncompressed_size: String,
}

#[derive(Message)]
pub(crate) struct Manifest {
    #[prost(message, repeated, tag = "1")]
    pub(crate) assets: Vec<Asset>,
}

#[derive(Message)]
pub(crate) struct Asset {
    #[prost(string, tag = "1")]
    pub(crate) path: String,
    #[prost(message, repeated, tag = "2")]
    pub(crate) chunks: Vec<Chunk>,
    #[prost(bool, tag = "3")]
    pub(crate) directory: bool,
    #[prost(uint64, tag = "4")]
    pub(crate) size: u64,
    #[prost(string, tag = "5")]
    pub(crate) md5: String,
}

#[derive(Message)]
pub(crate) struct Chunk {
    #[prost(string, tag = "1")]
    pub(crate) id: String,
    #[prost(string, tag = "2")]
    pub(crate) md5: String,
    #[prost(uint64, tag = "3")]
    pub(crate) offset: u64,
    #[prost(uint64, tag = "4")]
    pub(crate) compressed_size: u64,
    #[prost(uint64, tag = "5")]
    pub(crate) size: u64,
}

/// Outcome of a resumable file transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileDownload {
    /// Every byte was written to the partial path.
    Complete,
    /// The transfer stopped at a chunk boundary and kept its partial bytes.
    Paused,
}

/// Fetch primitive used by the official downloader.
pub(crate) trait Transfer {
    /// Reads at most `limit` bytes from `url`, returning a displayable error.
    fn get<'a>(
        &'a self,
        url: &'a Url,
        limit: u64,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + 'a>>;

    /// Sends an empty POST to `url` and reads at most `limit` response bytes.
    fn post<'a>(
        &'a self,
        url: &'a Url,
        limit: u64,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + 'a>> {
        let _ = (url, limit);
        Box::pin(async { Err("当前下载通道不支持官方增量清单请求".into()) })
    }

    /// Streams `url` into `partial`, staying within `limit` bytes.
    ///
    /// Implementations may reuse bytes already present in `partial`. A
    /// `Paused` result keeps those bytes for the next call; an error may also
    /// leave a partial file that the caller can either resume or discard.
    fn get_file<'a>(
        &'a self,
        url: &'a Url,
        partial: &'a Path,
        limit: u64,
        paused: &'a (dyn Fn() -> bool + Sync),
    ) -> Pin<Box<dyn Future<Output = Result<FileDownload, String>> + 'a>> {
        Box::pin(async move {
            if paused() {
                return Ok(FileDownload::Paused);
            }
            let bytes = self.get(url, limit).await?;
            if bytes.len() as u64 > limit {
                return Err("下载内容超出清单声明的大小".into());
            }
            tokio::fs::write(partial, &bytes)
                .await
                .map_err(|error| error.to_string())?;
            Ok(FileDownload::Complete)
        })
    }
}

/// Production HTTP transport for the official Sophon CDN.
pub(crate) struct HttpTransfer {
    client: Client,
}

impl HttpTransfer {
    /// Builds the no-redirect client with bounded connect and read-idle waits.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_timeouts(CONNECT_TIMEOUT, READ_IDLE_TIMEOUT)
    }

    /// Builds the HTTP client with explicit connect and read-idle timeouts.
    fn with_timeouts(connect: Duration, read_idle: Duration) -> Result<Self, String> {
        Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(connect)
            .read_timeout(read_idle)
            .build()
            .map(|client| Self { client })
            .map_err(|error| error.to_string())
    }
}

impl Transfer for HttpTransfer {
    fn get<'a>(
        &'a self,
        url: &'a Url,
        limit: u64,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + 'a>> {
        Box::pin(get_http(&self.client, url, limit))
    }

    fn post<'a>(
        &'a self,
        url: &'a Url,
        limit: u64,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + 'a>> {
        Box::pin(post_http(&self.client, url, limit))
    }

    fn get_file<'a>(
        &'a self,
        url: &'a Url,
        partial: &'a Path,
        limit: u64,
        paused: &'a (dyn Fn() -> bool + Sync),
    ) -> Pin<Box<dyn Future<Output = Result<FileDownload, String>> + 'a>> {
        Box::pin(download_http(&self.client, url, partial, limit, paused))
    }
}

const RETRY_DELAYS: [u64; 4] = [500, 2_000, 5_000, 10_000];

async fn get_http(client: &Client, url: &Url, limit: u64) -> Result<Vec<u8>, String> {
    for (attempt, delay) in RETRY_DELAYS.iter().copied().chain(Some(0)).enumerate() {
        match get_once(client, url, limit).await {
            Ok(Some(bytes)) => return Ok(bytes),
            Ok(None) => return Err("下载内容超出清单声明的大小".into()),
            Err(error) => {
                if !retryable_http_error(&error) || attempt == RETRY_DELAYS.len() {
                    return Err(display_http_error(error));
                }
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
        }
    }
    Err("无法下载官方资源".into())
}

async fn post_http(client: &Client, url: &Url, limit: u64) -> Result<Vec<u8>, String> {
    for (attempt, delay) in RETRY_DELAYS.iter().copied().chain(Some(0)).enumerate() {
        match post_once(client, url, limit).await {
            Ok(Some(bytes)) => return Ok(bytes),
            Ok(None) => return Err("官方清单响应超出支持的大小".into()),
            Err(error) => {
                if !retryable_http_error(&error) || attempt == RETRY_DELAYS.len() {
                    return Err(display_http_error(error));
                }
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
        }
    }
    Err("无法请求官方增量清单".into())
}

fn retryable_http_error(error: &reqwest::Error) -> bool {
    error.is_timeout()
        || error.is_connect()
        || error.is_body()
        || error.is_decode()
        || error
            .status()
            .is_some_and(|status| status.as_u16() == 429 || status.is_server_error())
}

fn display_http_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "下载超时：长时间未收到响应数据".into()
    } else {
        error.without_url().to_string()
    }
}

async fn post_once(
    client: &Client,
    url: &Url,
    limit: u64,
) -> Result<Option<Vec<u8>>, reqwest::Error> {
    let mut response = client.post(url.clone()).send().await?.error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() as u64 + chunk.len() as u64 > limit {
            return Ok(None);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(Some(bytes))
}

async fn get_once(
    client: &Client,
    url: &Url,
    limit: u64,
) -> Result<Option<Vec<u8>>, reqwest::Error> {
    let mut response = client.get(url.clone()).send().await?.error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() as u64 + chunk.len() as u64 > limit {
            return Ok(None);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(Some(bytes))
}

enum FileFetchError {
    Http(reqwest::Error),
    TooLarge,
    InvalidRange,
    Io(String),
}

impl FileFetchError {
    fn retryable(&self) -> bool {
        matches!(self, Self::Http(error) if retryable_http_error(error))
    }

    fn into_message(self) -> String {
        match self {
            Self::Http(error) => display_http_error(error),
            Self::TooLarge => "下载内容超出清单声明的大小".into(),
            Self::InvalidRange => "服务器返回的断点续传范围无效".into(),
            Self::Io(error) => error,
        }
    }
}

fn content_range_start(value: &str) -> Option<u64> {
    let rest = value.strip_prefix("bytes ")?;
    let (span, _) = rest.split_once('/')?;
    let (start, _) = span.split_once('-')?;
    start.parse().ok()
}

async fn download_http(
    client: &Client,
    url: &Url,
    partial: &Path,
    limit: u64,
    paused: &(dyn Fn() -> bool + Sync),
) -> Result<FileDownload, String> {
    for (attempt, delay) in RETRY_DELAYS.iter().copied().chain(Some(0)).enumerate() {
        match download_once(client, url, partial, limit, paused).await {
            Ok(outcome) => return Ok(outcome),
            Err(error) => {
                if !error.retryable() || attempt == RETRY_DELAYS.len() {
                    return Err(error.into_message());
                }
                if paused() {
                    return Ok(FileDownload::Paused);
                }
                tokio::time::sleep(Duration::from_millis(delay)).await;
                if paused() {
                    return Ok(FileDownload::Paused);
                }
            }
        }
    }
    Err("无法下载官方资源".into())
}

async fn download_once(
    client: &Client,
    url: &Url,
    partial: &Path,
    limit: u64,
    paused: &(dyn Fn() -> bool + Sync),
) -> Result<FileDownload, FileFetchError> {
    let offset = match tokio::fs::metadata(partial).await {
        Ok(metadata) => metadata.len(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
        Err(error) => return Err(FileFetchError::Io(error.to_string())),
    };
    if offset > limit {
        let _ = tokio::fs::remove_file(partial).await;
        return Err(FileFetchError::TooLarge);
    }
    if offset == limit {
        return Ok(FileDownload::Complete);
    }

    let mut request = client.get(url.clone());
    if offset > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={offset}-"));
    }
    let response = request
        .send()
        .await
        .map_err(FileFetchError::Http)?
        .error_for_status()
        .map_err(FileFetchError::Http)?;
    let append = if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
        let start = response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .and_then(content_range_start);
        if offset == 0 || start != Some(offset) {
            return Err(FileFetchError::InvalidRange);
        }
        true
    } else {
        false
    };

    let file = if append {
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .open(partial)
            .await
            .map_err(|error| FileFetchError::Io(error.to_string()))?;
        file.seek(SeekFrom::Start(offset))
            .await
            .map_err(|error| FileFetchError::Io(error.to_string()))?;
        file
    } else {
        tokio::fs::File::create(partial)
            .await
            .map_err(|error| FileFetchError::Io(error.to_string()))?
    };
    let mut writer = tokio::io::BufWriter::with_capacity(1024 * 1024, file);
    let mut written = if append { offset } else { 0 };
    let mut response = response;
    loop {
        if paused() {
            writer
                .flush()
                .await
                .map_err(|error| FileFetchError::Io(error.to_string()))?;
            return Ok(FileDownload::Paused);
        }
        let Some(chunk) = response.chunk().await.map_err(FileFetchError::Http)? else {
            break;
        };
        let next = written.checked_add(chunk.len() as u64);
        if next.is_none_or(|next| next > limit) {
            drop(writer);
            let _ = tokio::fs::remove_file(partial).await;
            return Err(FileFetchError::TooLarge);
        }
        writer
            .write_all(&chunk)
            .await
            .map_err(|error| FileFetchError::Io(error.to_string()))?;
        written = next.unwrap_or(written);
    }
    writer
        .flush()
        .await
        .map_err(|error| FileFetchError::Io(error.to_string()))?;
    Ok(FileDownload::Complete)
}

async fn api<T: DeserializeOwned>(transfer: &dyn Transfer, url: &Url) -> Result<T, String> {
    let bytes = transfer.get(url, 2 * 1024 * 1024).await?;
    let response: Response<T> =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if response.retcode != 0 {
        return Err(format!(
            "官方清单服务返回 {}：{}",
            response.retcode, response.message
        ));
    }
    response
        .data
        .ok_or_else(|| "官方清单服务没有返回数据".into())
}

/// Reads both official branches published for the mainland official server.
pub(crate) async fn releases(transfer: &dyn Transfer) -> Result<Releases, String> {
    let url = Url::parse(BRANCHES).map_err(|error| error.to_string())?;
    let branches: Branches = api(transfer, &url).await?;
    let game = branches
        .game_branches
        .into_iter()
        .find(|game| game.identity.id == "1Z8W5NHUQb" && game.identity.biz == "hk4e_cn")
        .ok_or("官方清单未返回国服官服分支")?;
    if game.main.name != "main" {
        return Err("官方清单未返回国服官服正式分支".into());
    }
    let release = |branch: Branch| Release {
        branch: branch.name,
        package_id: branch.package_id,
        password: branch.password,
        tag: branch.tag,
    };
    Ok(Releases {
        main: release(game.main),
        pre_download: game.pre_download.map(release),
    })
}

pub(super) async fn release(transfer: &dyn Transfer) -> Result<Release, String> {
    Ok(releases(transfer).await?.main)
}

pub(crate) async fn latest(transfer: &dyn Transfer) -> Result<Build, String> {
    let release = release(transfer).await?;
    let url = Url::parse_with_params(
        BUILD,
        [
            ("package_id", release.package_id.as_str()),
            ("branch", release.branch.as_str()),
            ("password", release.password.as_str()),
            ("tag", release.tag.as_str()),
        ],
    )
    .map_err(|error| error.to_string())?;
    let mut build: Build = api(transfer, &url).await?;
    if build.tag != release.tag {
        return Err("国服官服分支与构建的版本不一致".into());
    }
    build
        .manifests
        .retain(|category| matches!(category.matching_field.as_str(), "game" | "zh-cn"));
    build.validate()?;
    Ok(build)
}

impl Build {
    pub(super) fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.tag.split('.').count() != 3
            || self.tag.split('.').any(|part| part.parse::<u32>().is_err())
            || self.manifests.len() != 2
            || !self
                .manifests
                .iter()
                .any(|category| category.matching_field == "game")
            || !self
                .manifests
                .iter()
                .any(|category| category.matching_field == "zh-cn")
        {
            return Err("官方构建缺少可用的版本、游戏资源或中文语音".into());
        }
        Ok(())
    }
}

impl Category {
    pub(crate) async fn fetch_manifest(&self, transfer: &dyn Transfer) -> Result<Vec<u8>, String> {
        let url = self.manifest_download.url(&self.manifest.id)?;
        let limit = declared_size(&self.manifest.compressed_size, MANIFEST_LIMIT)?;
        transfer.get(&url, limit).await
    }

    pub(crate) fn decode_manifest(&self, compressed: &[u8]) -> Result<Manifest, String> {
        let compressed_size = declared_size(&self.manifest.compressed_size, MANIFEST_LIMIT)?;
        let size = declared_size(&self.manifest.uncompressed_size, MANIFEST_LIMIT)?;
        let bytes = unpack(compressed, compressed_size, size, &self.manifest.checksum)?;
        Manifest::decode(bytes.as_slice()).map_err(|error| error.to_string())
    }

    pub(crate) fn download_chunks<'a>(
        &'a self,
        transfer: &'a dyn Transfer,
        chunks: &'a [Chunk],
    ) -> impl futures_util::Stream<Item = Result<Vec<u8>, String>> + 'a {
        stream::iter(chunks)
            .map(move |chunk| async move {
                let url = self.chunk_download.url(&chunk.id)?;
                let compressed = transfer.get(&url, chunk.compressed_size).await?;
                unpack(&compressed, chunk.compressed_size, chunk.size, &chunk.md5)
                    .map_err(|error| format!("资源分块 {}：{error}", chunk.id))
            })
            .buffered(CONCURRENCY)
    }
}

/// Patch-mode build returned by `getPatchBuild`.
#[derive(Deserialize)]
pub(crate) struct PatchBuild {
    pub(crate) tag: String,
    #[serde(rename = "build_id")]
    pub(crate) id: String,
    pub(crate) manifests: Vec<PatchCategory>,
}

/// One resource category of a patch build.
#[derive(Deserialize)]
pub(crate) struct PatchCategory {
    pub(crate) matching_field: String,
    manifest: ManifestId,
    manifest_download: Download,
    diff_download: Download,
    #[serde(default)]
    stats: std::collections::BTreeMap<String, serde_json::Value>,
}

impl PatchBuild {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.tag.split('.').count() != 3
            || self.tag.split('.').any(|part| part.parse::<u32>().is_err())
            || self.manifests.is_empty()
            || self
                .manifests
                .iter()
                .any(|category| !matches!(category.matching_field.as_str(), "game" | "zh-cn"))
            || self.manifests.len()
                != self
                    .manifests
                    .iter()
                    .map(|category| category.matching_field.as_str())
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
        {
            return Err("官方增量构建缺少可用的版本或资源清单".into());
        }
        Ok(())
    }

    pub(crate) fn category(&self, matching_field: &str) -> Option<&PatchCategory> {
        self.manifests
            .iter()
            .find(|category| category.matching_field == matching_field)
    }
}

impl PatchCategory {
    /// Reports whether the official service may publish a diff from `tag`.
    ///
    /// Empty stats mean the field was omitted, so the manifest decides.
    pub(crate) fn might_have_diff_from(&self, tag: &str) -> bool {
        self.stats.is_empty() || self.stats.contains_key(tag)
    }

    pub(crate) async fn fetch_manifest(&self, transfer: &dyn Transfer) -> Result<Vec<u8>, String> {
        let url = self.manifest_download.url(&self.manifest.id)?;
        let limit = declared_size(&self.manifest.compressed_size, MANIFEST_LIMIT)?;
        transfer.get(&url, limit).await
    }

    pub(crate) fn decode_manifest(&self, compressed: &[u8]) -> Result<PatchManifest, String> {
        let compressed_size = declared_size(&self.manifest.compressed_size, MANIFEST_LIMIT)?;
        let size = declared_size(&self.manifest.uncompressed_size, MANIFEST_LIMIT)?;
        let bytes = unpack(compressed, compressed_size, size, &self.manifest.checksum)?;
        PatchManifest::decode(bytes.as_slice()).map_err(|error| error.to_string())
    }

    /// Builds the raw CDN URL of one diff bundle.
    pub(crate) fn diff_url(&self, id: &str) -> Result<Url, String> {
        self.diff_download.url_with_compression(id, 0)
    }
}

#[derive(Message)]
pub(crate) struct PatchManifest {
    #[prost(message, repeated, tag = "1")]
    pub(crate) files: Vec<PatchFile>,
    #[prost(message, repeated, tag = "2")]
    pub(crate) delete_tags: Vec<DeleteTag>,
    #[prost(int32, tag = "3")]
    pub(crate) patch_mode: i32,
}

#[derive(Message)]
pub(crate) struct PatchFile {
    #[prost(string, tag = "1")]
    pub(crate) path: String,
    #[prost(uint64, tag = "2")]
    pub(crate) size: u64,
    #[prost(string, tag = "3")]
    pub(crate) md5: String,
    #[prost(message, repeated, tag = "4")]
    pub(crate) diffs: Vec<DiffInfo>,
}

#[derive(Message)]
pub(crate) struct DiffInfo {
    #[prost(string, tag = "1")]
    pub(crate) tag: String,
    #[prost(message, tag = "2")]
    pub(crate) diff: Option<DiffFile>,
}

#[derive(Message)]
pub(crate) struct DiffFile {
    #[prost(string, tag = "1")]
    pub(crate) id: String,
    #[prost(string, tag = "2")]
    pub(crate) tag: String,
    #[prost(string, tag = "3")]
    pub(crate) build_id: String,
    #[prost(uint64, tag = "4")]
    pub(crate) bundle_size: u64,
    #[prost(string, tag = "5")]
    pub(crate) bundle_md5: String,
    #[prost(uint64, tag = "6")]
    pub(crate) offset: u64,
    #[prost(uint64, tag = "7")]
    pub(crate) length: u64,
    #[prost(string, tag = "8")]
    pub(crate) original_file_name: String,
    #[prost(uint64, tag = "9")]
    pub(crate) original_file_size: u64,
    #[prost(string, tag = "10")]
    pub(crate) original_file_md5: String,
}

#[derive(Message)]
pub(crate) struct DeleteTag {
    #[prost(string, tag = "1")]
    pub(crate) tag: String,
    #[prost(message, tag = "2")]
    pub(crate) delete: Option<DeleteCollection>,
}

#[derive(Message)]
pub(crate) struct DeleteCollection {
    #[prost(message, repeated, tag = "1")]
    pub(crate) files: Vec<DeleteFile>,
}

#[derive(Message)]
pub(crate) struct DeleteFile {
    #[prost(string, tag = "1")]
    pub(crate) path: String,
    #[prost(uint64, tag = "2")]
    pub(crate) size: u64,
    #[prost(string, tag = "3")]
    pub(crate) md5: String,
}

/// Fetches the patch build of `release` using its own branch credentials.
pub(crate) async fn patch_build_for(
    transfer: &dyn Transfer,
    release: &Release,
) -> Result<PatchBuild, String> {
    let url = Url::parse_with_params(
        PATCH_BUILD,
        [
            ("package_id", release.package_id.as_str()),
            ("branch", release.branch.as_str()),
            ("password", release.password.as_str()),
        ],
    )
    .map_err(|error| error.to_string())?;
    let mut build: PatchBuild = api_post(transfer, &url).await?;
    build
        .manifests
        .retain(|category| matches!(category.matching_field.as_str(), "game" | "zh-cn"));
    build.validate()?;
    Ok(build)
}

/// Fetches the patch build without requiring its tag to equal the release
/// branch tag.
///
/// Preload discovery uses this shape: the patch build may publish the next
/// version before the release branch switches to it. The incremental update
/// path keeps the stricter [`patch`] contract.
pub(crate) async fn patch_build(transfer: &dyn Transfer) -> Result<(Release, PatchBuild), String> {
    let release = release(transfer).await?;
    let build = patch_build_for(transfer, &release).await?;
    Ok((release, build))
}

/// Fetches the official patch-mode build for the current release branch.
pub(crate) async fn patch(transfer: &dyn Transfer) -> Result<PatchBuild, String> {
    let (release, build) = patch_build(transfer).await?;
    if build.tag != release.tag {
        return Err("国服官服分支与增量构建的版本不一致".into());
    }
    Ok(build)
}

async fn api_post<T: DeserializeOwned>(transfer: &dyn Transfer, url: &Url) -> Result<T, String> {
    let bytes = transfer.post(url, 2 * 1024 * 1024).await?;
    let response: Response<T> =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if response.retcode != 0 {
        return Err(format!(
            "官方增量清单服务返回 {}：{}",
            response.retcode, response.message
        ));
    }
    response
        .data
        .ok_or_else(|| "官方增量清单服务没有返回数据".into())
}

impl Asset {
    pub(crate) fn validate_chunks(&mut self) -> Result<(), String> {
        self.chunks.sort_unstable_by_key(|chunk| chunk.offset);
        let mut end = 0;
        for chunk in &self.chunks {
            if chunk.offset != end
                || !(1..=CHUNK_LIMIT).contains(&chunk.size)
                || !(1..=CHUNK_LIMIT).contains(&chunk.compressed_size)
                || !valid_md5(&chunk.md5)
            {
                return Err(format!("官方分块范围无效：{}", self.path));
            }
            end = end.checked_add(chunk.size).ok_or("官方分块大小溢出")?;
        }
        if self.size != end || (!self.directory && !valid_md5(&self.md5)) {
            return Err(format!("官方文件清单无效：{}", self.path));
        }
        Ok(())
    }
}

fn valid_md5(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn declared_size(value: &str, limit: u64) -> Result<u64, String> {
    value
        .parse::<u64>()
        .ok()
        .filter(|size| (1..=limit).contains(size))
        .ok_or_else(|| "官方清单的大小超出支持范围".into())
}

fn unpack(
    compressed: &[u8],
    compressed_size: u64,
    size: u64,
    checksum: &str,
) -> Result<Vec<u8>, String> {
    if compressed.len() as u64 != compressed_size {
        return Err("下载内容长度与清单不符".into());
    }
    let decoder =
        zstd::stream::read::Decoder::new(compressed).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    decoder
        .take(size + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 != size
        || !format!("{:x}", md5::compute(&bytes)).eq_ignore_ascii_case(checksum)
    {
        return Err("解压后内容长度或 MD5 与清单不符".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        fmt::Write as _,
        fs,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, AtomicUsize, Ordering},
        },
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        sync::Notify,
    };

    fn download(prefix: &str, compression: u32) -> Result<Download, String> {
        serde_json::from_value(json!({
            "url_prefix": prefix,
            "url_suffix": "",
            "compression": compression,
            "encryption": 0
        }))
        .map_err(|error| error.to_string())
    }

    fn category(matching_field: &str) -> Result<Category, String> {
        serde_json::from_value(json!({
            "matching_field": matching_field,
            "manifest": {
                "id": "manifest_fixture",
                "checksum": "d41d8cd98f00b204e9800998ecf8427e",
                "compressed_size": "1",
                "uncompressed_size": "1"
            },
            "manifest_download": {
                "url_prefix": "https://autopatchcn.yuanshen.com/client_app/sophon/manifests/fixture",
                "url_suffix": "",
                "compression": 1,
                "encryption": 0
            },
            "chunk_download": {
                "url_prefix": "https://autopatchcn.yuanshen.com/client_app/sophon/chunks/fixture",
                "url_suffix": "",
                "compression": 1,
                "encryption": 0
            }
        }))
        .map_err(|error| error.to_string())
    }

    #[test]
    fn branch_payload_deserializes_the_pre_download_branch() -> Result<(), String> {
        let branches: Branches = serde_json::from_value(json!({
            "game_branches": [{
                "game": {"id": "1Z8W5NHUQb", "biz": "hk4e_cn"},
                "main": {
                    "branch": "main", "package_id": "main_package",
                    "password": "main_password", "tag": "7.2.0"
                },
                "pre_download": {
                    "branch": "predownload", "package_id": "pre_package",
                    "password": "pre_password", "tag": "7.3.0"
                }
            }]
        }))
        .map_err(|error| error.to_string())?;
        let game = &branches.game_branches[0];
        let pre_download = game
            .pre_download
            .as_ref()
            .ok_or_else(|| "missing pre_download branch".to_owned())?;
        assert_eq!(game.main.name, "main");
        assert_eq!(game.main.tag, "7.2.0");
        assert_eq!(pre_download.name, "predownload");
        assert_eq!(pre_download.package_id, "pre_package");
        assert_eq!(pre_download.password, "pre_password");
        assert_eq!(pre_download.tag, "7.3.0");

        let without: Branches = serde_json::from_value(json!({
            "game_branches": [{
                "game": {"id": "1Z8W5NHUQb", "biz": "hk4e_cn"},
                "main": {
                    "branch": "main", "package_id": "main_package",
                    "password": "main_password", "tag": "7.2.0"
                }
            }]
        }))
        .map_err(|error| error.to_string())?;
        assert!(without.game_branches[0].pre_download.is_none());
        Ok(())
    }

    #[test]
    fn rejects_download_urls_outside_the_official_sophon_cdn() -> Result<(), String> {
        let prefix = "https://autopatchcn.yuanshen.com/client_app/sophon/chunks/fixture";
        assert_eq!(
            download(prefix, 1)?
                .url("chunk_1")
                .map(|url| url.as_str().to_owned()),
            Ok(format!("{prefix}/chunk_1"))
        );
        assert!(
            download(
                "http://autopatchcn.yuanshen.com/client_app/sophon/chunks/fixture",
                1
            )?
            .url("chunk")
            .is_err()
        );
        assert!(
            download("https://example.com/client_app/sophon/chunks/fixture", 1)?
                .url("chunk")
                .is_err()
        );
        assert!(
            download("https://autopatchcn.yuanshen.com/other/chunks/fixture", 1)?
                .url("chunk")
                .is_err()
        );
        assert!(download(prefix, 2)?.url("chunk").is_err());
        assert!(download(prefix, 1)?.url("bad-id").is_err());
        Ok(())
    }

    #[test]
    fn unpack_rejects_wrong_lengths_and_checksums() -> Result<(), String> {
        let raw = b"fixture bytes";
        let compressed =
            zstd::stream::encode_all(raw.as_slice(), 1).map_err(|error| error.to_string())?;
        let size = u64::try_from(raw.len()).map_err(|error| error.to_string())?;
        let compressed_size = u64::try_from(compressed.len()).map_err(|error| error.to_string())?;
        let checksum = format!("{:x}", md5::compute(raw));
        assert_eq!(
            unpack(&compressed, compressed_size, size, &checksum)?,
            raw.as_slice()
        );
        assert!(unpack(&compressed, compressed_size + 1, size, &checksum).is_err());
        assert!(unpack(&compressed, compressed_size, size + 1, &checksum).is_err());
        assert!(unpack(&compressed, compressed_size, size + 1, &"0".repeat(32)).is_err());
        assert!(unpack(&compressed, compressed_size, size, &"0".repeat(32)).is_err());
        Ok(())
    }

    #[test]
    fn build_requires_a_release_version_with_game_and_chinese_voice_manifests() -> Result<(), String>
    {
        let valid = Build {
            tag: "7.2.0".into(),
            id: "build".into(),
            manifests: vec![category("game")?, category("zh-cn")?],
        };
        assert!(valid.validate().is_ok());

        let missing_voice = Build {
            tag: "7.2.0".into(),
            id: "build".into(),
            manifests: vec![category("game")?],
        };
        assert!(missing_voice.validate().is_err());

        let wrong_voice = Build {
            tag: "7.2.0".into(),
            id: "build".into(),
            manifests: vec![category("game")?, category("en-us")?],
        };
        assert!(wrong_voice.validate().is_err());

        let bad_version = Build {
            tag: "7.2".into(),
            id: "build".into(),
            manifests: vec![category("game")?, category("zh-cn")?],
        };
        assert!(bad_version.validate().is_err());
        Ok(())
    }

    /// Official-shape manifest bytes committed next to the tests.
    const GOLDEN_MANIFEST: &[u8] = include_bytes!("testdata/manifest.bin");
    /// Official-shape patch manifest bytes committed next to the tests.
    const GOLDEN_PATCH_MANIFEST: &[u8] = include_bytes!("testdata/patch_manifest.bin");

    #[test]
    #[ignore = "writes the committed golden manifests; run only when the reviewed shape changes"]
    fn regenerate_golden_manifests() -> Result<(), String> {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("game_install")
            .join("testdata");
        std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;

        let manifest = Manifest {
            assets: vec![
                Asset {
                    path: "YuanShen.exe".into(),
                    chunks: vec![
                        Chunk {
                            id: "chunk_0".into(),
                            md5: "0d1e2f3a4b5c6d7e8f9012345678abcd".into(),
                            offset: 0,
                            compressed_size: 4096,
                            size: 8192,
                        },
                        Chunk {
                            id: "chunk_1".into(),
                            md5: "1234567890abcdef1234567890abcdef".into(),
                            offset: 8192,
                            compressed_size: 2048,
                            size: 1000,
                        },
                    ],
                    directory: false,
                    size: 9192,
                    md5: "fedcba0987654321fedcba0987654321".into(),
                },
                Asset {
                    path: "YuanShen_Data/StreamingAssets".into(),
                    directory: true,
                    ..Default::default()
                },
            ],
        };
        std::fs::write(directory.join("manifest.bin"), manifest.encode_to_vec())
            .map_err(|error| error.to_string())?;

        let patch = PatchManifest {
            files: vec![PatchFile {
                path: "YuanShen_Data/StreamingAssets/AssetBundle".into(),
                size: 123_456,
                md5: "900150983cd24fb0d6963f7d28e17f72".into(),
                diffs: vec![
                    DiffInfo {
                        tag: "7.1.0".into(),
                        diff: Some(DiffFile {
                            id: "diff_0".into(),
                            tag: "7.2.0".into(),
                            build_id: "build_7_2_0".into(),
                            bundle_size: 65_536,
                            bundle_md5: "d41d8cd98f00b204e9800998ecf8427e".into(),
                            offset: 0,
                            length: 4096,
                            original_file_name: "block_1".into(),
                            original_file_size: 123_456,
                            original_file_md5: "900150983cd24fb0d6963f7d28e17f72".into(),
                        }),
                    },
                    DiffInfo {
                        tag: "7.0.0".into(),
                        diff: None,
                    },
                ],
            }],
            delete_tags: vec![DeleteTag {
                tag: "7.0.0".into(),
                delete: Some(DeleteCollection {
                    files: vec![DeleteFile {
                        path: "YuanShen_Data/StreamingAssets/old.bin".into(),
                        size: 512,
                        md5: "0123456789abcdef0123456789abcdef".into(),
                    }],
                }),
            }],
            patch_mode: 2,
        };
        std::fs::write(directory.join("patch_manifest.bin"), patch.encode_to_vec())
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    #[test]
    fn golden_manifest_decodes_every_field() -> Result<(), String> {
        let manifest = Manifest::decode(GOLDEN_MANIFEST).map_err(|error| error.to_string())?;
        assert_eq!(manifest.assets.len(), 2);

        let asset = &manifest.assets[0];
        assert_eq!(asset.path, "YuanShen.exe");
        assert!(!asset.directory);
        assert_eq!(asset.size, 9192);
        assert_eq!(asset.md5, "fedcba0987654321fedcba0987654321");
        assert_eq!(asset.chunks.len(), 2);
        assert_eq!(asset.chunks[0].id, "chunk_0");
        assert_eq!(asset.chunks[0].md5, "0d1e2f3a4b5c6d7e8f9012345678abcd");
        assert_eq!(asset.chunks[0].offset, 0);
        assert_eq!(asset.chunks[0].compressed_size, 4096);
        assert_eq!(asset.chunks[0].size, 8192);
        assert_eq!(asset.chunks[1].id, "chunk_1");
        assert_eq!(asset.chunks[1].offset, 8192);
        assert_eq!(asset.chunks[1].compressed_size, 2048);
        assert_eq!(asset.chunks[1].size, 1000);

        let directory = &manifest.assets[1];
        assert_eq!(directory.path, "YuanShen_Data/StreamingAssets");
        assert!(directory.directory);
        assert!(directory.chunks.is_empty());
        assert_eq!(directory.size, 0);
        Ok(())
    }

    #[test]
    fn golden_patch_manifest_decodes_every_field() -> Result<(), String> {
        let patch =
            PatchManifest::decode(GOLDEN_PATCH_MANIFEST).map_err(|error| error.to_string())?;
        assert_eq!(patch.patch_mode, 2);
        assert_eq!(patch.files.len(), 1);
        let file = &patch.files[0];
        assert_eq!(file.path, "YuanShen_Data/StreamingAssets/AssetBundle");
        assert_eq!(file.size, 123_456);
        assert_eq!(file.md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(file.diffs.len(), 2);

        let diff = file.diffs[0].diff.as_ref().ok_or("缺少增量文件")?;
        assert_eq!(file.diffs[0].tag, "7.1.0");
        assert_eq!(diff.id, "diff_0");
        assert_eq!(diff.tag, "7.2.0");
        assert_eq!(diff.build_id, "build_7_2_0");
        assert_eq!(diff.bundle_size, 65_536);
        assert_eq!(diff.bundle_md5, "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(diff.offset, 0);
        assert_eq!(diff.length, 4096);
        assert_eq!(diff.original_file_name, "block_1");
        assert_eq!(diff.original_file_size, 123_456);
        assert_eq!(diff.original_file_md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(file.diffs[1].tag, "7.0.0");
        assert!(file.diffs[1].diff.is_none());

        assert_eq!(patch.delete_tags.len(), 1);
        let tag = &patch.delete_tags[0];
        assert_eq!(tag.tag, "7.0.0");
        let delete = tag.delete.as_ref().ok_or("缺少删除集合")?;
        assert_eq!(delete.files.len(), 1);
        assert_eq!(
            delete.files[0].path,
            "YuanShen_Data/StreamingAssets/old.bin"
        );
        assert_eq!(delete.files[0].size, 512);
        assert_eq!(delete.files[0].md5, "0123456789abcdef0123456789abcdef");
        Ok(())
    }

    struct TestDir {
        path: std::path::PathBuf,
    }

    impl TestDir {
        fn new(tag: &str) -> Result<Self, String> {
            static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
            let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|error| error.to_string())?
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "genshin-go-sophon-{tag}-{}-{nanos}-{sequence}",
                std::process::id()
            ));
            fs::create_dir_all(&path).map_err(|error| error.to_string())?;
            Ok(Self { path })
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[derive(Clone, Default)]
    struct ServeBehavior {
        support_range: bool,
        drop_after: Option<usize>,
        stall_after: Option<usize>,
        stall: Duration,
        notify_after_first_chunk: Option<Arc<Notify>>,
    }

    struct LoopbackServer {
        url: Url,
        task: tokio::task::JoinHandle<()>,
        ranges: Arc<Mutex<Vec<Option<u64>>>>,
    }

    impl LoopbackServer {
        fn ranges(&self) -> Vec<Option<u64>> {
            self.ranges.lock().map_or_default(|ranges| ranges.clone())
        }
    }

    impl Drop for LoopbackServer {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    fn request_range_start(request: &str) -> Option<u64> {
        for line in request.lines() {
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("range")
                && let Some(rest) = value.trim().strip_prefix("bytes=")
                && let Some((start, _)) = rest.split_once('-')
            {
                return start.parse().ok();
            }
        }
        None
    }

    async fn serve_connection(
        mut socket: tokio::net::TcpStream,
        body: &[u8],
        chunk_size: usize,
        delay: Duration,
        behavior: &ServeBehavior,
        request_index: usize,
        ranges: &Mutex<Vec<Option<u64>>>,
    ) -> Result<(), String> {
        let mut request = Vec::new();
        let mut buffer = [0_u8; 2048];
        loop {
            let read = socket
                .read(&mut buffer)
                .await
                .map_err(|error| error.to_string())?;
            if read == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..read]);
            if request.windows(4).any(|window| window == b"\r\n\r\n") || request.len() > 16 * 1024 {
                break;
            }
        }
        let text = String::from_utf8_lossy(&request);
        let range = request_range_start(&text);
        if let Ok(mut ranges) = ranges.lock() {
            ranges.push(range);
        }
        let start = range
            .filter(|_| behavior.support_range && request_index > 0)
            .and_then(|start| usize::try_from(start).ok())
            .unwrap_or(0)
            .min(body.len());
        let partial = start > 0 && start < body.len();
        let status = if partial {
            "206 Partial Content"
        } else {
            "200 OK"
        };
        let mut headers = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len() - start
        );
        if partial {
            write!(
                headers,
                "Content-Range: bytes {start}-{}/{}\r\n",
                body.len() - 1,
                body.len()
            )
            .map_err(|error| error.to_string())?;
        }
        headers.push_str("\r\n");
        socket
            .write_all(headers.as_bytes())
            .await
            .map_err(|error| error.to_string())?;

        let drop_after = if request_index == 0 {
            behavior.drop_after
        } else {
            None
        };
        let mut pieces = body[start..].chunks(chunk_size).peekable();
        let mut sent = 0_usize;
        let mut notified = false;
        while let Some(piece) = pieces.next() {
            let take = drop_after.map_or(piece.len(), |limit| {
                limit.saturating_sub(sent).min(piece.len())
            });
            if take > 0 {
                socket
                    .write_all(&piece[..take])
                    .await
                    .map_err(|error| error.to_string())?;
                sent += take;
            }
            if !notified && sent > 0 {
                notified = true;
                if let Some(notify) = &behavior.notify_after_first_chunk {
                    notify.notify_one();
                }
            }
            if behavior.stall_after.is_some_and(|limit| sent >= limit)
                && behavior.stall > Duration::ZERO
            {
                tokio::time::sleep(behavior.stall).await;
                if drop_after.is_some() {
                    return Ok(());
                }
            }
            if drop_after.is_some_and(|limit| sent >= limit) {
                return Ok(());
            }
            if pieces.peek().is_some() && delay > Duration::ZERO {
                tokio::time::sleep(delay).await;
            }
        }
        Ok(())
    }

    async fn loopback_server(
        body: Vec<u8>,
        chunk_size: usize,
        delay: Duration,
        behavior: ServeBehavior,
    ) -> Result<LoopbackServer, String> {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|error| error.to_string())?;
        let address = listener.local_addr().map_err(|error| error.to_string())?;
        let url =
            Url::parse(&format!("http://{address}/bundle")).map_err(|error| error.to_string())?;
        let ranges = Arc::new(Mutex::new(Vec::new()));
        let server_ranges = Arc::clone(&ranges);
        let task = tokio::spawn(async move {
            let mut request_index = 0_usize;
            while let Ok((socket, _)) = listener.accept().await {
                let _ = serve_connection(
                    socket,
                    &body,
                    chunk_size,
                    delay,
                    &behavior,
                    request_index,
                    &server_ranges,
                )
                .await;
                request_index += 1;
            }
        });
        Ok(LoopbackServer { url, task, ranges })
    }

    fn test_transfer(read_idle: Duration) -> Result<HttpTransfer, String> {
        HttpTransfer::with_timeouts(Duration::from_secs(1), read_idle)
    }

    #[tokio::test]
    async fn slow_response_longer_than_read_idle_timeout_succeeds_while_chunks_keep_arriving()
    -> Result<(), String> {
        let body: Vec<u8> = (0..80 * 1024)
            .map(|index| u8::try_from(index % 251).unwrap_or_default())
            .collect();
        let server = loopback_server(
            body.clone(),
            4 * 1024,
            Duration::from_millis(30),
            ServeBehavior {
                support_range: true,
                ..ServeBehavior::default()
            },
        )
        .await?;
        let directory = TestDir::new("slow")?;
        let partial = directory.path.join("bundle.part");
        let transfer = test_transfer(Duration::from_millis(300))?;
        let started = tokio::time::Instant::now();
        let outcome = transfer
            .get_file(&server.url, &partial, body.len() as u64, &|| false)
            .await?;
        let elapsed = started.elapsed();
        assert_eq!(outcome, FileDownload::Complete);
        assert!(
            elapsed >= Duration::from_millis(500),
            "test response was faster than the shortened read-idle timeout: {elapsed:?}"
        );
        assert_eq!(
            tokio::fs::read(&partial)
                .await
                .map_err(|error| error.to_string())?,
            body
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_stalled_body_fails_only_at_the_read_idle_timeout() -> Result<(), String> {
        let body = vec![7_u8; 8 * 1024];
        let server = loopback_server(
            body.clone(),
            4 * 1024,
            Duration::ZERO,
            ServeBehavior {
                support_range: true,
                stall_after: Some(4 * 1024),
                stall: Duration::from_secs(5),
                ..ServeBehavior::default()
            },
        )
        .await?;
        let directory = TestDir::new("stall")?;
        let partial = directory.path.join("bundle.part");
        let transfer = test_transfer(Duration::from_millis(100))?;
        let started = tokio::time::Instant::now();
        let Err(error) = download_once(
            &transfer.client,
            &server.url,
            &partial,
            body.len() as u64,
            &|| false,
        )
        .await
        else {
            return Err("stalled response unexpectedly succeeded".into());
        };
        let elapsed = started.elapsed();
        assert!(
            matches!(&error, FileFetchError::Http(http) if http.is_timeout()),
            "expected a read timeout, got another error"
        );
        assert!(error.retryable());
        assert!(
            elapsed >= Duration::from_millis(80),
            "timed out before the configured idle window: {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_secs(2),
            "timeout did not follow the shortened idle window: {elapsed:?}"
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_dropped_bundle_resumes_from_the_partial_file() -> Result<(), String> {
        let body: Vec<u8> = (0..2 * 1024 * 1024)
            .map(|index| u8::try_from(index % 239).unwrap_or_default())
            .collect();
        let chunk = 64 * 1024;
        let server = loopback_server(
            body.clone(),
            chunk,
            Duration::ZERO,
            ServeBehavior {
                support_range: true,
                drop_after: Some(17 * chunk),
                ..ServeBehavior::default()
            },
        )
        .await?;
        let directory = TestDir::new("resume")?;
        let partial = directory.path.join("bundle.part");
        let transfer = test_transfer(Duration::from_secs(5))?;
        let outcome = transfer
            .get_file(&server.url, &partial, body.len() as u64, &|| false)
            .await?;
        assert_eq!(outcome, FileDownload::Complete);
        assert_eq!(
            tokio::fs::read(&partial)
                .await
                .map_err(|error| error.to_string())?,
            body
        );
        let ranges = server.ranges();
        assert_eq!(
            ranges.len(),
            2,
            "expected one failed and one resumed request"
        );
        assert_eq!(ranges[0], None);
        let resumed = ranges[1].ok_or_else(|| "resumed request omitted Range".to_owned())?;
        assert!(
            resumed > 0 && resumed < body.len() as u64,
            "unexpected resume offset: {resumed}"
        );
        Ok(())
    }

    #[tokio::test]
    async fn pausing_stops_at_a_chunk_boundary_and_resumes_later() -> Result<(), String> {
        let body: Vec<u8> = (0..2 * 1024 * 1024)
            .map(|index| u8::try_from(index % 233).unwrap_or_default())
            .collect();
        let chunk = 64 * 1024;
        let first_chunk = Arc::new(Notify::new());
        let behavior = ServeBehavior {
            support_range: true,
            notify_after_first_chunk: Some(Arc::clone(&first_chunk)),
            ..ServeBehavior::default()
        };
        let server =
            loopback_server(body.clone(), chunk, Duration::from_millis(20), behavior).await?;
        let directory = TestDir::new("pause")?;
        let partial = directory.path.join("bundle.part");
        let transfer = test_transfer(Duration::from_secs(5))?;
        let paused = Arc::new(AtomicBool::new(false));
        let is_paused = || paused.load(Ordering::SeqCst);
        let pause = {
            let paused = Arc::clone(&paused);
            let first_chunk = Arc::clone(&first_chunk);
            async move {
                first_chunk.notified().await;
                tokio::time::sleep(Duration::from_millis(5)).await;
                paused.store(true, Ordering::SeqCst);
            }
        };
        let download = transfer.get_file(&server.url, &partial, body.len() as u64, &is_paused);
        let (outcome, ()) = tokio::join!(download, pause);
        assert_eq!(outcome?, FileDownload::Paused);
        let paused_bytes = fs::metadata(&partial)
            .map_err(|error| error.to_string())?
            .len();
        assert!(
            paused_bytes > 0 && paused_bytes < body.len() as u64,
            "pause did not keep a bounded partial file: {paused_bytes}"
        );

        paused.store(false, Ordering::SeqCst);
        let outcome = transfer
            .get_file(&server.url, &partial, body.len() as u64, &is_paused)
            .await?;
        assert_eq!(outcome, FileDownload::Complete);
        assert_eq!(
            tokio::fs::read(&partial)
                .await
                .map_err(|error| error.to_string())?,
            body
        );
        let ranges = server.ranges();
        assert!(ranges.len() >= 2, "resume did not issue a second request");
        assert!(
            ranges.iter().flatten().any(|start| *start == paused_bytes),
            "resume did not continue from the saved partial offset {paused_bytes}: {ranges:?}"
        );
        Ok(())
    }

    #[tokio::test]
    async fn file_and_buffer_downloads_enforce_the_declared_size_limit() -> Result<(), String> {
        let body = vec![9_u8; 32 * 1024];
        let server = loopback_server(
            body.clone(),
            4 * 1024,
            Duration::ZERO,
            ServeBehavior {
                support_range: true,
                ..ServeBehavior::default()
            },
        )
        .await?;
        let directory = TestDir::new("limit")?;
        let partial = directory.path.join("bundle.part");
        let transfer = test_transfer(Duration::from_secs(5))?;
        let limit = 16 * 1024;
        let Err(file_error) = transfer
            .get_file(&server.url, &partial, limit, &|| false)
            .await
        else {
            return Err("oversized file download unexpectedly succeeded".into());
        };
        assert!(file_error.contains("超出清单声明的大小"), "{file_error}");
        assert!(!partial.exists(), "oversized partial file was not removed");
        let Err(buffer_error) = transfer.get(&server.url, limit).await else {
            return Err("oversized buffered download unexpectedly succeeded".into());
        };
        assert!(
            buffer_error.contains("超出清单声明的大小"),
            "{buffer_error}"
        );
        Ok(())
    }
}
