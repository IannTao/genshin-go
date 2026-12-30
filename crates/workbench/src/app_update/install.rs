//! Replacing the installed app, the rollback archive, and the helper that
//! finishes an update after the running app exits.
//!
//! The app itself only *prepares* an install: it checks that the app
//! directory is writable, writes a rollback archive of the current version,
//! records the intent in `updates/state.json` and starts a hidden helper
//! (`--internal-update-apply <pid> <archive>`). The helper waits for the app
//! to exit, then stages and swaps the archive with [`nsh_updater`] so the
//! running executable can be renamed while it is still mapped.
//!
//! Tests never replace anything: `GENSHIN_GO_APP_UPDATE_APPLY=noop` stages the
//! archive (which validates it) and drops it again.

use super::{
    UpdateError, UpdateFailureKind, UpdatePhase, UpdateState, available_bytes, load_state, unix_now,
};
use genshin_go_core::local_db::AppDataDir;
use genshin_go_core::local_db::atomic_write;
use nsh_updater::install::Installation;
use semver::Version;
use sha2::{Digest as _, Sha256};
use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Hidden helper argument that replaces the app after its parent exits.
pub(crate) const HELPER_FLAG: &str = "--internal-update-apply";
/// Environment variable that turns a real swap into a staged dry run.
const APPLY_ENV: &str = "GENSHIN_GO_APP_UPDATE_APPLY";
/// How long the helper waits for the app process to exit.
const PARENT_EXIT_TIMEOUT: Duration = Duration::from_secs(120);
/// First poll interval while waiting for the parent process.
const PARENT_POLL: Duration = Duration::from_millis(50);
/// Entries an update archive may hold.
const MAX_ENTRIES: usize = 5000;
/// Uncompressed bytes an update archive may hold.
const MAX_UNPACKED: u64 = 2 * 1024 * 1024 * 1024;
/// Rollback archives older than this are removed at startup.
const ROLLBACK_RETENTION_SECS: u64 = 90 * 24 * 60 * 60;
/// Every rollback archive starts with this.
const ROLLBACK_PREFIX: &str = "Genshin-Go-";
/// Free space kept after writing a rollback archive.
const ROLLBACK_SPACE_MARGIN: u64 = 64 * 1024 * 1024;
/// Largest helper log kept, in bytes.
const HELPER_LOG_LIMIT: u64 = 256 * 1024;
/// Windows `CREATE_NO_WINDOW`: the helper has no console or window.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The running app on disk and the paths the installer needs.
pub(super) struct ResolvedInstallation {
    /// The installation replaced by an update.
    pub(super) installation: Installation,
    /// The app directory holding the executable, `nsh/` and the agent.
    pub(super) root: PathBuf,
    /// The running executable, under `root`.
    pub(super) executable: PathBuf,
}

/// Resolves the packaged installation of the running executable.
///
/// A development host (`cargo run`, `nsh run`) holds no packaged
/// `nsh/assets/nsh-updater.json`, so it has no installation to replace.
pub(super) fn current_installation() -> Option<ResolvedInstallation> {
    let executable = std::env::current_exe().ok()?;
    let root = executable.parent()?.to_path_buf();
    let config = fs::read(
        root.join("nsh")
            .join("assets")
            .join(nsh_updater::CONFIG_ASSET),
    )
    .ok()?;
    let id = config_id(&config)?;
    let installation = Installation::current(&id, &config)?;
    Some(ResolvedInstallation {
        installation,
        root,
        executable,
    })
}

fn config_id(config: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(config).ok()?;
    value
        .get("id")?
        .as_str()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
}

/// Whether this process only simulates the swap (`APPLY=noop`).
pub(super) fn apply_is_noop() -> bool {
    std::env::var(APPLY_ENV).is_ok_and(|value| value.trim().eq_ignore_ascii_case("noop"))
}

/// Returns the updates directory under the app data root.
pub(super) fn app_updates_dir() -> Option<PathBuf> {
    AppDataDir::resolve_default()
        .ok()
        .map(|directory| directory.root().join("updates"))
}

