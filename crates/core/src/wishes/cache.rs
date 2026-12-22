//! Read-only discovery of the game web cache that stores the latest wish link.
//!
//! The scanner never writes to the game directory and opens `data_2` with a
//! shared read handle so a running game client keeps its own file lock.

use super::gacha::{GachaLink, latest_link_from_cache};
use super::sync::SyncError;
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

/// Maximum cache file size accepted by one scan.
const MAX_CACHE_BYTES: u64 = 256 * 1024 * 1024;
const DATA_FOLDERS: [&str; 2] = ["YuanShen_Data", "GenshinImpact_Data"];
const SHARE_READ_WRITE_DELETE: u32 = 0x1 | 0x2 | 0x4;

#[derive(Debug, Default)]
struct CacheOverrides {
    cache_file: Option<PathBuf>,
    game_dir: Option<PathBuf>,
    log_file: Option<PathBuf>,
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Resolves the newest valid official link using configured and discovered
/// game directories plus the game's `output_log.txt` fallback.
pub fn resolve_gacha_link(game_dirs: &[PathBuf]) -> Result<GachaLink, SyncError> {
    let overrides = CacheOverrides {
        cache_file: env_path("GENSHIN_GO_WISH_CACHE_FILE"),
        game_dir: env_path("GENSHIN_GO_WISH_GAME_DIR"),
        log_file: env_path("GENSHIN_GO_WISH_LOG_FILE"),
    };
    resolve_with(game_dirs, &default_log_files(), &overrides)
}

fn resolve_with(
    game_dirs: &[PathBuf],
    default_log_files: &[PathBuf],
    overrides: &CacheOverrides,
) -> Result<GachaLink, SyncError> {
    if let Some(cache_file) = overrides.cache_file.as_deref() {
        return read_link_from_file(cache_file);
    }
    let candidates: Vec<PathBuf> = match overrides.game_dir.as_ref() {
        Some(directory) => vec![directory.clone()],
        None => game_dirs.to_vec(),
    };
    let mut data_dirs = Vec::new();
    for directory in &candidates {
        collect_data_dirs(directory, &mut data_dirs);
    }
    let mut saw_data_dir = !data_dirs.is_empty();
    let mut cache_path = find_latest_cache_in(&data_dirs);
    if cache_path.is_none() && overrides.game_dir.is_none() {
        let log_files: Vec<PathBuf> = match overrides.log_file.as_ref() {
            Some(path) => vec![path.clone()],
            None => default_log_files.to_vec(),
        };
        for log_file in &log_files {
            let Some(data_dir) = data_dir_from_log_file(log_file) else {
                continue;
            };
            let mut log_data_dirs = Vec::new();
            collect_data_dirs(&data_dir, &mut log_data_dirs);
            if !log_data_dirs.is_empty() {
                saw_data_dir = true;
            }
            if let Some(path) = find_latest_cache_in(&log_data_dirs) {
                cache_path = Some(path);
                break;
            }
        }
    }
    let Some(path) = cache_path else {
        return Err(if saw_data_dir {
            SyncError::CacheUnavailable
        } else {
            SyncError::GameDirNotFound
        });
    };
    read_link_from_file(&path)
}

fn read_link_from_file(path: &Path) -> Result<GachaLink, SyncError> {
    let bytes = read_cache_bytes(path)?;
    latest_link_from_cache(&bytes).ok_or(SyncError::HistoryNotOpened)
}

fn collect_data_dirs(directory: &Path, out: &mut Vec<PathBuf>) {
    if let Some(name) = directory.file_name().and_then(|name| name.to_str())
        && DATA_FOLDERS
            .iter()
            .any(|folder| folder.eq_ignore_ascii_case(name))
    {
        if !out.iter().any(|existing| existing == directory) {
            out.push(directory.to_path_buf());
        }
        return;
    }
    for folder in DATA_FOLDERS {
        let data = directory.join(folder);
        if data.is_dir() && !out.iter().any(|existing| existing == &data) {
            out.push(data);
        }
    }
}

fn find_latest_cache_in(data_dirs: &[PathBuf]) -> Option<PathBuf> {
    for data_dir in data_dirs {
        if let Some(path) = find_latest_cache(data_dir) {
            return Some(path);
        }
    }
    None
}

fn find_latest_cache(data_dir: &Path) -> Option<PathBuf> {
    let web_caches = data_dir.join("webCaches");
    let mut versions = Vec::new();
    for entry in fs::read_dir(&web_caches).ok()? {
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        versions.push((name.to_owned(), path));
    }
    versions.sort_by(|left, right| compare_versions(&right.0, &left.0));
    for (_, version_dir) in versions {
        let data_2 = version_dir.join("Cache").join("Cache_Data").join("data_2");
        if data_2.is_file() {
            return Some(data_2);
        }
    }
    None
}

fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let numeric = |value: &str| -> Vec<u64> {
        value
            .split(|character: char| !character.is_ascii_digit())
            .filter_map(|part| part.parse::<u64>().ok())
            .collect()
    };
    numeric(left)
        .cmp(&numeric(right))
        .then_with(|| left.cmp(right))
}

