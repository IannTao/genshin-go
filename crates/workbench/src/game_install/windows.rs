use super::{DIRECTORY_NAME, InstallControl, MARKER, format_bytes};
use crate::local_db::{AppDataDir, atomic_write};
use crate::native_environment::validate_installation;
use futures_util::{StreamExt, pin_mut};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::PCWSTR};

#[path = "sophon.rs"]
pub(super) mod sophon;

#[derive(Deserialize, Serialize)]
struct Job {
    id: String,
    parent: PathBuf,
    build: Option<sophon::Build>,
}

impl Job {
    fn load(journal: &Path) -> Result<Option<Self>, String> {
        let Some(bytes) = optional(fs::read(journal))? else {
            return Ok(None);
        };
        let job: Self = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        if !job.parent.is_absolute()
            || job.id.is_empty()
            || !job.id.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err("本机安装任务记录无效".into());
        }
        if let Some(build) = &job.build {
            build.validate()?;
        }
        Ok(Some(job))
    }

    fn save(&self, journal: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|error| error.to_string())?;
        atomic_write(journal, &bytes)
    }

    fn new(parent: &Path) -> Result<Self, String> {
        let parent = crate::native_environment::normalize_directory(parent)?;
        if !parent.is_dir()
            || parent.join("YuanShen.exe").exists()
            || validate_installation(&parent).is_ok()
        {
            return Err("请选择存放新安装的上一级目录".into());
        }
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos()
            .to_string();
        let job = Self {
            id,
            parent,
            build: None,
        };
        require_absent(&job.destination())?;
        require_absent(&job.staging())?;
        Ok(job)
    }

    fn destination(&self) -> PathBuf {
        self.parent.join(DIRECTORY_NAME)
    }

    fn staging(&self) -> PathBuf {
        self.parent.join(format!(".genshin-go-install-{}", self.id))
    }

    fn owns_destination(&self, destination: &Path) -> Result<bool, String> {
        let Some(metadata) = optional(fs::symlink_metadata(destination))? else {
            return Ok(false);
        };
        if metadata.is_dir() && !is_reparse_point(&metadata) {
            let marker = destination.join(MARKER);
            if regular_file(&marker)?.is_some()
                && fs::read_to_string(marker).map_err(io_error)? == self.id
            {
                return Ok(true);
            }
        }
        Err(format!(
            "安装目录已存在：{}。请选择没有同名子目录的位置。",
            destination.display()
        ))
    }
}

pub(crate) fn pending(app_data: &AppDataDir) -> Result<Option<PathBuf>, String> {
    Ok(Job::load(&app_data.install_journal_path())?.map(|job| job.destination()))
}