/// Largest metadata document read out of an update archive.
const MAX_METADATA_BYTES: u64 = 1024 * 1024;
/// Relative path of the `QuickJS` bytecode bundle in the app directory.
const BYTECODE_PATH: &str = "nsh/bundle.nshc";
/// Relative path of the generated app manifest.
const APP_MANIFEST_PATH: &str = "nsh/app.json";
/// Relative path of the installer's update config asset.
const UPDATER_MANIFEST_PATH: &str = "nsh/assets/nsh-updater.json";
/// Relative path of the app icon shipped next to the manifests.
const ICON_PATH: &str = "nsh/icon.ico";
/// Relative path of the first-party in-game agent.
const AGENT_PATH: &str = "GenshinGoAgent/GenshinGoAgent.dll";

/// Which kind of archive [`audit_archive`] is checking.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ArchiveMode {
    /// A downloaded release archive; must hold the full TSX layout.
    Update,
    /// A local rollback archive recorded before an update. Archives written
    /// by a pre-TSX installation have no bytecode bundle and stay restorable.
    Rollback,
}

/// Checks an archive against everything [`Installation::stage`] will trust.
///
/// The release pipeline writes the same limits into
/// `scripts/assert-app-package.ps1`; a rejected archive never reaches the
/// installed app, and a failed `stage` leaves the current version untouched.
pub(super) fn audit_archive(
    resolved: &ResolvedInstallation,
    archive: &Path,
    expected_version: &Version,
    mode: ArchiveMode,
) -> Result<(), UpdateError> {
    audit_archive_with_limits(
        resolved,
        archive,
        expected_version,
        mode,
        MAX_ENTRIES,
        MAX_UNPACKED,
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass validates archive limits, required entries and metadata consistency"
)]
fn audit_archive_with_limits(
    resolved: &ResolvedInstallation,
    archive: &Path,
    expected_version: &Version,
    mode: ArchiveMode,
    max_entries: usize,
    max_unpacked: u64,
) -> Result<(), UpdateError> {
    let root_name = resolved
        .root
        .file_name()
        .and_then(OsStr::to_str)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| invalid_archive("应用目录名称无效"))?;
    let executable = resolved
        .executable
        .strip_prefix(&resolved.root)
        .map_err(|_| invalid_archive("可执行文件不在应用目录内"))?;
    let expected_executable = format!(
        "{root_name}/{}",
        executable.to_string_lossy().replace('\\', "/")
    );
    let expected_app_manifest = format!("{root_name}/{APP_MANIFEST_PATH}");
    let expected_updater_manifest = format!("{root_name}/{UPDATER_MANIFEST_PATH}");
    let expected_bytecode = format!("{root_name}/{BYTECODE_PATH}");
    let expected_icon = format!("{root_name}/{ICON_PATH}");
    let expected_agent = format!("{root_name}/{AGENT_PATH}");
    let installed_config = fs::read(
        resolved
            .root
            .join("nsh")
            .join("assets")
            .join(nsh_updater::CONFIG_ASSET),
    )
    .map_err(|error| invalid_archive(format!("读取当前应用元数据失败：{error}")))?;
    let installed_id =
        config_id(&installed_config).ok_or_else(|| invalid_archive("当前应用元数据缺少 id"))?;
    let file =
        File::open(archive).map_err(|error| storage_error(format!("打开更新包失败：{error}")))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|error| invalid_archive(format!("更新包不是有效 zip：{error}")))?;
    let entries = zip.len();
    if entries == 0 {
        return Err(invalid_archive("更新包为空"));
    }
    if entries > max_entries {
        return Err(invalid_archive(format!(
            "更新包条目过多（{entries}），已拒绝安装"
        )));
    }
    let mut total = 0_u64;
    let mut names = std::collections::HashSet::new();
    let mut executable_found = false;
    let mut bytecode_found = false;
    let mut icon_found = false;
    let mut agent_found = false;
    let mut app_metadata_text: Option<String> = None;
    let mut updater_metadata_text: Option<String> = None;
    for index in 0..entries {
        let mut entry = zip
            .by_index(index)
            .map_err(|error| invalid_archive(format!("读取更新包条目失败：{error}")))?;
        let name = entry
            .name()
            .map_err(|error| invalid_archive(format!("读取更新包条目失败：{error}")))?
            .into_owned();
        if entry.is_symlink()
            || entry
                .unix_mode()
                .is_some_and(|mode| mode & 0o170_000 == 0o120_000)
            || entry.external_attributes() & 0x400 != 0
        {
            return Err(invalid_archive(format!("更新包包含链接条目：{name}")));
        }
        let normalized = name.replace('\\', "/");
        validate_entry(&normalized, root_name)?;
        if !names.insert(normalized.clone()) {
            return Err(invalid_archive(format!("更新包包含重复条目：{normalized}")));
        }
        total = total.saturating_add(entry.size());
        if total > max_unpacked {
            return Err(invalid_archive("更新包解压体积超过 2 GiB，已拒绝安装"));
        }
        if normalized == expected_executable && !entry.is_dir() {
            executable_found = true;
        } else if normalized == expected_bytecode && !entry.is_dir() {
            if entry.size() == 0 {
                return Err(invalid_archive("更新包的字节码包为空"));
            }
            bytecode_found = true;
        } else if normalized == expected_agent && !entry.is_dir() {
            agent_found = true;
        } else if normalized == expected_icon && !entry.is_dir() {
            if entry.size() == 0 {
                return Err(invalid_archive("更新包的图标清单为空"));
            }
            icon_found = true;
        } else if normalized == expected_app_manifest && !entry.is_dir() {
            let size = entry.size();
            app_metadata_text = Some(read_archive_text(&mut entry, size, APP_MANIFEST_PATH)?);
        } else if normalized == expected_updater_manifest && !entry.is_dir() {
            let size = entry.size();
            updater_metadata_text =
                Some(read_archive_text(&mut entry, size, UPDATER_MANIFEST_PATH)?);
        }
    }
    if !executable_found {
        return Err(invalid_archive(format!(
            "更新包缺少可执行文件 {expected_executable}"
        )));
    }
    if !bytecode_found && mode == ArchiveMode::Update {
        return Err(invalid_archive(format!(
            "更新包缺少字节码包 {expected_bytecode}"
        )));
    }
    if !icon_found {
        return Err(invalid_archive(format!(
            "更新包缺少应用图标清单 {expected_icon}"
        )));
    }
    if !agent_found {
        return Err(invalid_archive(format!(
            "更新包缺少游戏内代理 {expected_agent}"
        )));
    }
    let app_metadata = parse_archive_identity(
        app_metadata_text
            .as_deref()
            .ok_or_else(|| invalid_archive(format!("更新包缺少 {expected_app_manifest}")))?,
        APP_MANIFEST_PATH,
    )?;
    let updater_metadata = parse_archive_identity(
        updater_metadata_text
            .as_deref()
            .ok_or_else(|| invalid_archive(format!("更新包缺少 {expected_updater_manifest}")))?,
        UPDATER_MANIFEST_PATH,
    )?;
    if app_metadata.0 != installed_id || updater_metadata.0 != installed_id {
        return Err(invalid_archive(format!(
            "更新包应用 id 与当前应用不一致：{} / {} != {installed_id}",
            app_metadata.0, updater_metadata.0
        )));
    }
    if app_metadata.1 != updater_metadata.1 {
        return Err(invalid_archive(format!(
            "更新包元数据版本不一致：{} != {}",
            app_metadata.1, updater_metadata.1
        )));
    }
    let archive_version = Version::parse(&app_metadata.1)
        .map_err(|_| invalid_archive(format!("更新包版本号无效：{}", app_metadata.1)))?;
    if archive_version != *expected_version {
        return Err(invalid_archive(format!(
            "更新包版本 {archive_version} 与目标版本 {expected_version} 不一致"
        )));
    }
    Ok(())
}

