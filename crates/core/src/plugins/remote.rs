//! Windows access to the preset plugin release and plugin archive downloads.

use super::PluginAsset;
use crate::http::{Client, Config as HttpConfig, Error as HttpError, StreamTransport, Transport};
use futures_util::StreamExt as _;
use serde::Deserialize;
use std::{
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    time::Duration,
};

const REPO_URL: &str = "https://github.com/FufuLauncher/FufuLauncher--Plugins";
const RELEASE_API_URL: &str =
    "https://api.github.com/repos/FufuLauncher/FufuLauncher--Plugins/releases/tags/Plugins";
const RELEASE_PAGE_URL: &str =
    "https://github.com/FufuLauncher/FufuLauncher--Plugins/releases/tag/Plugins";
const RELEASE_EXPANDED_ASSETS_URL: &str =
    "https://github.com/FufuLauncher/FufuLauncher--Plugins/releases/expanded_assets/Plugins";
const DOWNLOAD_MARKER: &str = "/releases/download/Plugins/";
const USER_AGENT: &str = "Genshin-Go";
const MAX_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_CATALOG_BYTES: usize = 4 * 1024 * 1024;
const MAX_PAGE_BYTES: usize = 8 * 1024 * 1024;
const DOWNLOAD_IDLE_TIMEOUT: Duration = Duration::from_secs(60);

/// Resolves the preset catalog, preferring a local override when configured.
pub async fn fetch_catalog() -> Result<Vec<PluginAsset>, String> {
    if let Some(assets) = local_catalog_override()? {
        return Ok(assets);
    }
    let api_error = match fetch_release_assets().await {
        Ok(assets) if !assets.is_empty() => return Ok(assets),
        Ok(_) => "GitHub Release 未提供 .zip 资产".to_owned(),
        Err(error) => error,
    };
    match fetch_html_assets().await {
        Ok(assets) if !assets.is_empty() => Ok(assets),
        Ok(_) => Err(format!(
            "预置插件仓库未提供可下载的 .zip 压缩包（{api_error}）"
        )),
        Err(page_error) => Err(format!(
            "GitHub 接口与页面解析均失败：{api_error}；{page_error}"
        )),
    }
}

/// Downloads one plugin archive from an http(s) or file URL, or copies a local
/// path, into a temporary file that the caller removes after installation.
pub async fn download_archive(source: String) -> Result<PathBuf, String> {
    download_archive_with_progress(source, |_| {}).await
}

