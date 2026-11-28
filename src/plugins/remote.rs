//! Windows access to the preset plugin release and plugin archive downloads.

use super::PluginAsset;
use futures_util::StreamExt;
use serde::Deserialize;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

const REPO_URL: &str = "https://github.com/FufuLauncher/FufuLauncher--Plugins";
const RELEASE_API_URL: &str =
    "https://api.github.com/repos/FufuLauncher/FufuLauncher--Plugins/releases/tags/Plugins";
const RELEASE_PAGE_URL: &str =
    "https://github.com/FufuLauncher/FufuLauncher--Plugins/releases/tag/Plugins";
const DOWNLOAD_MARKER: &str = "/releases/download/Plugins/";
const USER_AGENT: &str = "Genshin-Go";
const MAX_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;

/// Resolves the preset catalog, preferring a local override when configured.
pub(crate) async fn fetch_catalog() -> Result<Vec<PluginAsset>, String> {
    if let Some(assets) = local_catalog_override()? {
        return Ok(assets);
    }
    let api_error = match fetch_release_assets().await {
        Ok(assets) if !assets.is_empty() => return Ok(assets),
        Ok(_) => "GitHub Release 未提供 .zip 资产".to_owned(),
        Err(error) => error,
    };
    match fetch_page_assets().await {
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
pub(crate) async fn download_archive(source: String) -> Result<PathBuf, String> {
    let destination = std::env::temp_dir().join(format!(
        "genshin-go-plugin-{}-{}.zip",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    if let Ok(parsed) = url::Url::parse(&source) {
        match parsed.scheme() {
            "http" | "https" => http_download(&parsed, &destination).await?,
            "file" => {
                let path = parsed
                    .to_file_path()
                    .map_err(|()| format!("file 直链路径无效：{source}"))?;
                if !path.is_file() {
                    return Err(format!("未找到插件压缩包：{}", path.to_string_lossy()));
                }
                fs::copy(&path, &destination)
                    .map_err(|error| format!("读取本地压缩包失败：{error}"))?;
            }
            scheme => return Err(format!("不支持的直链类型：{scheme}")),
        }
    } else {
        let path = Path::new(&source);
        if !path.is_file() {
            return Err(format!("未找到插件压缩包：{source}"));
        }
        fs::copy(path, &destination).map_err(|error| format!("读取本地压缩包失败：{error}"))?;
    }
    Ok(destination)
}

/// Installs one plugin archive off the async executor.
pub(super) async fn install_offscreen(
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

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .redirect(reqwest::redirect::Policy::limited(5))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| format!("创建网络客户端失败：{error}"))
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct Release {
    assets: Vec<ReleaseAsset>,
}

async fn fetch_release_assets() -> Result<Vec<PluginAsset>, String> {
    let response = client()?
        .get(RELEASE_API_URL)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| format!("访问 GitHub 接口失败：{error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("GitHub 接口返回 {status}"));
    }
    let release = response
        .bytes()
        .await
        .map_err(|error| format!("读取 GitHub 接口响应失败：{error}"))?;
    let release: Release = serde_json::from_slice(&release)
        .map_err(|error| format!("解析 GitHub 接口响应失败：{error}"))?;
    Ok(release
        .assets
        .into_iter()
        .filter(|asset| asset.name.to_ascii_lowercase().ends_with(".zip"))
        .map(|asset| PluginAsset {
            name: asset.name,
            download_url: asset.browser_download_url,
        })
        .collect())
}

async fn fetch_page_assets() -> Result<Vec<PluginAsset>, String> {
    let response = client()?
        .get(RELEASE_PAGE_URL)
        .send()
        .await
        .map_err(|error| format!("访问 GitHub 页面失败：{error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("GitHub 页面返回 {status}"));
    }
    let html = response
        .text()
        .await
        .map_err(|error| format!("读取 GitHub 页面失败：{error}"))?;
    let assets = parse_release_page_assets(&html);
    if assets.is_empty() {
        return Err("页面解析未找到 .zip 资产".into());
    }
    Ok(assets)
}

/// Extracts the `.zip` asset links from a release page's HTML markup.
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
        let download_url = if let Some(url) = asset.url {
            url
        } else {
            let Some(relative) = asset.path.as_deref() else {
                return Err(format!("插件仓库条目缺少下载地址：{}", asset.name));
            };
            url::Url::from_file_path(base.join(relative))
                .map_err(|()| format!("插件仓库路径无效：{relative}"))?
                .to_string()
        };
        assets.push(PluginAsset {
            name: asset.name,
            download_url,
        });
    }
    Ok(Some(assets))
}

async fn http_download(url: &url::Url, destination: &Path) -> Result<(), String> {
    let response = client()?
        .get(url.clone())
        .send()
        .await
        .map_err(|error| format!("下载插件压缩包失败：{error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("下载插件压缩包失败：服务器返回 {status}"));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_ARCHIVE_BYTES)
    {
        return Err("插件压缩包超出大小限制".into());
    }
    let mut file =
        fs::File::create(destination).map_err(|error| format!("创建临时文件失败：{error}"))?;
    let mut stream = response.bytes_stream();
    let mut written: u64 = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| format!("下载插件压缩包失败：{error}"))?;
        written += chunk.len() as u64;
        if written > MAX_ARCHIVE_BYTES {
            let _ = fs::remove_file(destination);
            return Err("插件压缩包超出大小限制".into());
        }
        file.write_all(&chunk)
            .map_err(|error| format!("写入临时文件失败：{error}"))?;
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
        assert_eq!(assets[1].name, "插件.zip");
    }
}