fn read_archive_text(
    entry: &mut impl std::io::Read,
    size: u64,
    name: &str,
) -> Result<String, UpdateError> {
    if size > MAX_METADATA_BYTES {
        return Err(invalid_archive(format!("更新包元数据过大：{name}")));
    }
    let mut text = String::new();
    entry
        .read_to_string(&mut text)
        .map_err(|error| invalid_archive(format!("读取更新包元数据失败：{name}：{error}")))?;
    Ok(text)
}

fn parse_archive_identity(text: &str, name: &str) -> Result<(String, String), UpdateError> {
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|error| invalid_archive(format!("更新包元数据不是有效 JSON：{name}：{error}")))?;
    let field = |key: &str| -> Result<String, UpdateError> {
        value
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| invalid_archive(format!("更新包元数据缺少 {key}：{name}")))
    };
    Ok((field("id")?, field("version")?))
}

fn validate_entry(name: &str, root_name: &str) -> Result<(), UpdateError> {
    if name.is_empty() {
        return Err(invalid_archive("更新包包含空条目"));
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return Err(invalid_archive(format!("更新包包含绝对路径：{name}")));
    }
    let segments = name
        .trim_end_matches(['/', '\\'])
        .split(['/', '\\'])
        .collect::<Vec<_>>();
    if segments
        .iter()
        .any(|segment| segment.is_empty() || *segment == "." || *segment == "..")
    {
        return Err(invalid_archive(format!("更新包包含穿越路径：{name}")));
    }
    if segments.iter().any(|segment| segment.contains(':')) {
        return Err(invalid_archive(format!("更新包包含盘符路径：{name}")));
    }
    if segments.first().copied() != Some(root_name) {
        return Err(invalid_archive(format!(
            "更新包必须只有单一根目录 {root_name}/：{name}"
        )));
    }
    if segments.len() < 2 && !name.ends_with(['/', '\\']) {
        return Err(invalid_archive(format!("更新包包含不安全的根条目：{name}")));
    }
    Ok(())
}