/// Returns candidate game `output_log.txt` files under the current user's
/// `AppData\LocalLow\miHoYo` folders for CN and Global installs.
pub fn default_log_files() -> Vec<PathBuf> {
    let Some(profile) = std::env::var_os("USERPROFILE") else {
        return Vec::new();
    };
    let local_low = PathBuf::from(profile)
        .join("AppData")
        .join("LocalLow")
        .join("miHoYo");
    vec![
        local_low.join("原神").join("output_log.txt"),
        local_low.join("Genshin Impact").join("output_log.txt"),
    ]
}

/// Extracts the game data folder path from `output_log.txt` text.
pub fn parse_data_folder_from_log(text: &str) -> Option<PathBuf> {
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(index) = lower.find("data folder") {
            let rest = line[index + "data folder".len()..].trim_start();
            let Some(rest) = rest.strip_prefix(':') else {
                continue;
            };
            let value = rest.trim().trim_matches('"').trim();
            if value.is_empty() {
                continue;
            }
            let path = PathBuf::from(value);
            if ends_with_data_folder(&path) {
                return Some(path);
            }
        }
        for folder in DATA_FOLDERS {
            if let Some(index) = line.find(folder) {
                let value = line[..index + folder.len()].trim().trim_matches('"').trim();
                if !value.is_empty() {
                    let path = PathBuf::from(value);
                    if ends_with_data_folder(&path) {
                        return Some(path);
                    }
                }
            }
        }
    }
    None
}

fn ends_with_data_folder(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            DATA_FOLDERS
                .iter()
                .any(|folder| folder.eq_ignore_ascii_case(name))
        })
}

fn data_dir_from_log_file(path: &Path) -> Option<PathBuf> {
    let mut file = open_shared_read(path).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    parse_data_folder_from_log(&text)
}

fn open_shared_read(path: &Path) -> std::io::Result<File> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ_WRITE_DELETE)
            .open(path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        File::open(path)
    }
}

/// Reads raw cache bytes through a shared read-only handle.
pub fn read_cache_bytes(path: &Path) -> Result<Vec<u8>, SyncError> {
    let mut file = open_shared_read(path).map_err(|_| SyncError::CacheUnavailable)?;
    let metadata = file.metadata().map_err(|_| SyncError::CacheUnavailable)?;
    if metadata.len() > MAX_CACHE_BYTES {
        return Err(SyncError::CacheUnavailable);
    }
    let capacity = usize::try_from(metadata.len()).unwrap_or(0);
    let mut bytes = Vec::with_capacity(capacity);
    file.read_to_end(&mut bytes)
        .map_err(|_| SyncError::CacheUnavailable)?;
    Ok(bytes)
}