/// Downloads one plugin archive while forwarding optional download percentage
/// updates (1–100). Sources without a known length report `None`.
pub async fn download_archive_with_progress<F>(
    source: String,
    progress: F,
) -> Result<PathBuf, String>
where
    F: Fn(Option<u8>) + Send + Sync,
{
    let destination = std::env::temp_dir().join(format!(
        "genshin-go-plugin-{}-{}.zip",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    match classify_source(&source)? {
        ArchiveSource::Remote(url) => http_download(&url, &destination, &progress).await?,
        ArchiveSource::Local(path) => {
            if !path.is_file() {
                return Err(format!("未找到插件压缩包：{}", path.to_string_lossy()));
            }
            progress(None);
            fs::copy(&path, &destination)
                .map_err(|error| format!("读取本地压缩包失败：{error}"))?;
        }
    }
    Ok(destination)
}

/// Converts downloaded byte counts into a rounded-down percentage when the
/// server advertises a positive content length.
#[must_use]
pub(crate) fn percent_progress(written: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|value| *value > 0)?;
    let percent = u128::from(written).saturating_mul(100) / u128::from(total);
    Some(u8::try_from(percent.min(100)).unwrap_or(100))
}

/// One plugin archive source supported by [`download_archive`].
enum ArchiveSource {
    /// A remote archive fetched over `http(s)`.
    Remote(url::Url),
    /// A local archive path, whether written directly or as a `file` URL.
    Local(PathBuf),
}

/// Decides whether a source string is a remote URL or a local archive path.
fn classify_source(source: &str) -> Result<ArchiveSource, String> {
    if looks_like_windows_path(source) {
        return Ok(ArchiveSource::Local(PathBuf::from(source)));
    }
    let Ok(parsed) = url::Url::parse(source) else {
        return Ok(ArchiveSource::Local(PathBuf::from(source)));
    };
    match parsed.scheme() {
        "http" | "https" => Ok(ArchiveSource::Remote(parsed)),
        "file" => parsed
            .to_file_path()
            .map(ArchiveSource::Local)
            .map_err(|()| format!("file 直链路径无效：{source}")),
        scheme => Err(format!("不支持的直链类型：{scheme}")),
    }
}

/// Reports drive-letter and UNC paths, which URL parsers otherwise read as a
/// one-letter scheme such as `C:\plugins\a.zip`.
fn looks_like_windows_path(source: &str) -> bool {
    let bytes = source.as_bytes();
    let has_drive_letter = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    has_drive_letter || source.starts_with(r"\\")
}

/// Installs one plugin archive off the async executor.
pub async fn install_offscreen(
    plugins_root: PathBuf,
    archive: PathBuf,
    name_hint: Option<String>,
) -> Result<super::store::InstalledPlugin, String> {
    tokio::task::spawn_blocking(move || {
        super::store::install_plugin_archive(&plugins_root, &archive, name_hint.as_deref())
    })
    .await
    .map_err(|_| "插件安装未能完成，请重试".to_owned())?
}

fn catalog_client() -> Client {
    Client::new(HttpConfig {
        user_agent: USER_AGENT.to_owned(),
        redirect_limit: 5,
        connect_timeout: Duration::from_secs(8),
        timeout: Some(Duration::from_secs(30)),
        ..HttpConfig::default()
    })
}

fn archive_client() -> Client {
    Client::new(HttpConfig {
        user_agent: USER_AGENT.to_owned(),
        redirect_limit: 5,
        connect_timeout: Duration::from_secs(8),
        timeout: None,
        ..HttpConfig::default()
    })
}

fn catalog_failure(context: &str, error: HttpError) -> String {
    log::warn!("{context}失败：{error}");
    match error {
        HttpError::Timeout => "获取插件仓库超时，请检查网络后重试".into(),
        HttpError::Connect => "无法连接插件仓库，请检查网络后重试".into(),
        HttpError::TooLarge { .. } => "插件仓库响应超出大小限制".into(),
        _ => "获取插件仓库失败，请稍后重试".into(),
    }
}

fn download_failure(context: &str, error: HttpError) -> String {
    log::warn!("{context}失败：{error}");
    match error {
        HttpError::Timeout => "下载插件压缩包超时，请检查网络后重试".into(),
        HttpError::Connect => "无法连接插件仓库，请检查网络后重试".into(),
        HttpError::TooLarge { .. } => "插件压缩包超出大小限制".into(),
        _ => "下载插件压缩包失败，请稍后重试".into(),
    }
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: Option<u64>,
}

#[derive(Deserialize)]
struct Release {
    #[serde(default)]
    tag_name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    assets: Vec<ReleaseAsset>,
}

/// Parses the GitHub release API response into catalog assets with metadata.
fn parse_release_response(bytes: &[u8]) -> Result<Vec<PluginAsset>, String> {
    let release: Release = serde_json::from_slice(bytes).map_err(|error| {
        log::warn!("解析插件仓库接口响应失败：{error}");
        "插件仓库响应格式无效，请稍后重试".to_owned()
    })?;
    let summary = release.body.as_deref().and_then(release_summary);
    let tag_version = release.tag_name.as_deref().and_then(semver_token);
    Ok(release
        .assets
        .into_iter()
        .filter(|asset| asset.name.to_ascii_lowercase().ends_with(".zip"))
        .map(|asset| PluginAsset {
            version: semver_token(&asset.name).or_else(|| tag_version.clone()),
            size_bytes: asset.size,
            summary: summary.clone(),
            name: asset.name,
            download_url: asset.browser_download_url,
        })
        .collect())
}

async fn fetch_release_assets() -> Result<Vec<PluginAsset>, String> {
    let bytes = catalog_client()
        .get(RELEASE_API_URL, MAX_CATALOG_BYTES)
        .await
        .map_err(|error| catalog_failure("访问插件仓库接口", error))?;
    parse_release_response(&bytes)
}

/// Keeps the first non-empty line of a release body as a concise summary.
fn release_summary(body: &str) -> Option<String> {
    let line = body.lines().map(str::trim).find(|line| !line.is_empty())?;
    let mut chars = line.chars();
    let shortened: String = chars.by_ref().take(80).collect();
    (!shortened.is_empty()).then(|| {
        if chars.next().is_some() {
            format!("{shortened}…")
        } else {
            shortened
        }
    })
}

/// Extracts a dotted numeric version token such as `v1.2.0` from a name or tag.
fn semver_token(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut start = None;
    for (index, byte) in bytes.iter().enumerate() {
        let digit = byte.is_ascii_digit();
        if start.is_none() && digit {
            start = Some(index);
        } else if start.is_some() && !digit && *byte != b'.' {
            let candidate = &value[start?..index];
            if candidate.contains('.') && !candidate.ends_with('.') {
                return Some(candidate.to_owned());
            }
            start = None;
        }
    }
    let candidate = &value[start?..];
    (candidate.contains('.') && !candidate.ends_with('.')).then(|| candidate.to_owned())
}

async fn fetch_html_assets() -> Result<Vec<PluginAsset>, String> {
    let mut errors = Vec::new();
    for (label, url) in [
        ("资产列表", RELEASE_EXPANDED_ASSETS_URL),
        ("发布页", RELEASE_PAGE_URL),
    ] {
        let html = match fetch_html(label, url).await {
            Ok(html) => html,
            Err(error) => {
                errors.push(error);
                continue;
            }
        };
        let assets = parse_release_page_assets(&html);
        if !assets.is_empty() {
            return Ok(assets);
        }
        errors.push(format!("{label}解析未找到 .zip 资产"));
    }
    Err(errors.join("；"))
}

async fn fetch_html(label: &str, url: &str) -> Result<String, String> {
    let bytes = catalog_client()
        .get(url, MAX_PAGE_BYTES)
        .await
        .map_err(|error| catalog_failure(&format!("访问插件仓库{label}"), error))?;
    String::from_utf8(bytes).map_err(|error| {
        log::warn!("插件仓库{label}编码无效：{error}");
        format!("读取插件仓库{label}失败，请稍后重试")
    })
}

/// Extracts the `.zip` asset links from a release page or its expanded asset list.
fn parse_release_page_assets(html: &str) -> Vec<PluginAsset> {
    let mut assets: Vec<PluginAsset> = Vec::new();
    let mut cursor = 0;
    while let Some(offset) = html[cursor..].find(DOWNLOAD_MARKER) {
        let start = cursor + offset + DOWNLOAD_MARKER.len();
        let Some(end) = html[start..].find('"') else {
            break;
        };
        let encoded = html[start..start + end].to_owned();
        cursor = start + end;
        let Some(name) = super::percent_decode(&encoded) else {
            continue;
        };
        if !name.to_ascii_lowercase().ends_with(".zip")
            || assets
                .iter()
                .any(|asset| asset.name.eq_ignore_ascii_case(&name))
        {
            continue;
        }
        assets.push(PluginAsset {
            download_url: format!("{REPO_URL}{DOWNLOAD_MARKER}{encoded}"),
            name,
            version: None,
            size_bytes: None,
            summary: None,
        });
    }
    assets
}

#[derive(Deserialize)]
struct CatalogFile {
    assets: Vec<CatalogAsset>,
}

#[derive(Deserialize)]
struct CatalogAsset {
    name: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    summary: Option<String>,
}

fn local_catalog_override() -> Result<Option<Vec<PluginAsset>>, String> {
    let Some(raw) = std::env::var_os("GENSHIN_GO_PLUGIN_CATALOG") else {
        return Ok(None);
    };
    let catalog_path = PathBuf::from(raw);
    if !catalog_path.is_absolute() {
        return Err("GENSHIN_GO_PLUGIN_CATALOG 必须指向绝对路径".into());
    }
    let bytes =
        fs::read(&catalog_path).map_err(|error| format!("读取插件仓库目录失败：{error}"))?;
    let catalog: CatalogFile =
        serde_json::from_slice(&bytes).map_err(|error| format!("插件仓库目录文件损坏：{error}"))?;
    let base = catalog_path
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let mut assets = Vec::new();
    for asset in catalog.assets {
        let (download_url, size_bytes) = if let Some(url) = asset.url {
            (url, asset.size)
        } else {
            let Some(relative) = asset.path.as_deref() else {
                return Err(format!("插件仓库条目缺少下载地址：{}", asset.name));
            };
            let path = base.join(relative);
            let size_bytes = asset.size.or_else(|| {
                fs::metadata(&path)
                    .ok()
                    .and_then(|meta| meta.is_file().then_some(meta.len()))
            });
            let download_url = url::Url::from_file_path(&path)
                .map_err(|()| format!("插件仓库路径无效：{relative}"))?
                .to_string();
            (download_url, size_bytes)
        };
        let version = asset.version.or_else(|| semver_token(&asset.name));
        assets.push(PluginAsset {
            name: asset.name,
            download_url,
            version,
            size_bytes,
            summary: asset.summary,
        });
    }
    Ok(Some(assets))
}

async fn http_download(
    url: &url::Url,
    destination: &Path,
    progress: &(dyn Fn(Option<u8>) + Send + Sync),
) -> Result<(), String> {
    let max_bytes = usize::try_from(MAX_ARCHIVE_BYTES).unwrap_or(usize::MAX);
    let response = tokio::time::timeout(
        DOWNLOAD_IDLE_TIMEOUT,
        archive_client().open(url.as_str(), None, max_bytes),
    )
    .await
    .map_err(|_| "下载插件压缩包超时，请检查网络后重试".to_owned())?
    .map_err(|error| download_failure("下载插件压缩包", error))?;
    let total = response.content_length();
    let mut last_progress: Option<Option<u8>> = None;
    let mut report = |percent: Option<u8>| {
        if last_progress != Some(percent) && (percent.is_some() || last_progress.is_none()) {
            last_progress = Some(percent);
            progress(percent);
        }
    };
    report(percent_progress(0, total));
    let mut file =
        fs::File::create(destination).map_err(|error| format!("创建临时文件失败：{error}"))?;
    let mut chunks = response.into_chunks();
    let mut written: u64 = 0;
    loop {
        let next = match tokio::time::timeout(DOWNLOAD_IDLE_TIMEOUT, chunks.next()).await {
            Err(_) => {
                let _ = fs::remove_file(destination);
                return Err("下载插件压缩包超时，请检查网络后重试".into());
            }
            Ok(None) => break,
            Ok(Some(Err(error))) => {
                let _ = fs::remove_file(destination);
                return Err(download_failure("下载插件压缩包", error));
            }
            Ok(Some(Ok(chunk))) => chunk,
        };
        written = written.saturating_add(next.len() as u64);
        if written > MAX_ARCHIVE_BYTES {
            let _ = fs::remove_file(destination);
            return Err("插件压缩包超出大小限制".into());
        }
        file.write_all(&next)
            .map_err(|error| format!("写入临时文件失败：{error}"))?;
        report(percent_progress(written, total));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_fallback_extracts_unique_zip_assets_from_release_markup() {
        let html = concat!(
            "<a href=\"https://github.com/FufuLauncher/FufuLauncher--Plugins/releases/download/Plugins/FufuUnlockerIsland.zip\">",
            "<a href=\"https://github.com/FufuLauncher/FufuLauncher--Plugins/releases/download/Plugins/FufuUnlockerIsland.zip\">",
            "<a href=\"https://github.com/FufuLauncher/FufuLauncher--Plugins/releases/download/Plugins/%E6%8F%92%E4%BB%B6.zip\">",
            "<a href=\"https://github.com/FufuLauncher/FufuLauncher--Plugins/releases/download/Plugins/notes.txt\">",
        );
        let assets = parse_release_page_assets(html);
        assert_eq!(assets.len(), 2);
        assert_eq!(assets[0].name, "FufuUnlockerIsland.zip");
        assert_eq!(
            assets[0].download_url,
            "https://github.com/FufuLauncher/FufuLauncher--Plugins/releases/download/Plugins/FufuUnlockerIsland.zip"
        );
        assert_eq!(assets[0].version, None);
        assert_eq!(assets[0].size_bytes, None);
        assert_eq!(assets[1].name, "插件.zip");
    }

    #[test]
    fn release_api_assets_carry_version_size_and_summary() -> Result<(), String> {
        let body = r#"{
            "tag_name": "Plugins",
            "body": "解锁帧率与画质限制\n更多说明",
            "assets": [
                {
                    "name": "FufuUnlockerIsland.zip",
                    "browser_download_url": "https://example.com/FufuUnlockerIsland.zip",
                    "size": 2048
                },
                {
                    "name": "Notes.txt",
                    "browser_download_url": "https://example.com/Notes.txt",
                    "size": 10
                }
            ]
        }"#;
        let assets = parse_release_response(body.as_bytes())?;
        assert_eq!(assets.len(), 1);
        assert_eq!(assets[0].name, "FufuUnlockerIsland.zip");
        assert_eq!(assets[0].size_bytes, Some(2048));
        assert_eq!(assets[0].summary.as_deref(), Some("解锁帧率与画质限制"));
        assert_eq!(assets[0].version, None);

        let versioned = br#"{
            "tag_name": "v2.4.0",
            "body": "",
            "assets": [{
                "name": "FPS.zip",
                "browser_download_url": "https://example.com/FPS.zip",
                "size": 512
            }]
        }"#;
        let assets = parse_release_response(versioned)?;
        assert_eq!(assets[0].version.as_deref(), Some("2.4.0"));
        Ok(())
    }

    #[test]
    fn progress_percent_tracks_known_lengths_without_faking_unknown_values() {
        assert_eq!(percent_progress(0, Some(200)), Some(0));
        assert_eq!(percent_progress(50, Some(200)), Some(25));
        assert_eq!(percent_progress(200, Some(200)), Some(100));
        assert_eq!(percent_progress(300, Some(200)), Some(100));
        assert_eq!(percent_progress(50, None), None);
        assert_eq!(percent_progress(50, Some(0)), None);
    }

    #[test]
    fn asset_links_are_extracted_from_the_expanded_assets_fragment() {
        let html = concat!(
            "<a href=\"/FufuLauncher/FufuLauncher--Plugins/releases/download/Plugins/FPS.zip\" rel=\"nofollow\">",
            "<a href=\"/FufuLauncher/FufuLauncher--Plugins/releases/download/Plugins/FSR-Bridge-Plugin.zip\" rel=\"nofollow\">",
        );
        let assets = parse_release_page_assets(html);
        assert_eq!(assets.len(), 2);
        assert_eq!(assets[0].name, "FPS.zip");
        assert_eq!(
            assets[1].download_url,
            "https://github.com/FufuLauncher/FufuLauncher--Plugins/releases/download/Plugins/FSR-Bridge-Plugin.zip"
        );
    }

    fn local_source(source: &str) -> Result<PathBuf, String> {
        match classify_source(source)? {
            ArchiveSource::Local(path) => Ok(path),
            ArchiveSource::Remote(url) => Err(format!("{url} 被判为远端地址")),
        }
    }

    #[test]
    fn drive_letter_paths_stay_local_instead_of_being_read_as_a_url_scheme() -> Result<(), String> {
        let source = r"C:\Users\tyc\Downloads\Compressed\FuFuPlugin.zip";
        assert_eq!(local_source(source)?, PathBuf::from(source));
        Ok(())
    }

    #[test]
    fn remote_and_unsupported_schemes_are_classified_by_scheme() -> Result<(), String> {
        match classify_source("https://example.com/FPS.zip")? {
            ArchiveSource::Remote(url) => assert_eq!(url.scheme(), "https"),
            ArchiveSource::Local(path) => return Err(format!("{} 被判为本地路径", path.display())),
        }
        assert_eq!(
            local_source("file:///C:/Users/tyc/FPS.zip")?,
            PathBuf::from(r"C:\Users\tyc\FPS.zip")
        );
        assert_eq!(
            local_source("Plugins\\FPS.zip")?,
            PathBuf::from(r"Plugins\FPS.zip")
        );
        let Err(error) = classify_source("ftp://example.com/FPS.zip") else {
            return Err("ftp 直链未被拒绝".into());
        };
        assert!(error.contains("不支持的直链类型：ftp"));
        Ok(())
    }

    #[tokio::test]
    async fn local_archive_is_copied_for_installation() -> Result<(), String> {
        let workspace = std::env::temp_dir().join(format!(
            "genshin-go-plugin-remote-test-{}",
            std::process::id()
        ));
        fs::create_dir_all(&workspace).map_err(|error| error.to_string())?;
        let archive = workspace.join("FuFuPlugin.zip");
        fs::write(&archive, b"plugin-archive").map_err(|error| error.to_string())?;

        let copied = download_archive(archive.to_string_lossy().into_owned()).await?;
        let bytes = fs::read(&copied).map_err(|error| error.to_string())?;

        let _ = fs::remove_file(&copied);
        let _ = fs::remove_dir_all(&workspace);
        assert_eq!(bytes, b"plugin-archive");
        Ok(())
    }
}