fn invalid_archive(detail: impl Into<String>) -> UpdateError {
    UpdateError::with_detail(UpdateFailureKind::InvalidArchive, detail)
}

fn storage_error(detail: impl Into<String>) -> UpdateError {
    UpdateError::with_detail(UpdateFailureKind::Storage, detail)
}

fn rollback_error(detail: impl Into<String>) -> UpdateError {
    UpdateError::with_detail(UpdateFailureKind::RollbackUnavailable, detail)
}

/// A rollback archive written before replacing the app.
pub(super) struct BackupArchive {
    /// Absolute path of the finished archive.
    pub(super) path: PathBuf,
    /// SHA-256 of the finished archive.
    pub(super) sha256: String,
}

/// Backs up the app directory before it is replaced.
///
/// The archive lives under `<app data>/updates/rollback` and holds only app
/// files (the executable, `nsh/`, the agent): user data stays in the app data
/// directory and is never touched.
pub(super) fn backup_current(
    root: &Path,
    rollback_dir: &Path,
    version: &Version,
) -> Result<BackupArchive, UpdateError> {
    let root_name = root
        .file_name()
        .and_then(OsStr::to_str)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| storage_error("应用目录名称无效"))?;
    let entries = collect_backup_entries(root, root_name)?;
    let total = entries.iter().map(|entry| entry.size).sum::<u64>();
    fs::create_dir_all(rollback_dir)
        .map_err(|error| storage_error(format!("创建回滚目录失败：{error}")))?;
    let free = available_bytes(rollback_dir)
        .map_err(|error| storage_error(format!("读取磁盘空间失败：{error}")))?;
    if free < total.saturating_add(ROLLBACK_SPACE_MARGIN) {
        prune_rollbacks(rollback_dir, None);
        let free = available_bytes(rollback_dir)
            .map_err(|error| storage_error(format!("读取磁盘空间失败：{error}")))?;
        if free < total.saturating_add(ROLLBACK_SPACE_MARGIN) {
            return Err(UpdateError::with_detail(
                UpdateFailureKind::DiskFull,
                "磁盘空间不足，无法备份当前版本，请清理后重试",
            ));
        }
    }
    let file_name = rollback_file_name(version);
    let destination = rollback_dir.join(&file_name);
    let part = rollback_dir.join(format!(".{file_name}.part"));
    if let Err(error) = write_rollback_archive(&entries, &part) {
        let _ = fs::remove_file(&part);
        return Err(error);
    }
    let sha256 = match file_sha256(&part) {
        Ok(sha256) => sha256,
        Err(error) => {
            let _ = fs::remove_file(&part);
            return Err(error);
        }
    };
    if destination.exists() {
        fs::remove_file(&destination)
            .map_err(|error| storage_error(format!("替换旧回滚包失败：{error}")))?;
    }
    fs::rename(&part, &destination).map_err(|error| {
        let _ = fs::remove_file(&part);
        storage_error(format!("保存回滚包失败：{error}"))
    })?;
    prune_rollbacks(rollback_dir, Some(&destination));
    Ok(BackupArchive {
        path: destination,
        sha256,
    })
}

