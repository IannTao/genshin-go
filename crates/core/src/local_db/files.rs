use std::{
    fmt::Write as _,
    fs,
    hash::{BuildHasher, RandomState},
    io::Write as _,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

/// Reports whether `GENSHIN_GO_DATA_DIR` explicitly isolates this process's data directory.
#[must_use]
pub fn data_dir_is_isolated() -> bool {
    std::env::var_os("GENSHIN_GO_DATA_DIR").is_some()
}

/// Owns the local application data root directory and derives every managed path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppDataDir {
    root: PathBuf,
}

impl AppDataDir {
    /// Resolves `GENSHIN_GO_DATA_DIR` (must be absolute) or `LOCALAPPDATA/Genshin-Go`.
    pub fn resolve_default() -> Result<Self, String> {
        if let Some(directory) = std::env::var_os("GENSHIN_GO_DATA_DIR") {
            let directory = PathBuf::from(directory);
            if !directory.is_absolute() {
                return Err("GENSHIN_GO_DATA_DIR 必须是绝对路径".into());
            }
            return Ok(Self { root: directory });
        }
        std::env::var_os("LOCALAPPDATA")
            .map(|root| Self {
                root: PathBuf::from(root).join("Genshin-Go"),
            })
            .ok_or_else(|| "无法确定本机配置目录".into())
    }

    /// Validates and wraps an explicit data directory path (used by isolated hosts and fixtures).
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, String> {
        let root = root.into();
        if root.as_os_str().is_empty() {
            return Err("本机数据目录无效".into());
        }
        Ok(Self { root })
    }

    /// Returns the root application data directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns `<root>/launcher.sqlite3`.
    #[must_use]
    pub fn database_path(&self) -> PathBuf {
        self.root.join("launcher.sqlite3")
    }

    /// Returns `<root>/settings.json`.
    #[must_use]
    pub fn settings_path(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    /// Returns `<root>/game-install.json`.
    #[must_use]
    pub fn install_journal_path(&self) -> PathBuf {
        self.root.join("game-install.json")
    }

    /// Returns `<root>/game-data-v2.json`.
    #[must_use]
    pub fn game_data_v2_path(&self) -> PathBuf {
        self.root.join("game-data-v2.json")
    }

    /// Returns `<root>/encyclopedia-v3.json`.
    ///
    /// The versioned name keeps the typed runtime cache beside the older
    /// `encyclopedia.json` download, so a build that still reads the legacy
    /// asset never parses a v3 document as v2.
    #[must_use]
    pub fn encyclopedia_v3_path(&self) -> PathBuf {
        self.root.join("encyclopedia-v3.json")
    }

    /// Returns `<root>/image-cache`.
    #[must_use]
    pub fn image_cache_dir(&self) -> PathBuf {
        self.root.join("image-cache")
    }

    /// Returns `<root>/logs` for local, user-visible diagnostic logs.
    #[must_use]
    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    /// Returns `<root>/Plugins`.
    #[must_use]
    pub fn plugins_root(&self) -> PathBuf {
        self.root.join("Plugins")
    }

    /// Returns the legacy `<root>/plugins-state.json` imported once into SQLite.
    #[must_use]
    pub fn legacy_plugin_state_path(&self) -> PathBuf {
        self.root.join("plugins-state.json")
    }

    pub fn bucket_dir(&self, bucket: ArchiveBucket) -> PathBuf {
        self.root.join(bucket.folder_name())
    }

    pub fn write_bucket_archive(
        &self,
        bucket: ArchiveBucket,
        prefix: &str,
        extension: &str,
        bytes: &[u8],
    ) -> Result<PathBuf, String> {
        write_unique_in(&self.bucket_dir(bucket), prefix, extension, bytes)
    }

    pub fn write_bucket_series(
        &self,
        bucket: ArchiveBucket,
        prefix: &str,
        extension: &str,
        payloads: &[Vec<u8>],
    ) -> Result<Vec<PathBuf>, String> {
        let folder = self.bucket_dir(bucket);
        let unique = random_uuid();
        let mut written = Vec::with_capacity(payloads.len());
        for (index, bytes) in payloads.iter().enumerate() {
            let file_name = if index == 0 {
                format!("{prefix}-{unique}.{extension}")
            } else {
                format!("{prefix}-{unique}-{}.{extension}", index + 1)
            };
            let destination = folder.join(file_name);
            atomic_write(&destination, bytes)?;
            written.push(destination);
        }
        Ok(written)
    }
}

/// Identifies a local archive or pre-import backup subfolder under [`AppDataDir`].
#[derive(Clone, Copy)]
pub enum ArchiveBucket {
    WishBackups,
    WishExports,
    AchievementBackups,
    AchievementExports,
    InventoryBackups,
}

impl ArchiveBucket {
    const fn folder_name(self) -> &'static str {
        match self {
            Self::WishBackups => "wish-backups",
            Self::WishExports => "wish-exports",
            Self::AchievementBackups => "achievement-backups",
            Self::AchievementExports => "achievement-exports",
            Self::InventoryBackups => "inventory-backups",
        }
    }
}

