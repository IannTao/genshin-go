use futures_util::{StreamExt, stream};
use prost::Message;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{future::Future, io::Read, pin::Pin, time::Duration};

const BRANCHES: &str = "https://hyp-api.mihoyo.com/hyp/hyp-connect/api/getGameBranches?launcher_id=jGHBHlcOq1&game_ids%5B%5D=1Z8W5NHUQb";
const BUILD: &str = "https://api-takumi.mihoyo.com/downloader/sophon_chunk/api/getBuild";
const PATCH_BUILD: &str = "https://api-takumi.mihoyo.com/downloader/sophon_chunk/api/getPatchBuild";
const MANIFEST_LIMIT: u64 = 64 * 1024 * 1024;
const CHUNK_LIMIT: u64 = 16 * 1024 * 1024;
const CONCURRENCY: usize = 12;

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
}

/// Production HTTP transport for the official Sophon CDN.
pub(crate) struct HttpTransfer {
    client: Client,
}

impl HttpTransfer {
    /// Builds the no-redirect, bounded-timeout client used by official downloads.
    pub(crate) fn new() -> Result<Self, String> {
        Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(25))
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
}

const RETRY_DELAYS: [u64; 4] = [500, 2_000, 5_000, 10_000];

async fn get_http(client: &Client, url: &Url, limit: u64) -> Result<Vec<u8>, String> {
    for (attempt, delay) in RETRY_DELAYS.iter().copied().chain(Some(0)).enumerate() {
        match get_once(client, url, limit).await {
            Ok(Some(bytes)) => return Ok(bytes),
            Ok(None) => return Err("下载内容超出清单声明的大小".into()),
            Err(error) => {
                let retryable = error.is_timeout()
                    || error.is_connect()
                    || error.is_body()
                    || error
                        .status()
                        .is_some_and(|status| status.as_u16() == 429 || status.is_server_error());
                if !retryable || attempt == RETRY_DELAYS.len() {
                    return Err(error.without_url().to_string());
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
                let retryable = error.is_timeout()
                    || error.is_connect()
                    || error.is_body()
                    || error
                        .status()
                        .is_some_and(|status| status.as_u16() == 429 || status.is_server_error());
                if !retryable || attempt == RETRY_DELAYS.len() {
                    return Err(error.without_url().to_string());
                }
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
        }
    }
    Err("无法请求官方增量清单".into())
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
}