struct BackupEntry {
    name: String,
    source: PathBuf,
    size: u64,
}

fn collect_backup_entries(root: &Path, root_name: &str) -> Result<Vec<BackupEntry>, UpdateError> {
    let mut entries = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let children = fs::read_dir(&directory)
            .map_err(|error| storage_error(format!("读取应用目录失败：{error}")))?;
        for child in children {
            let child =
                child.map_err(|error| storage_error(format!("读取应用目录失败：{error}")))?;
            let path = child.path();
            let name = child.file_name();
            let name_text = name.to_string_lossy();
            // Staged updates and displaced old files are not part of the app.
            if name_text.starts_with(".nsh-updater-") {
                continue;
            }
            let file_type = child
                .file_type()
                .map_err(|error| storage_error(format!("读取应用目录条目失败：{error}")))?;
            if file_type.is_symlink() {
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .map_err(|_| storage_error("应用目录条目不在应用目录内"))?;
            if file_type.is_dir() {
                pending.push(path);
                continue;
            }
            let size = child
                .metadata()
                .map_err(|error| storage_error(format!("读取应用目录条目失败：{error}")))?
                .len();
            let name = format!(
                "{root_name}/{}",
                relative.to_string_lossy().replace('\\', "/")
            );
            entries.push(BackupEntry {
                name,
                source: path,
                size,
            });
        }
    }
    entries.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(entries)
}

fn write_rollback_archive(entries: &[BackupEntry], destination: &Path) -> Result<(), UpdateError> {
    let file = File::create(destination)
        .map_err(|error| storage_error(format!("创建回滚包失败：{error}")))?;
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for entry in entries {
        writer
            .start_file(&entry.name, options)
            .map_err(|error| storage_error(format!("写入回滚包失败：{error}")))?;
        let mut source = File::open(&entry.source)
            .map_err(|error| storage_error(format!("读取应用文件失败：{error}")))?;
        std::io::copy(&mut source, &mut writer)
            .map_err(|error| storage_error(format!("写入回滚包失败：{error}")))?;
    }
    writer
        .finish()
        .map_err(|error| storage_error(format!("写入回滚包失败：{error}")))?;
    Ok(())
}

fn file_sha256(path: &Path) -> Result<String, UpdateError> {
    let mut file =
        File::open(path).map_err(|error| storage_error(format!("读取回滚包失败：{error}")))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| storage_error(format!("读取回滚包失败：{error}")))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(crate::hex::encode_lower(&hasher.finalize()))
}

/// Returns the only file name a rollback archive may use.
pub(super) fn rollback_file_name(version: &Version) -> String {
    format!("{ROLLBACK_PREFIX}{version}.zip")
}

fn rollback_version(name: &str) -> Option<Version> {
    let version = name.strip_prefix(ROLLBACK_PREFIX)?.strip_suffix(".zip")?;
    Version::parse(version).ok()
}