pub(crate) fn install(
    app_data: &AppDataDir,
    parent: Option<&Path>,
    control: &InstallControl,
    runtime: &tokio::runtime::Handle,
    set_default: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<Option<PathBuf>, String> {
    install_with_transfer(app_data, parent, control, runtime, None, set_default)
}

fn install_with_transfer(
    app_data: &AppDataDir,
    parent: Option<&Path>,
    control: &InstallControl,
    runtime: &tokio::runtime::Handle,
    transfer: Option<&dyn sophon::Transfer>,
    set_default: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<Option<PathBuf>, String> {
    let journal = app_data.install_journal_path();
    if let Some(directory) = journal.parent() {
        fs::create_dir_all(directory).map_err(io_error)?;
    }
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(journal.with_extension("lock"))
        .map_err(io_error)?;
    lock.try_lock()
        .map_err(|error| format!("无法锁定本机安装任务，请在另一启动器停止下载后重试：{error}"))?;

    let mut job = match (parent, Job::load(&journal)?) {
        (Some(parent), None) => {
            let job = Job::new(parent)?;
            let stage = job.staging();
            fs::create_dir(&stage)
                .map_err(|error| format!("无法写入安装位置 {}：{error}", job.parent.display()))?;
            if let Err(error) = job.save(&journal) {
                let _ = fs::remove_dir(stage);
                return Err(error);
            }
            job
        }
        (None, Some(job)) => job,
        (None, None) => return Err("没有可继续的安装任务".into()),
        (Some(_), Some(_)) => return Err("已有未完成的安装任务，请先继续该任务".into()),
    };
    let destination = job.destination();
    let stage = job.staging();
    if crate::native_environment::normalize_directory(&job.parent)? != job.parent {
        return Err("安装位置已变化，请恢复原目录后继续".into());
    }

    if !job.owns_destination(&destination)? {
        if control.is_paused() {
            return Ok(None);
        }
        let completed = runtime.block_on(async {
            let owned_transfer;
            let transfer: &dyn sophon::Transfer = if let Some(transfer) = transfer {
                transfer
            } else {
                owned_transfer = sophon::HttpTransfer::new()?;
                &owned_transfer
            };
            download(&journal, &mut job, control, transfer).await
        })?;
        if !completed || control.is_paused() {
            return Ok(None);
        }
        require_absent(&destination)?;
        fs::rename(stage.join("game"), &destination).map_err(io_error)?;
    }

    let directory = validate_installation(&destination)?;
    set_default(&directory)?;
    fs::remove_file(journal).map_err(io_error)?;
    let _ = fs::remove_file(destination.join(MARKER));
    if fs::symlink_metadata(&stage)
        .is_ok_and(|metadata| metadata.is_dir() && !is_reparse_point(&metadata))
    {
        for cache in ["game.pb.zst", "zh-cn.pb.zst"] {
            let _ = fs::remove_file(stage.join(cache));
        }
        let _ = fs::remove_dir(stage.join("parts"));
        let _ = fs::remove_dir(stage);
    }
    Ok(Some(directory))
}

async fn download(
    journal: &Path,
    job: &mut Job,
    control: &InstallControl,
    transfer: &dyn sophon::Transfer,
) -> Result<bool, String> {
    if job.build.is_none() {
        let build = tokio::select! {
            result = sophon::latest(transfer) => result?,
            () = wait_for_pause(control) => return Ok(false),
        };
        job.build = Some(build);
        job.save(journal)?;
    }
    let build = job.build.as_ref().ok_or("安装任务未绑定官方构建")?;
    let stage = job.staging();
    let game = stage.join("game");
    ensure_directory(&stage)?;
    ensure_directory(&game)?;

    let mut resources = Vec::new();
    let mut files = BTreeMap::new();
    let mut total = 0_u64;
    for category in &build.manifests {
        if control.is_paused() {
            return Ok(false);
        }
        let cache = stage.join(format!("{}.pb.zst", category.matching_field));
        let mut manifest = tokio::select! {
            result = load_manifest(transfer, category, &cache) => result?,
            () = wait_for_pause(control) => return Ok(false),
        };
        for asset in &mut manifest.assets {
            super::paths::validate(&asset.path)?;
            asset.validate_chunks()?;
            let key = asset.path.replace('\\', "/").to_lowercase();
            if let Some(previous) = files.insert(key, asset.directory)
                && !(previous && asset.directory)
            {
                return Err(format!("官方清单含有重复路径：{}", asset.path));
            }
            total = total.checked_add(asset.size).ok_or("官方安装大小溢出")?;
        }
        resources.push((category, manifest));
    }

    let parts = stage.join("parts");
    ensure_capacity(
        remaining_bytes(&resources, &game, &parts, total)?,
        available_bytes(&job.parent)?,
        &job.parent,
    )?;

    let mut written = 0;
    control.report(written, total);
    for (category, manifest) in &resources {
        for asset in &manifest.assets {
            if control.is_paused() {
                return Ok(false);
            }
            let path = game.join(&asset.path);
            let parent = path.parent().ok_or("官方文件缺少父目录")?;
            create_subdirectories(&game, parent)?;
            if asset.directory {
                ensure_directory(&path)?;
            } else if let Some(metadata) = regular_file(&path)? {
                if metadata.len() != asset.size {
                    return Err(format!("已校验文件大小发生变化：{}", asset.path));
                }
                written += asset.size;
                control.report(written, total);
            } else {
                let transfer = AssetTransfer {
                    transfer,
                    category,
                    control,
                    total,
                };
                if !transfer.file(&stage, asset, &path, &mut written).await? {
                    return Ok(false);
                }
            }
        }
    }

    let config = format!(
        "[General]\r\nchannel=1\r\nsub_channel=1\r\ngame_biz=hk4e_cn\r\ngame_version={}\r\n",
        build.tag
    );
    atomic_write(&game.join("config.ini"), config.as_bytes())?;
    let persistent = game.join("YuanShen_Data/Persistent");
    create_subdirectories(&game, &persistent)?;
    atomic_write(&persistent.join("audio_lang_14"), b"Chinese\r\n")?;
    validate_installation(&game)?;
    atomic_write(&game.join(MARKER), job.id.as_bytes())?;
    Ok(true)
}

pub(super) async fn load_manifest(
    transfer: &dyn sophon::Transfer,
    category: &sophon::Category,
    cache: &Path,
) -> Result<sophon::Manifest, String> {
    if let Some(metadata) = regular_file(cache)?
        && metadata.len() <= 64 * 1024 * 1024
        && let Ok(manifest) = category.decode_manifest(&fs::read(cache).map_err(io_error)?)
    {
        return Ok(manifest);
    }
    let bytes = category.fetch_manifest(transfer).await?;
    let manifest = category.decode_manifest(&bytes)?;
    atomic_write(cache, &bytes)?;
    Ok(manifest)
}

struct StagedAsset {
    partial: PathBuf,
    file: File,
    finished_chunks: usize,
    verified_len: u64,
    digest: md5::Context,
}

impl StagedAsset {
    fn append_chunk(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.file.write_all(bytes).map_err(io_error)?;
        self.digest.consume(bytes);
        Ok(())
    }

    fn sync(&self) -> Result<(), String> {
        self.file.sync_all().map_err(io_error)
    }

    fn publish(self, asset: &sophon::Asset, destination: &Path) -> Result<(), String> {
        self.sync()?;
        let Self {
            partial,
            file,
            digest,
            ..
        } = self;
        drop(file);
        if !format!("{:x}", digest.finalize()).eq_ignore_ascii_case(&asset.md5) {
            return Err(format!("文件 MD5 与官方清单不符：{}", asset.path));
        }
        require_absent(destination)?;
        fs::rename(partial, destination).map_err(io_error)
    }
}

pub(super) struct AssetTransfer<'a> {
    pub(super) transfer: &'a dyn sophon::Transfer,
    pub(super) category: &'a sophon::Category,
    pub(super) control: &'a InstallControl,
    pub(super) total: u64,
}

impl AssetTransfer<'_> {
    fn open_staged_asset(
        &self,
        stage: &Path,
        asset: &sophon::Asset,
    ) -> Result<Option<StagedAsset>, String> {
        let parts = stage.join("parts");
        ensure_directory(&parts)?;
        let partial = parts.join(format!("{:x}.part", md5::compute(asset.path.as_bytes())));
        regular_file(&partial)?;
        let mut file = OpenOptions::new()
            .write(true)
            .read(true)
            .create(true)
            .truncate(false)
            .open(&partial)
            .map_err(io_error)?;
        let Some((finished_chunks, verified_len, digest)) =
            self.verified_prefix(&mut file, &asset.chunks)?
        else {
            return Ok(None);
        };
        file.set_len(verified_len)
            .and_then(|()| file.seek(SeekFrom::Start(verified_len)))
            .map_err(io_error)?;
        Ok(Some(StagedAsset {
            partial,
            file,
            finished_chunks,
            verified_len,
            digest,
        }))
    }

    pub(super) async fn file(
        &self,
        stage: &Path,
        asset: &sophon::Asset,
        path: &Path,
        written: &mut u64,
    ) -> Result<bool, String> {
        let Some(mut staged) = self.open_staged_asset(stage, asset)? else {
            return Ok(false);
        };
        *written += staged.verified_len;
        self.control.report(*written, self.total);

        let pending = self
            .category
            .download_chunks(self.transfer, &asset.chunks[staged.finished_chunks..]);
        pin_mut!(pending);
        while !self.control.is_paused() {
            let outcome = tokio::select! {
                result = pending.next() => result,
                () = wait_for_pause(self.control) => break,
            };
            let Some(bytes) = outcome else { break };
            let result = bytes.and_then(|bytes| {
                staged.append_chunk(&bytes)?;
                *written += bytes.len() as u64;
                self.control.report(*written, self.total);
                Ok(())
            });
            if let Err(error) = result {
                staged.sync()?;
                return Err(format!("{}：{error}", asset.path));
            }
        }
        if self.control.is_paused() {
            staged.sync()?;
            return Ok(false);
        }
        staged.publish(asset, path)?;
        Ok(true)
    }

    fn verified_prefix(
        &self,
        file: &mut File,
        chunks: &[sophon::Chunk],
    ) -> Result<Option<(usize, u64, md5::Context)>, String> {
        let size = file.metadata().map_err(io_error)?.len();
        let mut digest = md5::Context::new();
        let mut length = 0;
        let mut finished = 0;
        let mut buffer = Vec::new();
        for chunk in chunks {
            if self.control.is_paused() {
                return Ok(None);
            }
            if chunk.offset + chunk.size > size {
                break;
            }
            buffer.resize(
                usize::try_from(chunk.size).map_err(|error| error.to_string())?,
                0,
            );
            file.read_exact(&mut buffer).map_err(io_error)?;
            if !format!("{:x}", md5::compute(&buffer)).eq_ignore_ascii_case(&chunk.md5) {
                break;
            }
            digest.consume(&buffer);
            length += chunk.size;
            finished += 1;
        }
        Ok(Some((finished, length, digest)))
    }
}