#[cfg(test)]
fn cache_file_for(data_dir: &Path, version: &str) -> PathBuf {
    data_dir
        .join("webCaches")
        .join(version)
        .join("Cache")
        .join("Cache_Data")
        .join("data_2")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempTree(PathBuf);

    impl TempTree {
        fn new(name: &str) -> Result<Self, String> {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos());
            let path = std::env::temp_dir().join(format!(
                "genshin-go-wish-cache-{name}-{}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).map_err(|error| error.to_string())?;
            Ok(Self(path))
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn link_bytes(version: u64, token: &str) -> Vec<u8> {
        format!(
            "https://public-operation-hk4e.mihoyo.com/gacha_info/api/getGachaLog?game_biz=hk4e_cn&region=cn_gf01&timestamp={version}&authkey={token}"
        )
        .into_bytes()
    }

    fn write_cache(
        game_dir: &Path,
        data_folder: &str,
        version: &str,
        bytes: &[u8],
    ) -> Result<(), String> {
        let path = cache_file_for(&game_dir.join(data_folder), version);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(path, bytes).map_err(|error| error.to_string())
    }

    #[test]
    fn selects_latest_web_cache_version_and_reads_cn_and_global_links() -> Result<(), String> {
        let tree = TempTree::new("latest")?;
        let cn_game = tree.path().join("YuanShen_Game");
        let global_game = tree.path().join("Genshin Impact Game");
        write_cache(
            &cn_game,
            "YuanShen_Data",
            "7.2.0.0",
            &link_bytes(100, "old"),
        )?;
        write_cache(
            &cn_game,
            "YuanShen_Data",
            "7.10.0.0",
            &link_bytes(200, "new"),
        )?;
        write_cache(
            &global_game,
            "GenshinImpact_Data",
            "7.3.0.0",
            b"https://hk4e-api-os.hoyoverse.com/event/gacha_info/api/getGachaLog?game_biz=hk4e_global&region=os_asia&authkey=global-token",
        )?;

        let cn = resolve_with(&[cn_game], &[], &CacheOverrides::default())
            .map_err(|error| error.to_string())?;
        assert_eq!(cn.biz(), super::super::gacha::GameBiz::Cn);
        assert_eq!(cn.timestamp(), Some(200));

        let global = resolve_with(&[global_game], &[], &CacheOverrides::default())
            .map_err(|error| error.to_string())?;
        assert_eq!(global.biz(), super::super::gacha::GameBiz::Global);
        Ok(())
    }

    #[test]
    fn falls_back_to_output_log_when_configured_directory_is_missing() -> Result<(), String> {
        let tree = TempTree::new("log")?;
        let game = tree.path().join("Somewhere").join("Genshin Impact Game");
        let data = game.join("GenshinImpact_Data");
        write_cache(
            &game,
            "GenshinImpact_Data",
            "6.8.0.0",
            &link_bytes(300, "from-log"),
        )?;
        let log = tree.path().join("output_log.txt");
        let text = format!(
            "Initialize engine version: 2026-01-01\r\nData folder: {}\r\nPersistent folder: {}\r\n",
            data.display(),
            data.join("Persistent").display()
        );
        fs::write(&log, &text).map_err(|error| error.to_string())?;
        assert_eq!(parse_data_folder_from_log(&text), Some(data));
        let link = resolve_with(
            &[tree.path().join("missing")],
            &[log],
            &CacheOverrides::default(),
        )
        .map_err(|error| error.to_string())?;
        assert_eq!(link.timestamp(), Some(300));
        Ok(())
    }

    #[test]
    fn respects_explicit_cache_file_override_and_reports_missing_history() -> Result<(), String> {
        let tree = TempTree::new("override")?;
        let file = tree.path().join("data_2");
        fs::write(&file, link_bytes(400, "override")).map_err(|error| error.to_string())?;
        let overrides = CacheOverrides {
            cache_file: Some(file),
            game_dir: None,
            log_file: None,
        };
        let link = resolve_with(&[], &[], &overrides).map_err(|error| error.to_string())?;
        assert_eq!(link.timestamp(), Some(400));

        let missing = resolve_with(
            &[],
            &[],
            &CacheOverrides {
                cache_file: Some(tree.path().join("missing")),
                game_dir: None,
                log_file: None,
            },
        );
        assert!(matches!(missing, Err(SyncError::CacheUnavailable)));

        let empty = tree.path().join("empty_2");
        fs::write(&empty, b"\0\0not a wish link\0").map_err(|error| error.to_string())?;
        assert!(matches!(
            resolve_with(
                &[],
                &[],
                &CacheOverrides {
                    cache_file: Some(empty),
                    game_dir: None,
                    log_file: None,
                },
            ),
            Err(SyncError::HistoryNotOpened)
        ));
        Ok(())
    }

    #[test]
    fn reads_data_2_while_another_writer_keeps_it_open() -> Result<(), String> {
        let tree = TempTree::new("shared")?;
        let path = cache_file_for(tree.path(), "7.3.0.0");
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let bytes = link_bytes(500, "shared-token");
        fs::write(&path, &bytes).map_err(|error| error.to_string())?;
        #[cfg(target_os = "windows")]
        let _writer = {
            use std::os::windows::fs::OpenOptionsExt as _;
            fs::OpenOptions::new()
                .write(true)
                .share_mode(SHARE_READ_WRITE_DELETE)
                .open(&path)
                .map_err(|error| error.to_string())?
        };
        let loaded = read_cache_bytes(&path).map_err(|error| error.to_string())?;
        assert_eq!(loaded, bytes);
        assert_eq!(fs::read(&path).map_err(|error| error.to_string())?, bytes);
        Ok(())
    }

    #[test]
    fn version_comparison_orders_numeric_components() {
        assert_eq!(
            compare_versions("7.10.0.0", "7.3.0.0"),
            std::cmp::Ordering::Greater
        );
        assert_eq!(
            compare_versions("7.3.0.0", "7.3.0.1"),
            std::cmp::Ordering::Less
        );
    }
}