/// Verifies a recorded rollback archive: its name, hash and readability.
pub(super) fn verify_rollback(
    path: &Path,
    sha256: &str,
    version: &Version,
) -> Result<(), UpdateError> {
    let name = path
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or_else(|| rollback_error("回滚包名称无效"))?;
    if name != rollback_file_name(version) {
        return Err(rollback_error("回滚包名称与记录的版本不符"));
    }
    if !path.is_file() {
        return Err(rollback_error("回滚包已不存在，请重新检查更新"));
    }
    let actual = file_sha256(path)?;
    if !actual.eq_ignore_ascii_case(sha256) {
        return Err(UpdateError::with_detail(
            UpdateFailureKind::RollbackVerification,
            "回滚包校验失败，已拒绝回滚",
        ));
    }
    Ok(())
}

/// Removes expired rollback archives and keeps at most the newest one.
pub(super) fn cleanup_rollbacks(rollback_dir: &Path) {
    prune_rollbacks(rollback_dir, None);
}

fn prune_rollbacks(rollback_dir: &Path, keep: Option<&Path>) {
    let Ok(entries) = fs::read_dir(rollback_dir) else {
        return;
    };
    let now = u64::try_from(unix_now().max(0)).unwrap_or_default();
    let mut archives = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(OsStr::to_str) else {
            continue;
        };
        if name.starts_with('.')
            && Path::new(name)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("part"))
        {
            let _ = fs::remove_file(&path);
            continue;
        }
        if rollback_version(name).is_none() {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |modified| modified.as_secs());
        archives.push((modified, path));
    }
    archives.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    for (index, (modified, path)) in archives.into_iter().enumerate() {
        let expired = now.saturating_sub(modified) >= ROLLBACK_RETENTION_SECS;
        // Startup cleanup passes no explicit `keep`: it must retain the newest
        // archive so the rollback card still works after a restart.
        let keep_this = (if let Some(keep) = keep {
            keep == path
        } else {
            index == 0
        }) && !expired;
        if !keep_this {
            let _ = fs::remove_file(path);
        }
    }
}

/// A cross-process guard against two launchers installing at once.
pub(super) struct InstallLock {
    path: PathBuf,
    pid: u32,
}

impl InstallLock {
    /// Takes `updates/.lock`, taking over a lock left by a dead process.
    pub(super) fn acquire(path: &Path) -> Result<Self, UpdateError> {
        let pid = std::process::id();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| storage_error(format!("创建更新目录失败：{error}")))?;
        }
        for _ in 0..2 {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut file) => {
                    let _ = writeln!(file, "{pid}");
                    return Ok(Self {
                        path: path.to_owned(),
                        pid,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    let owner = fs::read_to_string(path)
                        .ok()
                        .and_then(|text| text.trim().parse::<u32>().ok());
                    if owner.is_some_and(|owner| !process_exited(owner)) {
                        return Err(UpdateError::with_detail(
                            UpdateFailureKind::Busy,
                            "另一个 Genshin-Go 窗口正在安装更新，请关闭其他窗口后重试",
                        ));
                    }
                    let _ = fs::remove_file(path);
                }
                Err(error) => {
                    return Err(storage_error(format!("创建更新锁失败：{error}")));
                }
            }
        }
        Err(UpdateError::with_detail(
            UpdateFailureKind::Busy,
            "无法获取更新锁，请关闭其他 Genshin-Go 窗口后重试",
        ))
    }
}

impl Drop for InstallLock {
    fn drop(&mut self) {
        let owner = fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok());
        if owner == Some(self.pid) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Removes `updates/.lock` when its owner is gone.
pub(super) fn remove_stale_lock(path: &Path) {
    let owner = fs::read_to_string(path)
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok());
    if owner.is_none_or(process_exited) {
        let _ = fs::remove_file(path);
    }
}

/// Whether `pid` is confirmed to have exited.
///
/// A query failure (such as access denied) reports a live process, so a lock
/// or staged directory is never taken from something we cannot inspect.
#[expect(
    unsafe_code,
    reason = "Windows reports whether a process is still running through an owned kernel handle"
)]
fn process_exited(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    const STILL_ACTIVE: u32 = 259;
    if pid == 0 {
        return true;
    }
    match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(handle) => {
            let mut code = 0_u32;
            let exited = unsafe { GetExitCodeProcess(handle, &raw mut code) }.is_ok()
                && code != STILL_ACTIVE;
            let _ = unsafe { CloseHandle(handle) };
            exited
        }
        Err(error) => error.code() == ERROR_INVALID_PARAMETER.to_hresult(),
    }
}