async fn wait_for_pause(control: &InstallControl) {
    while !control.is_paused() {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

pub(super) fn create_subdirectories(root: &Path, path: &Path) -> Result<(), String> {
    let relative = path.strip_prefix(root).map_err(|error| error.to_string())?;
    let mut current = root.to_path_buf();
    for part in relative.components() {
        current.push(part);
        ensure_directory(&current)?;
    }
    Ok(())
}

pub(super) fn is_reparse_point(metadata: &Metadata) -> bool {
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

pub(super) fn ensure_directory(path: &Path) -> Result<(), String> {
    match optional(fs::symlink_metadata(path))? {
        Some(metadata) if metadata.is_dir() && !is_reparse_point(&metadata) => Ok(()),
        Some(_) => Err(format!("安装路径不是普通目录：{}", path.display())),
        None => fs::create_dir(path).map_err(io_error),
    }
}

/// Returns the bytes that still need free space, discounting finished files and
/// the verified prefixes already staged on disk.
fn remaining_bytes(
    resources: &[(&sophon::Category, sophon::Manifest)],
    game: &Path,
    parts: &Path,
    total: u64,
) -> Result<u64, String> {
    let mut remaining = total;
    for (_, manifest) in resources {
        for asset in &manifest.assets {
            if asset.directory {
                continue;
            }
            let path = game.join(&asset.path);
            if let Some(metadata) = regular_file(&path)?
                && metadata.len() == asset.size
            {
                remaining = remaining.saturating_sub(asset.size);
                continue;
            }
            // Resuming reuses a staged partial, so only the bytes beyond what
            // is already on disk need free space.
            let partial = parts.join(format!("{:x}.part", md5::compute(asset.path.as_bytes())));
            if let Some(metadata) = regular_file(&partial)? {
                remaining = remaining.saturating_sub(metadata.len().min(asset.size));
            }
        }
    }
    Ok(remaining)
}

/// Reports the bytes still needed before the install finishes.
pub(super) fn ensure_capacity(
    remaining: u64,
    available: u64,
    directory: &Path,
) -> Result<(), String> {
    if remaining > available {
        return Err(format!(
            "安装位置空间不足：还需要 {}，{} 仅有 {} 可用",
            format_bytes(remaining),
            directory.display(),
            format_bytes(available)
        ));
    }
    Ok(())
}

/// Reads the free space of the volume that holds the installation staging directory.
pub(super) fn available_bytes(directory: &Path) -> Result<u64, String> {
    let directory: Vec<u16> = directory.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut available = 0_u64;
    #[expect(
        unsafe_code,
        reason = "Queries the free space of the selected installation volume"
    )]
    let result = unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(directory.as_ptr()),
            Some(&raw mut available),
            None,
            None,
        )
    };
    result.map_err(|error| format!("无法读取安装位置的可用空间：{error}"))?;
    Ok(available)
}