/// Atomically writes `bytes` to `destination` via a neutral dot-prefixed temporary file.
pub fn atomic_write(destination: &Path, bytes: &[u8]) -> Result<(), String> {
    static WRITE_SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let parent = destination.parent().ok_or("配置路径无效")?;
    let parent_dir = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    fs::create_dir_all(parent_dir).map_err(|error| crate::player_error::io(&error).to_owned())?;
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| {
            log::warn!("系统时间早于 Unix 纪元：{error}");
            "系统时间异常，请检查系统时间后重试".to_owned()
        })?
        .as_nanos();
    let sequence = WRITE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let stem = destination
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("archive");
    let temporary = parent_dir.join(format!(
        ".{stem}.{}.{unique}.{sequence}.tmp",
        std::process::id()
    ));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)
            .map_err(|error| crate::player_error::io(&error).to_owned())?;
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|error| crate::player_error::io(&error).to_owned())?;
        drop(file);
        replace_file(&temporary, destination)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

pub fn write_unique_in(
    folder: &Path,
    prefix: &str,
    extension: &str,
    bytes: &[u8],
) -> Result<PathBuf, String> {
    let unique = random_uuid();
    let file = folder.join(format!("{prefix}-{unique}.{extension}"));
    atomic_write(&file, bytes)?;
    Ok(file)
}

#[cfg(target_os = "windows")]
fn replace_file(from: &Path, to: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::Storage::FileSystem::{
            MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
        },
        core::PCWSTR,
    };

    let from: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
    let to: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut attempt = 0_u32;
    loop {
        #[expect(
            unsafe_code,
            reason = "Windows atomically replaces the file using two live UTF-16 paths"
        )]
        let result = unsafe {
            MoveFileExW(
                PCWSTR(from.as_ptr()),
                PCWSTR(to.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        match result {
            Ok(()) => return Ok(()),
            Err(error) if attempt < 9 && is_transient_replace_error(&error) => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(u64::from(attempt) * 2));
            }
            Err(error) => {
                log::warn!("替换目标文件失败：{error}");
                return Err("无法写入目标文件，请检查目录权限或磁盘空间后重试。".to_owned());
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn is_transient_replace_error(error: &windows::core::Error) -> bool {
    let raw = error.code().0.cast_unsigned();
    // Windows Defender, Search Indexer, or backup filters can briefly hold a
    // freshly written file, so MoveFileExW reports access denied or a sharing
    // violation until the scan releases its handle.
    raw == 0x8007_0005 || raw == 0x8007_0020
}

#[cfg(not(target_os = "windows"))]
fn replace_file(from: &Path, to: &Path) -> Result<(), String> {
    fs::rename(from, to).map_err(|error| crate::player_error::io(&error).to_owned())
}

fn random_u64() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0_u128, |duration| duration.as_nanos());
    RandomState::new().hash_one((seq, nanos, std::process::id()))
}

/// Generates a 32-bit random nonce for tests without platform-specific APIs or `unsafe` blocks.
#[cfg(test)]
pub fn random_u32() -> u32 {
    let bytes = random_u64().to_ne_bytes();
    u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// Generates an RFC 4122 UUID v4 string without platform-specific APIs or `unsafe` blocks.
pub fn random_uuid() -> String {
    let high = random_u64().to_ne_bytes();
    let low = random_u64().to_ne_bytes();
    let mut bytes = [0_u8; 16];
    bytes[..8].copy_from_slice(&high);
    bytes[8..].copy_from_slice(&low);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    let mut formatted = String::with_capacity(36);
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            formatted.push('-');
        }
        let _ = write!(formatted, "{byte:02X}");
    }
    formatted
}