/// Waits until `pid` has exited, or fails after `timeout`.
pub(super) fn wait_for_parent_exit(pid: u32, timeout: Duration) -> Result<(), String> {
    if pid == std::process::id() {
        return Err("更新 helper 不能等待自身退出".into());
    }
    let deadline = Instant::now() + timeout;
    let mut interval = PARENT_POLL;
    loop {
        if process_exited(pid) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("等待原进程退出超时（PID {pid}）"));
        }
        std::thread::sleep(interval);
        interval = interval.saturating_mul(2).min(Duration::from_millis(500));
    }
}

/// Stages `archive` and swaps it in; `None` under `APPLY=noop` (staged only).
pub(super) fn apply_installation(
    resolved: &ResolvedInstallation,
    archive: &Path,
) -> Result<Option<PathBuf>, UpdateError> {
    let staged = resolved
        .installation
        .stage(archive)
        .map_err(|error| install_error(&error))?;
    if apply_is_noop() {
        drop(staged);
        return Ok(None);
    }
    staged
        .finish()
        .map(Some)
        .map_err(|error| install_error(&error))
}

fn install_error(error: &nsh_updater::Error) -> UpdateError {
    if let nsh_updater::Error::Io(io) = &error {
        if matches!(io.raw_os_error(), Some(5 | 32 | 33)) {
            return UpdateError::with_detail(
                UpdateFailureKind::Busy,
                "更新文件正被占用，请关闭其他 Genshin-Go 窗口后重试",
            );
        }
        if io.kind() == std::io::ErrorKind::PermissionDenied {
            return UpdateError::with_detail(
                UpdateFailureKind::ReadOnlyDirectory,
                "没有写入应用目录的权限，请从发布页手动下载新版本",
            );
        }
    }
    UpdateError::with_detail(UpdateFailureKind::Helper, format!("安装更新失败：{error}"))
}

/// Starts the new executable after a successful swap.
pub(super) fn start_installed(executable: &Path) -> Result<(), UpdateError> {
    let mut command = Command::new(executable);
    if let Some(directory) = executable.parent() {
        command.current_dir(directory);
    }
    command.spawn().map(drop).map_err(|error| {
        UpdateError::with_detail(
            UpdateFailureKind::Helper,
            format!("启动新版本失败：{error}"),
        )
    })
}

/// Starts the hidden helper that replaces the app once this process exits.
pub(super) fn spawn_helper(archive: &Path) -> Result<u32, UpdateError> {
    let executable = std::env::current_exe().map_err(|error| {
        UpdateError::with_detail(
            UpdateFailureKind::Helper,
            format!("无法定位启动器路径：{error}"),
        )
    })?;
    let mut command = Command::new(executable);
    command
        .arg(HELPER_FLAG)
        .arg(std::process::id().to_string())
        .arg(archive);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn().map(|child| child.id()).map_err(|error| {
        UpdateError::with_detail(
            UpdateFailureKind::Helper,
            format!("无法启动更新 helper：{error}"),
        )
    })
}

/// Runs the `--internal-update-apply` helper and returns its exit code.
///
/// Failures are only logged: the old version stays in place and nothing pops
/// up after the app has already quit.
pub(crate) fn run_helper(parent_pid: u32, archive: &Path) -> i32 {
    match helper_inner(parent_pid, archive) {
        Ok(()) => 0,
        Err(error) => {
            log_helper(error.detail());
            1
        }
    }
}

fn helper_inner(parent_pid: u32, archive: &Path) -> Result<(), UpdateError> {
    helper_inner_with_isolation(
        parent_pid,
        archive,
        genshin_go_core::local_db::data_dir_is_isolated(),
    )
}