pub(super) fn regular_file(path: &Path) -> Result<Option<Metadata>, String> {
    optional(fs::symlink_metadata(path))?
        .map(|metadata| {
            if metadata.is_file() && !is_reparse_point(&metadata) {
                Ok(metadata)
            } else {
                Err(format!("安装路径不是普通文件：{}", path.display()))
            }
        })
        .transpose()
}

pub(super) fn require_absent(path: &Path) -> Result<(), String> {
    if optional(fs::symlink_metadata(path))?.is_some() {
        return Err(format!("安装路径已存在：{}", path.display()));
    }
    Ok(())
}

pub(super) fn optional<T>(result: io::Result<T>) -> Result<Option<T>, String> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(error)),
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Converts owned io::Error values in Result::map_err."
)]
pub(super) fn io_error(error: io::Error) -> String {
    // Keep the raw system error in the log for diagnosis; the UI gets a reason
    // and the next step instead of a bare "os error 5".
    log::debug!("文件操作失败：{error}");
    match error.raw_os_error() {
        Some(5) => {
            "拒绝访问：当前用户没有该目录或文件的写入权限（Windows 错误 5）。如果游戏安装在 Program Files 等受保护目录，请以管理员身份重启启动器后重试"
                .into()
        }
        Some(32) => {
            "文件正被其他程序占用（Windows 错误 32），请关闭游戏或占用该文件的程序后重试"
                .into()
        }
        Some(112) => "磁盘空间不足（Windows 错误 112），请清理空间后重试".into(),
        _ if error.kind() == io::ErrorKind::PermissionDenied => {
            "拒绝访问：当前用户没有该目录或文件的写入权限，请以管理员身份重启启动器后重试"
                .into()
        }
        _ => format!("系统文件操作失败（{error}）"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_install::Progress;
    use prost::Message;
    use std::{future::Future, pin::Pin, thread, time::Duration};
    use url::Url;

    #[test]
    fn system_write_errors_become_readable_reasons() {
        let denied = io_error(io::Error::from_raw_os_error(5));
        assert!(denied.contains("拒绝访问"), "{denied}");
        assert!(denied.contains("管理员"), "{denied}");
        assert!(!denied.contains("os error"), "{denied}");
        assert!(io_error(io::Error::from_raw_os_error(32)).contains("占用"));
        assert!(io_error(io::Error::from_raw_os_error(112)).contains("磁盘空间不足"));
        assert!(io_error(io::Error::from(io::ErrorKind::PermissionDenied)).contains("拒绝访问"));
    }

    struct NoNetwork;

    impl sophon::Transfer for NoNetwork {
        fn get<'a>(
            &'a self,
            _url: &'a Url,
            _limit: u64,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + 'a>> {
            Box::pin(async { Err("unexpected network access".into()) })
        }
    }

    struct BuildTransfer;

    impl sophon::Transfer for BuildTransfer {
        fn get<'a>(
            &'a self,
            url: &'a Url,
            _limit: u64,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + 'a>> {
            let path = url.path().to_owned();
            Box::pin(async move {
                let source = serde_json::json!({
                    "url_prefix": "https://autopatchcn.yuanshen.com/client_app/sophon/",
                    "url_suffix": ".pb.zst",
                    "compression": 1,
                    "encryption": 0
                });
                let value = if path.ends_with("getGameBranches") {
                    serde_json::json!({
                        "retcode": 0,
                        "message": "OK",
                        "data": {
                            "game_branches": [{
                                "game": {"id": "1Z8W5NHUQb", "biz": "hk4e_cn"},
                                "main": {
                                    "branch": "main",
                                    "package_id": "package",
                                    "password": "password",
                                    "tag": "7.2.0"
                                }
                            }]
                        }
                    })
                } else if path.ends_with("getBuild") {
                    serde_json::json!({
                        "retcode": 0,
                        "message": "OK",
                        "data": {
                            "tag": "7.2.0",
                            "build_id": "build",
                            "manifests": [
                                {
                                    "matching_field": "game",
                                    "manifest": {
                                        "id": "game",
                                        "checksum": "unused",
                                        "compressed_size": "1",
                                        "uncompressed_size": "1"
                                    },
                                    "manifest_download": source.clone(),
                                    "chunk_download": source.clone()
                                },
                                {
                                    "matching_field": "zh-cn",
                                    "manifest": {
                                        "id": "voice",
                                        "checksum": "unused",
                                        "compressed_size": "1",
                                        "uncompressed_size": "1"
                                    },
                                    "manifest_download": source.clone(),
                                    "chunk_download": source
                                }
                            ]
                        }
                    })
                } else {
                    return Err("unexpected official URL".into());
                };
                serde_json::to_vec(&value).map_err(|error| error.to_string())
            })
        }
    }

    #[tokio::test]
    async fn latest_reads_the_build_through_the_transfer_seam() -> Result<(), String> {
        let build = sophon::latest(&BuildTransfer).await?;
        assert_eq!(build.tag, "7.2.0");
        assert_eq!(build.manifests.len(), 2);
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn blocking_worker_can_reuse_the_application_runtime() {
        let runtime = tokio::runtime::Handle::current();
        let result = tokio::task::spawn_blocking(move || runtime.block_on(async { 42 })).await;
        assert_eq!(result.ok(), Some(42));
    }

    fn test_runtime() -> Result<tokio::runtime::Runtime, String> {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
    }

    fn remove_installed_fixture(
        root: &Path,
        settings: &Path,
        journal: &Path,
        destination: &Path,
    ) -> Result<(), String> {
        fs::remove_file(destination.join("config.ini")).map_err(io_error)?;
        fs::remove_file(destination.join("YuanShen.exe")).map_err(io_error)?;
        let data = destination.join("YuanShen_Data");
        fs::remove_file(data.join("Persistent/audio_lang_14")).map_err(io_error)?;
        for directory in [
            data.join("Persistent"),
            data.join("Chinese"),
            data.clone(),
            destination.to_path_buf(),
        ] {
            fs::remove_dir(directory).map_err(io_error)?;
        }
        fs::remove_file(settings).map_err(io_error)?;
        fs::remove_file(journal.with_extension("lock")).map_err(io_error)?;
        fs::remove_dir(root).map_err(io_error)?;
        Ok(())
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one fixture covers pause, a failed default save, and a retry after publishing"
    )]
    fn retries_default_save_after_publishing_without_redownloading() -> Result<(), String> {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let root = std::env::temp_dir().join(format!("genshin-go-install-test-{seed}"));
        fs::create_dir(&root).map_err(io_error)?;
        let app_data = AppDataDir::new(&root)?;
        let settings_path = app_data.settings_path();
        let settings = crate::settings::Settings::open(&settings_path);
        let journal = app_data.install_journal_path();
        let mut job = Job::new(&root)?;
        let destination = job.destination();
        let stage = job.staging();
        fs::create_dir(&stage).map_err(io_error)?;

        let categories = [
            (
                "game",
                vec![
                    sophon::Asset {
                        path: "YuanShen.exe".into(),
                        md5: "d41d8cd98f00b204e9800998ecf8427e".into(),
                        ..Default::default()
                    },
                    sophon::Asset {
                        path: "YuanShen_Data".into(),
                        directory: true,
                        ..Default::default()
                    },
                ],
            ),
            (
                "zh-cn",
                vec![sophon::Asset {
                    path: "YuanShen_Data/Chinese".into(),
                    directory: true,
                    ..Default::default()
                }],
            ),
        ];
        let mut manifests = Vec::new();
        for (matching_field, assets) in categories {
            let bytes = (sophon::Manifest { assets }).encode_to_vec();
            let compressed = zstd::stream::encode_all(bytes.as_slice(), 1).map_err(io_error)?;
            fs::write(stage.join(format!("{matching_field}.pb.zst")), &compressed)
                .map_err(io_error)?;
            let source = serde_json::json!({
                "url_prefix": "", "url_suffix": "", "compression": 1, "encryption": 0
            });
            manifests.push(serde_json::json!({
                "matching_field": matching_field,
                "manifest": {
                    "id": "fixture", "checksum": format!("{:x}", md5::compute(&bytes)),
                    "compressed_size": compressed.len().to_string(),
                    "uncompressed_size": bytes.len().to_string()
                },
                "manifest_download": source, "chunk_download": source
            }));
        }
        job.build = Some(
            serde_json::from_value(serde_json::json!({
                "tag": "7.2.0", "build_id": "fixture", "manifests": manifests
            }))
            .map_err(|error| error.to_string())?,
        );
        job.save(&journal)?;
        let runtime = test_runtime()?;

        let paused = InstallControl::default();
        paused.pause();
        let outcome = install_with_transfer(
            &app_data,
            None,
            &paused,
            runtime.handle(),
            Some(&NoNetwork),
            |_| Ok(()),
        )?;
        assert_eq!(outcome, None);
        assert_eq!(pending(&app_data)?, Some(destination.clone()));
        assert!(!destination.exists());

        // A real directory at the settings file path makes the next save fail.
        fs::create_dir(&settings_path).map_err(io_error)?;
        let outcome = install_with_transfer(
            &app_data,
            None,
            &InstallControl::default(),
            runtime.handle(),
            Some(&NoNetwork),
            |directory| settings.set_default_directory(Some(directory)).map(|_| ()),
        );
        let Err(error) = outcome else {
            return Err("a blocked settings path must fail the default save".into());
        };
        assert!(error.contains("无法写入目标文件"), "{error}");
        assert_eq!(pending(&app_data)?, Some(destination.clone()));
        assert!(destination.join("YuanShen_Data/Chinese").is_dir());
        assert_eq!(validate_installation(&destination)?, destination);

        fs::remove_dir(&settings_path).map_err(io_error)?;
        let outcome = install_with_transfer(
            &app_data,
            None,
            &InstallControl::default(),
            runtime.handle(),
            Some(&NoNetwork),
            |directory| settings.set_default_directory(Some(directory)).map(|_| ()),
        )?;
        assert_eq!(outcome, Some(destination.clone()));
        assert_eq!(pending(&app_data)?, None);
        assert!(!stage.exists());
        assert!(!destination.join(MARKER).exists());
        remove_installed_fixture(&root, &settings_path, &journal, &destination)?;
        Ok(())
    }

    #[test]
    fn capacity_check_reports_the_missing_install_bytes() -> Result<(), String> {
        assert!(ensure_capacity(0, 0, Path::new("C:\\game")).is_ok());
        assert!(ensure_capacity(10, 10, Path::new("C:\\game")).is_ok());
        let error = match ensure_capacity(11, 10, Path::new("C:\\game")) {
            Ok(()) => return Err("容量检查未拒绝超出可用空间的安装".into()),
            Err(error) => error,
        };
        assert!(error.contains("还需要 11 B"), "{error}");
        assert!(error.contains("10 B 可用"), "{error}");
        Ok(())
    }

    #[test]
    fn rejects_a_journal_with_a_relative_parent() -> Result<(), String> {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let journal = std::env::temp_dir().join(format!("genshin-go-journal-{seed}.json"));
        fs::write(
            &journal,
            br#"{"id":"1","parent":"relative-games","build":null}"#,
        )
        .map_err(io_error)?;
        assert!(Job::load(&journal).is_err());
        fs::remove_file(&journal).map_err(io_error)?;
        Ok(())
    }

    #[derive(prost::Message)]
    struct FixtureManifest {
        #[prost(message, repeated, tag = "1")]
        assets: Vec<FixtureAsset>,
    }

    #[derive(prost::Message)]
    struct FixtureAsset {
        #[prost(string, tag = "1")]
        path: String,
        #[prost(message, repeated, tag = "2")]
        chunks: Vec<FixtureChunk>,
        #[prost(uint64, tag = "4")]
        size: u64,
        #[prost(string, tag = "5")]
        md5: String,
    }

    #[derive(prost::Message)]
    struct FixtureChunk {
        #[prost(string, tag = "1")]
        id: String,
        #[prost(string, tag = "2")]
        md5: String,
        #[prost(uint64, tag = "3")]
        offset: u64,
        #[prost(uint64, tag = "4")]
        compressed_size: u64,
        #[prost(uint64, tag = "5")]
        size: u64,
    }

    struct ChunkTransfer(BTreeMap<String, Vec<u8>>);

    impl sophon::Transfer for ChunkTransfer {
        fn get<'a>(
            &'a self,
            url: &'a Url,
            _limit: u64,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + 'a>> {
            let id = url
                .path_segments()
                .and_then(|mut segments| segments.next_back())
                .unwrap_or_default()
                .to_owned();
            Box::pin(async move {
                self.0
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| format!("不应请求分块：{id}"))
            })
        }
    }

    /// One three-chunk asset and the category metadata naming its CDN.
    struct ChunkedAsset {
        asset: sophon::Asset,
        category: sophon::Category,
        raw: Vec<Vec<u8>>,
        compressed: Vec<Vec<u8>>,
    }

    impl ChunkedAsset {
        fn full(&self) -> Vec<u8> {
            self.raw.concat()
        }

        fn chunks(&self) -> impl Iterator<Item = (String, Vec<u8>)> + '_ {
            self.compressed
                .iter()
                .enumerate()
                .map(|(index, bytes)| (format!("chunk{index}"), bytes.clone()))
        }
    }

    fn chunked_asset() -> Result<ChunkedAsset, String> {
        let raw = [
            b"first chunk".to_vec(),
            b"second chunk".to_vec(),
            b"third chunk".to_vec(),
        ];
        let compressed = raw
            .iter()
            .map(|bytes| zstd::stream::encode_all(bytes.as_slice(), 1).map_err(io_error))
            .collect::<Result<Vec<_>, _>>()?;
        let mut offset = 0;
        let mut chunks = Vec::new();
        for (index, (bytes, packed)) in raw.iter().zip(&compressed).enumerate() {
            let size = u64::try_from(bytes.len()).map_err(|error| error.to_string())?;
            chunks.push(FixtureChunk {
                id: format!("chunk{index}"),
                md5: format!("{:x}", md5::compute(bytes)),
                offset,
                compressed_size: u64::try_from(packed.len()).map_err(|error| error.to_string())?,
                size,
            });
            offset = offset.checked_add(size).ok_or("夹具大小溢出")?;
        }
        let full = raw.concat();
        let mut manifest = sophon::Manifest::decode(
            FixtureManifest {
                assets: vec![FixtureAsset {
                    path: "YuanShen.exe".into(),
                    chunks,
                    size: u64::try_from(full.len()).map_err(|error| error.to_string())?,
                    md5: format!("{:x}", md5::compute(&full)),
                }],
            }
            .encode_to_vec()
            .as_slice(),
        )
        .map_err(|error| error.to_string())?;
        let mut asset = manifest.assets.pop().ok_or("夹具清单为空")?;
        asset.validate_chunks()?;
        let source = serde_json::json!({
            "url_prefix": "https://autopatchcn.yuanshen.com/client_app/sophon/chunks/fixture",
            "url_suffix": "",
            "compression": 1,
            "encryption": 0
        });
        let category: sophon::Category = serde_json::from_value(serde_json::json!({
            "matching_field": "game",
            "manifest": {
                "id": "manifest_fixture",
                "checksum": "d41d8cd98f00b204e9800998ecf8427e",
                "compressed_size": "1",
                "uncompressed_size": "1"
            },
            "manifest_download": source.clone(),
            "chunk_download": source
        }))
        .map_err(|error| error.to_string())?;
        Ok(ChunkedAsset {
            asset,
            category,
            raw: raw.to_vec(),
            compressed,
        })
    }

    struct AssetRun {
        root: PathBuf,
        destination: PathBuf,
        partial: PathBuf,
        written: u64,
    }

    impl AssetRun {
        fn clean(self) -> Result<(), String> {
            fs::remove_dir_all(&self.root).map_err(io_error)
        }
    }

    /// Runs one asset transfer against a fresh staging directory.
    ///
    /// The outer error only covers fixture setup; the inner result is the
    /// transfer outcome under test.
    async fn run_asset(
        fixture: &ChunkedAsset,
        partial_bytes: Option<&[u8]>,
        served: impl IntoIterator<Item = (String, Vec<u8>)>,
    ) -> Result<(Result<bool, String>, AssetRun), String> {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let root = std::env::temp_dir().join(format!("genshin-go-resume-{seed}"));
        let stage = root.join("stage");
        let game = stage.join("game");
        fs::create_dir_all(&game).map_err(io_error)?;
        fs::create_dir(stage.join("parts")).map_err(io_error)?;
        let partial = stage.join("parts").join(format!(
            "{:x}.part",
            md5::compute(fixture.asset.path.as_bytes())
        ));
        if let Some(bytes) = partial_bytes {
            fs::write(&partial, bytes).map_err(io_error)?;
        }

        let transfer = ChunkTransfer(served.into_iter().collect());
        let control = InstallControl::default();
        let asset_transfer = AssetTransfer {
            transfer: &transfer,
            category: &fixture.category,
            control: &control,
            total: fixture.asset.size,
        };
        let destination = game.join(&fixture.asset.path);
        let mut written = 0;
        let outcome = asset_transfer
            .file(&stage, &fixture.asset, &destination, &mut written)
            .await;
        Ok((
            outcome,
            AssetRun {
                root,
                destination,
                partial,
                written,
            },
        ))
    }

    #[tokio::test]
    async fn resumes_a_partial_asset_from_the_last_verified_chunk() -> Result<(), String> {
        let fixture = chunked_asset()?;
        let mut partial = fixture.raw[0].clone();
        partial.extend_from_slice(&fixture.raw[1]);
        partial.extend_from_slice(b"unverified tail");
        let served = [("chunk2".to_owned(), fixture.compressed[2].clone())];
        let (outcome, run) = run_asset(&fixture, Some(&partial), served).await?;
        assert_eq!(outcome, Ok(true));
        assert_eq!(run.written, fixture.asset.size);
        assert_eq!(
            fs::read(&run.destination).map_err(io_error)?,
            fixture.full()
        );
        assert!(!run.partial.exists());
        run.clean()
    }

    #[tokio::test]
    async fn restarts_a_partial_asset_at_the_first_chunk_that_fails_checksum() -> Result<(), String>
    {
        let fixture = chunked_asset()?;
        let mut corrupt = fixture.raw[1].clone();
        if let Some(first) = corrupt.first_mut() {
            *first ^= 0xff;
        }
        let mut partial = fixture.raw[0].clone();
        partial.extend_from_slice(&corrupt);
        let served = [
            ("chunk1".to_owned(), fixture.compressed[1].clone()),
            ("chunk2".to_owned(), fixture.compressed[2].clone()),
        ];
        let (outcome, run) = run_asset(&fixture, Some(&partial), served).await?;
        assert_eq!(outcome, Ok(true));
        assert_eq!(run.written, fixture.asset.size);
        assert_eq!(
            fs::read(&run.destination).map_err(io_error)?,
            fixture.full()
        );
        run.clean()
    }

    #[tokio::test]
    async fn rejects_a_chunk_that_fails_validation_without_publishing() -> Result<(), String> {
        let fixture = chunked_asset()?;
        let mut corrupt = fixture.compressed[1].clone();
        if let Some(first) = corrupt.first_mut() {
            *first ^= 0xff;
        }
        let mut served = fixture.chunks().collect::<Vec<_>>();
        for (id, bytes) in &mut served {
            if id == "chunk1" {
                *bytes = corrupt.clone();
            }
        }
        let (outcome, run) = run_asset(&fixture, None, served).await?;
        let Err(error) = outcome else {
            return Err("损坏的分块没有被拒绝".into());
        };
        assert!(error.contains("资源分块 chunk1"), "{error}");
        assert!(!run.destination.exists());
        run.clean()
    }

    #[tokio::test]
    async fn rejects_a_published_asset_whose_full_md5_differs() -> Result<(), String> {
        let mut fixture = chunked_asset()?;
        fixture.asset.md5 = "00000000000000000000000000000000".into();
        let partial = fixture.full();
        let (outcome, run) = run_asset(&fixture, Some(&partial), std::iter::empty()).await?;
        let Err(error) = outcome else {
            return Err("整文件校验不符仍被标记完成".into());
        };
        assert!(error.contains("文件 MD5 与官方清单不符"), "{error}");
        assert!(!run.destination.exists());
        run.clean()
    }

    #[test]
    fn refuses_a_competing_install_that_holds_the_journal_lock() -> Result<(), String> {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let root = std::env::temp_dir().join(format!("genshin-go-lock-{seed}"));
        fs::create_dir(&root).map_err(io_error)?;
        let app_data = AppDataDir::new(root.join("profile"))?;
        let journal = app_data.install_journal_path();
        let directory = journal.parent().ok_or("安装任务缺少父目录")?;
        fs::create_dir_all(directory).map_err(io_error)?;
        let held = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(journal.with_extension("lock"))
            .map_err(io_error)?;
        held.try_lock().map_err(|error| error.to_string())?;
        let target = root.join("games");
        fs::create_dir(&target).map_err(io_error)?;
        let runtime = test_runtime()?;
        let outcome = install_with_transfer(
            &app_data,
            Some(&target),
            &InstallControl::default(),
            runtime.handle(),
            Some(&NoNetwork),
            |_| Ok(()),
        );
        let Err(error) = outcome else {
            return Err("并发的第二个安装任务没有被拒绝".into());
        };
        assert!(error.contains("无法锁定本机安装任务"), "{error}");
        drop(held);
        fs::remove_dir_all(&root).map_err(io_error)?;
        Ok(())
    }

    #[test]
    fn an_install_directory_is_reserved_by_its_own_marker() -> Result<(), String> {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let root = std::env::temp_dir().join(format!("genshin-go-marker-{seed}"));
        fs::create_dir(&root).map_err(io_error)?;
        let job = Job::new(&root)?;
        let destination = job.destination();
        fs::create_dir(&destination).map_err(io_error)?;
        assert!(job.owns_destination(&destination).is_err());
        fs::write(destination.join(MARKER), b"another-install").map_err(io_error)?;
        assert!(job.owns_destination(&destination).is_err());
        fs::write(destination.join(MARKER), job.id.as_bytes()).map_err(io_error)?;
        assert!(job.owns_destination(&destination)?);
        fs::remove_dir_all(&root).map_err(io_error)?;
        Ok(())
    }

    #[test]
    #[ignore = "Downloads official game resources into an explicitly supplied validation directory."]
    fn official_installation() -> Result<(), String> {
        let root = std::env::var_os("GENSHIN_GO_INSTALL_PROBE_ROOT")
            .map(PathBuf::from)
            .ok_or("需要设置 GENSHIN_GO_INSTALL_PROBE_ROOT")?;
        let mode =
            std::env::var("GENSHIN_GO_INSTALL_PROBE_STEP").map_err(|error| error.to_string())?;
        let target = root.join("games");
        let app_data = AppDataDir::new(root.join("profile"))?;
        let settings = crate::settings::Settings::open(&app_data.settings_path());
        fs::create_dir_all(&target).map_err(io_error)?;
        let saved = pending(&app_data)?;
        let parent = match mode.as_str() {
            "pause" if saved.is_none() => Some(target),
            "resume" | "finish" if saved.is_some() => None,
            _ => return Err("需要依次执行 pause、resume 和 finish".into()),
        };
        let control = InstallControl::default();
        let runtime = test_runtime()?;
        thread::scope(|scope| {
            let runtime = runtime.handle();
            let task = scope.spawn(|| {
                install(
                    &app_data,
                    parent.as_deref(),
                    &control,
                    runtime,
                    |directory| settings.set_default_directory(Some(directory)).map(|_| ()),
                )
            });
            let stop_after = match mode.as_str() {
                "pause" => 32 * 1024 * 1024,
                "resume" => 96 * 1024 * 1024,
                _ => u64::MAX,
            };
            let mut last_report = 0;
            while !task.is_finished() {
                if let Some(Progress { written, total }) = control.progress() {
                    if written >= stop_after {
                        control.pause();
                    }
                    if written.saturating_sub(last_report) >= 16 * 1024 * 1024 {
                        eprintln!("已写入 {written} / {total} 字节");
                        last_report = written;
                    }
                }
                thread::sleep(Duration::from_millis(200));
            }
            let result = task.join().map_err(|_| "安装线程失败")??;
            if mode == "finish" {
                let path = result.ok_or("安装未完成")?;
                if pending(&app_data)?.is_some() {
                    return Err("安装完成后仍有待处理的任务".into());
                }
                eprintln!("已安装到 {}", path.display());
            } else {
                let Progress { written, total } = control.progress().ok_or("未收到下载进度")?;
                if result.is_some() || written < stop_after || pending(&app_data)?.is_none() {
                    return Err("未保存暂停的安装记录".into());
                }
                eprintln!("暂停后已保存 {written} / {total} 字节");
            }
            Ok(())
        })
    }
}