fn helper_inner_with_isolation(
    parent_pid: u32,
    archive: &Path,
    isolated_data_dir: bool,
) -> Result<(), UpdateError> {
    if isolated_data_dir {
        return Err(UpdateError::with_detail(
            UpdateFailureKind::UnsupportedInstall,
            "当前运行方式不支持应用更新助手",
        ));
    }
    let resolved = current_installation().ok_or_else(|| {
        UpdateError::with_detail(
            UpdateFailureKind::UnsupportedInstall,
            "当前运行方式不支持应用内更新",
        )
    })?;
    let updates_dir = app_updates_dir();
    wait_for_parent_exit(parent_pid, PARENT_EXIT_TIMEOUT)
        .map_err(|detail| UpdateError::with_detail(UpdateFailureKind::Helper, detail))?;
    resolved.installation.remove_leftovers();
    let lock = updates_dir
        .as_deref()
        .map(|directory| InstallLock::acquire(&directory.join(".lock")))
        .transpose()?;
    let mut state = updates_dir
        .as_deref()
        .map_or_default(|directory| load_state(&directory.join("state.json")));
    match apply_installation(&resolved, archive) {
        Ok(executable) => {
            if let Some(directory) = updates_dir.as_deref() {
                // The archive was consumed; a rollback keeps the newer
                // download so it can be offered again.
                if mark_archive_consumed(&mut state, archive) {
                    let _ = fs::remove_file(archive);
                }
                state.phase = UpdatePhase::Done;
                state.failure = None;
                state.message = Some(installed_message(executable.as_deref(), &resolved.root));
                save_state(directory, &state);
            }
            drop(lock);
            if let Some(executable) = executable {
                return start_installed(&executable);
            }
            Ok(())
        }
        Err(error) => {
            if let Some(directory) = updates_dir.as_deref() {
                state.phase = UpdatePhase::Failed;
                state.failure = Some(error.kind());
                state.message = Some(error.player_message().to_owned());
                save_state(directory, &state);
            }
            Err(error)
        }
    }
}

/// Clears the state fields of the archive the helper just installed.
///
/// Returns whether the archive was the downloaded update (and can be deleted).
/// A rollback archive is kept on disk for manual recovery, but its card must
/// disappear once the old version is running again.
fn mark_archive_consumed(state: &mut UpdateState, archive: &Path) -> bool {
    let downloaded = state
        .downloaded_path
        .as_deref()
        .is_some_and(|downloaded| Path::new(downloaded) == archive);
    if downloaded {
        state.downloaded_version = None;
        state.downloaded_path = None;
        state.sha256 = None;
        state.downloaded_bytes = 0;
    }
    if state
        .rollback_path
        .as_deref()
        .is_some_and(|rollback| Path::new(rollback) == archive)
    {
        state.previous_version = None;
        state.rollback_path = None;
        state.rollback_sha256 = None;
    }
    downloaded
}

fn installed_message(executable: Option<&Path>, fallback_root: &Path) -> String {
    let root = executable
        .and_then(Path::parent)
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(fallback_root);
    match installed_version(root) {
        Some(version) => format!("已安装版本 {version}"),
        None => "应用更新已完成".into(),
    }
}

fn installed_version(root: &Path) -> Option<String> {
    let text = fs::read_to_string(root.join("nsh").join("app.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value
        .get("version")?
        .as_str()
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .map(str::to_owned)
}

fn save_state(updates_dir: &Path, state: &UpdateState) {
    let Ok(bytes) = serde_json::to_vec_pretty(state) else {
        return;
    };
    if let Err(error) = atomic_write(&updates_dir.join("state.json"), &bytes) {
        log::debug!("写入应用更新状态失败：{error}");
    }
}

/// Appends `message` to `updates/helper.log`, keeping the file small.
fn log_helper(message: &str) {
    let Some(directory) = app_updates_dir() else {
        log::debug!("应用更新 helper：{message}");
        return;
    };
    let path = directory.join("helper.log");
    let _ = fs::create_dir_all(&directory);
    if fs::metadata(&path).is_ok_and(|metadata| metadata.len() > HELPER_LOG_LIMIT) {
        let _ = fs::remove_file(&path);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "[{}] {message}", unix_seconds());
    }
    log::debug!("应用更新 helper：{message}");
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

#[cfg(test)]
mod tests;
