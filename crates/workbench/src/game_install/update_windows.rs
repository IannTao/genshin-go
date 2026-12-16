//! Windows executor for incremental game updates.
//!
//! It reuses the full-install transfer, staging layout, pause checks, journal
//! lock, and free-space check, and adds patch-mode manifests, an apply phase
//! that only runs after the game exits, and a rollback journal.

use super::{
    runtime::{
        DIRECTORY_LOCK, DirectoryTaskRuntime, TaskKind, WaitOutcome, WriteAccess, WritePermission,
        backup_record, file_md5, probe_write_access, rollback_records,
    },
    update::{
        self, ApplyKind, ApplyRecord, JournalPhase, PatchInput, PatchPlan, Recovery,
        RollbackReport, UpdateControl, UpdateDecision, UpdateReport, UpdateStage,
    },
    windows::{
        available_bytes, create_subdirectories, ensure_capacity, ensure_directory, io_error,
        optional, regular_file, require_absent, sophon,
    },
};
use crate::{
    local_db::{AppDataDir, atomic_write},
    native_environment::{ini_value, validate_installation},
};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const CONFIG: &str = "config.ini";
const TEMP_SUFFIX: &str = ".genshin-go.tmp";

/// Persisted update task, enough to recover or resume after a restart.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct UpdateJob {
    id: String,
    directory: PathBuf,
    from_tag: String,
    to_tag: String,
    phase: JournalPhase,
    #[serde(default)]
    records: Vec<ApplyRecord>,
    #[serde(default)]
    config_backup: Option<String>,
}

impl UpdateJob {
    fn load(runtime: &DirectoryTaskRuntime) -> Result<Option<Self>, String> {
        let Some(bytes) = runtime.read_bytes()? else {
            return Ok(None);
        };
        let job: Self = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        if !job.directory.is_absolute()
            || job.id.is_empty()
            || !job.id.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err("本机更新任务记录无效".into());
        }
        Ok(Some(job))
    }

    fn save(&self, runtime: &DirectoryTaskRuntime) -> Result<(), String> {
        runtime.write(self)
    }

    fn new(directory: &Path) -> Result<Self, String> {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos()
            .to_string();
        Ok(Self {
            id,
            directory: directory.to_path_buf(),
            from_tag: String::new(),
            to_tag: String::new(),
            phase: JournalPhase::Downloading,
            records: Vec::new(),
            config_backup: None,
        })
    }

    /// Staging and backups live beside the game directory on the same volume,
    /// so publishing uses atomic renames and backups can be hard links.
    fn stage(&self) -> Result<PathBuf, String> {
        self.directory
            .parent()
            .map(|parent| parent.join(format!(".genshin-go-update-{}", self.id)))
            .ok_or_else(|| "游戏目录缺少上一级目录".into())
    }
}

/// Reads the destination of an unfinished update task, if present.
pub(crate) fn pending(app_data: &AppDataDir) -> Result<Option<PathBuf>, String> {
    let task = DirectoryTaskRuntime::new(app_data, TaskKind::Update);
    Ok(UpdateJob::load(&task)?.map(|job| job.directory))
}

/// Drops the saved task of an update that waits for administrator rights.
///
/// Only a `needs_elevation` record is removed: it proves that no game file was
/// written. Anything else has started and must finish or roll back instead.
pub(crate) fn discard(app_data: &AppDataDir) -> Result<(), String> {
    let task = DirectoryTaskRuntime::new(app_data, TaskKind::Update);
    let _lock = task.lock()?;
    match UpdateJob::load(&task)? {
        Some(job) if job.phase == JournalPhase::NeedsElevation => {
            cleanup(&job, &task);
            Ok(())
        }
        Some(_) => Err("更新已经开始，不能取消；请继续更新或等待回退".into()),
        None => Ok(()),
    }
}

/// Holds the per-directory update lock while a game process starts.
///
/// The apply phase takes the same lock for its whole duration, so a launch can
/// never interleave with files being rewritten.
pub(crate) fn launch_guard(
    app_data: &AppDataDir,
    directory: &Path,
) -> Result<Option<File>, String> {
    let task = DirectoryTaskRuntime::new(app_data, TaskKind::Update);
    if let Some(job) = UpdateJob::load(&task)?
        && job.directory == directory
        && update::journal_blocks_launch(job.phase)
    {
        return Err(update::UPDATE_BLOCKS_LAUNCH.into());
    }
    if super::verify_windows::blocks_launch(app_data, directory)? {
        return Err(super::verify::REPAIR_BLOCKS_LAUNCH.into());
    }
    // The apply phase creates the lock file, so an absent file means nobody
    // holds the directory; not creating it here keeps normal launches clean.
    let Ok(lock) = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(directory.join(DIRECTORY_LOCK))
    else {
        return Ok(None);
    };
    lock.try_lock()
        .map_err(|_| update::UPDATE_BLOCKS_LAUNCH.to_owned())?;
    Ok(Some(lock))
}

pub(super) fn local_tag(directory: &Path) -> Result<String, String> {
    let config = fs::read_to_string(directory.join(CONFIG)).map_err(io_error)?;
    ini_value(&config, "General", "game_version")
        .map(ToOwned::to_owned)
        .ok_or_else(|| "游戏目录的 config.ini 缺少版本号".into())
}

pub(super) fn open_transfer<'a>(
    transfer: Option<&'a dyn sophon::Transfer>,
    owned: &'a mut Option<sophon::HttpTransfer>,
) -> Result<&'a dyn sophon::Transfer, String> {
    if let Some(transfer) = transfer {
        return Ok(transfer);
    }
    *owned = Some(sophon::HttpTransfer::new()?);
    owned
        .as_ref()
        .map(|transfer| transfer as &dyn sophon::Transfer)
        .ok_or_else(|| "无法创建官方下载通道".into())
}

async fn fetch_plan(
    transfer: &dyn sophon::Transfer,
    current: &str,
) -> Result<(sophon::PatchBuild, PatchPlan), update::FullReason> {
    let build = sophon::patch(transfer).await.map_err(|error| {
        update::FullReason::InvalidPatch(format!("无法读取官方增量构建：{error}"))
    })?;
    let manifests = fetch_manifests(transfer, &build, current).await?;
    let input = patch_input(&build, &manifests, current);
    PatchPlan::build(current, &input).map(|plan| (build, plan))
}

/// Fetches every patch manifest of `build` for a diff from `current`.
pub(super) async fn fetch_manifests(
    transfer: &dyn sophon::Transfer,
    build: &sophon::PatchBuild,
    current: &str,
) -> Result<Vec<(String, sophon::PatchManifest)>, update::FullReason> {
    let mut manifests = Vec::new();
    for category in &build.manifests {
        if !category.might_have_diff_from(current) {
            return Err(update::FullReason::NoDiffFromCurrent);
        }
        let bytes = category.fetch_manifest(transfer).await.map_err(|error| {
            update::FullReason::InvalidPatch(format!(
                "无法下载 {} 增量清单：{error}",
                category.matching_field
            ))
        })?;
        let manifest = category.decode_manifest(&bytes).map_err(|error| {
            update::FullReason::InvalidPatch(format!(
                "无法解析 {} 增量清单：{error}",
                category.matching_field
            ))
        })?;
        manifests.push((category.matching_field.clone(), manifest));
    }
    Ok(manifests)
}

pub(super) fn patch_input(
    build: &sophon::PatchBuild,
    manifests: &[(String, sophon::PatchManifest)],
    current: &str,
) -> PatchInput {
    let mut files = Vec::new();
    let mut deletes = Vec::new();
    let mut patch_mode = None;
    for (matching_field, manifest) in manifests {
        patch_mode = Some(patch_mode.map_or(manifest.patch_mode, |mode: i32| {
            if mode == manifest.patch_mode {
                mode
            } else {
                -1
            }
        }));
        for file in &manifest.files {
            files.push(update::PatchFileInput {
                category: matching_field.clone(),
                path: file.path.clone(),
                size: file.size,
                md5: file.md5.clone(),
                diffs: file
                    .diffs
                    .iter()
                    .filter_map(|info| {
                        let diff = info.diff.as_ref()?;
                        Some(update::DiffInput {
                            tag: info.tag.clone(),
                            bundle: diff.id.clone(),
                            bundle_size: diff.bundle_size,
                            bundle_md5: diff.bundle_md5.clone(),
                            offset: diff.offset,
                            length: diff.length,
                            original: (!diff.original_file_name.is_empty()).then(|| {
                                update::OriginalInput {
                                    path: diff.original_file_name.clone(),
                                    size: diff.original_file_size,
                                    md5: diff.original_file_md5.clone(),
                                }
                            }),
                        })
                    })
                    .collect(),
            });
        }
        if let Some(tag) = manifest.delete_tags.iter().find(|tag| tag.tag == current)
            && let Some(collection) = &tag.delete
        {
            deletes.extend(collection.files.iter().map(|file| file.path.clone()));
        }
    }
    PatchInput {
        target: build.tag.clone(),
        build_id: build.id.clone(),
        patch_mode: patch_mode.unwrap_or(-1),
        files,
        deletes,
    }
}

/// Runs one incremental update task: check, download, wait for the game to
/// exit, apply with backups, verify, and roll back on any failure.
/// Runs one incremental update task without pre-staged bundles.
pub(crate) fn update(
    app_data: &AppDataDir,
    directory: &Path,
    control: &UpdateControl,
    runtime: &tokio::runtime::Handle,
    transfer: Option<&dyn sophon::Transfer>,
    game_running: &dyn Fn() -> Result<bool, String>,
) -> Result<UpdateReport, String> {
    update_task(
        app_data,
        directory,
        control,
        runtime,
        transfer,
        None,
        false,
        game_running,
        &probe_write_access,
    )
}

/// Runs one incremental update task, reusing verified bundles pre-staged by
/// preload when `seed_bundles` names their directory.
///
/// Seeded bundles are copied (hard-linked first) into the update staging
/// area only when no bundle is staged yet; the shared download step verifies
/// every staged bundle by size and MD5 before reuse and downloads only what
/// is missing, so a stale or corrupt seed can never be applied blindly.
pub(crate) fn update_with_seed(
    app_data: &AppDataDir,
    directory: &Path,
    control: &UpdateControl,
    runtime: &tokio::runtime::Handle,
    transfer: Option<&dyn sophon::Transfer>,
    seed_bundles: Option<&Path>,
    game_running: &dyn Fn() -> Result<bool, String>,
) -> Result<UpdateReport, String> {
    update_task(
        app_data,
        directory,
        control,
        runtime,
        transfer,
        seed_bundles,
        true,
        game_running,
        &probe_write_access,
    )
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one task spans recovery, permission probing, download, waiting, applying, and rollback; the extra parameters are the conflict scope and write-access probe seam"
)]
fn update_task(
    app_data: &AppDataDir,
    directory: &Path,
    control: &UpdateControl,
    runtime: &tokio::runtime::Handle,
    transfer: Option<&dyn sophon::Transfer>,
    seed_bundles: Option<&Path>,
    allow_preload_conflict: bool,
    game_running: &dyn Fn() -> Result<bool, String>,
    write_access: &dyn Fn(&Path, &Path) -> WriteAccess,
) -> Result<UpdateReport, String> {
    let task = DirectoryTaskRuntime::new(app_data, TaskKind::Update);
    let _lock = task.lock()?;
    if allow_preload_conflict {
        task.ensure_directory_available_allowing(directory, &[TaskKind::Preload])?;
    } else {
        task.ensure_directory_available(directory)?;
    }

    let directory = directory.to_path_buf();
    let mut job = match UpdateJob::load(&task)? {
        Some(job) if job.directory == directory => {
            if let Some(report) = recover(&job, &task) {
                return Ok(report);
            }
            job
        }
        Some(_) => return Err("已有未完成的其他游戏更新，请先继续该任务".into()),
        None => UpdateJob::new(&directory)?,
    };
    let directory = validate_installation(&directory)?;
    let current = local_tag(&directory)?;
    let stage_parent = directory
        .parent()
        .ok_or_else(|| "游戏目录缺少上一级目录".to_owned())?;
    if DirectoryTaskRuntime::write_permission_with(stage_parent, &directory, write_access)?
        == WritePermission::NeedsElevation
    {
        job.phase = JournalPhase::NeedsElevation;
        if job.from_tag.is_empty() {
            job.from_tag.clone_from(&current);
        }
        job.save(&task)?;
        log::info!(
            "增量更新需要管理员权限，已保存待更新项：{}",
            directory.display()
        );
        return Ok(UpdateReport::NeedsElevation { directory });
    }
    let mut owned = None;
    control.set_stage(UpdateStage::Checking);

    let (target, plan) = runtime.block_on(async {
        let transfer = open_transfer(transfer, &mut owned)?;
        let build = sophon::latest(transfer).await?;
        let target = build.tag.clone();
        if current == target {
            return Ok::<_, String>((target, None));
        }
        match fetch_plan(transfer, &current).await {
            Ok((patch_build, plan)) => Ok((target, Some((patch_build, plan)))),
            Err(reason) => Err(update::decide(&current, &target, Err(reason)).summary()),
        }
    })?;

    if job.from_tag != current {
        // The installation changed behind our back; the old staging and
        // backups no longer describe this directory.
        if let Ok(stage) = job.stage() {
            DirectoryTaskRuntime::cleanup_stage(&stage);
        }
        job = UpdateJob::new(&directory)?;
    }
    if job.from_tag.is_empty() || job.to_tag != target {
        job.from_tag.clone_from(&current);
        job.to_tag.clone_from(&target);
        job.phase = JournalPhase::Downloading;
        job.save(&task)?;
    }

    let Some((patch_build, plan)) = plan else {
        cleanup(&job, &task);
        return Ok(UpdateReport::UpToDate { current, target });
    };

    let decision = update::decide(&current, &target, Ok(plan));
    let plan = match decision {
        UpdateDecision::Incremental { plan, .. } => *plan,
        UpdateDecision::UpToDate { current, target } => {
            cleanup(&job, &task);
            return Ok(UpdateReport::UpToDate { current, target });
        }
        UpdateDecision::FullOnly {
            current,
            target,
            reason,
        } => {
            cleanup(&job, &task);
            return Ok(UpdateReport::FullOnly {
                current,
                target,
                reason: reason.message(),
            });
        }
    };
    let stage = job.stage()?;
    ensure_directory(&stage)?;
    let bundles = stage.join("bundles");
    ensure_directory(&bundles)?;
    let backup_dir = stage.join("backups");
    ensure_directory(&backup_dir)?;
    if let Some(seed) = seed_bundles {
        copy_seed_bundles(&plan, seed, &bundles)?;
    }

    let downloaded = runtime.block_on(download_bundles(
        transfer,
        &patch_build,
        &plan,
        &bundles,
        control,
    ))?;
    if !downloaded {
        return Ok(UpdateReport::Paused);
    }

    match DirectoryTaskRuntime::wait_for_game_exit(
        game_running,
        &|| control.is_paused(),
        &mut || {
            job.phase = JournalPhase::WaitingForExit;
            job.save(&task)?;
            control.set_stage(UpdateStage::WaitingForExit);
            Ok(())
        },
    )? {
        WaitOutcome::Interrupted => return Ok(UpdateReport::WaitingForExit),
        WaitOutcome::Exited => {}
    }

    let _directory_lock = DirectoryTaskRuntime::lock_directory(&directory)?;
    if game_running()? {
        job.phase = JournalPhase::WaitingForExit;
        job.save(&task)?;
        return Ok(UpdateReport::WaitingForExit);
    }

    control.set_stage(UpdateStage::Applying);
    job.phase = JournalPhase::Applying;
    let records = prepare_apply(&directory, &plan, &backup_dir)?;
    job.records.clone_from(&records);
    let config = directory.join(CONFIG);
    let config_backup = backup_dir.join("config.ini");
    fs::copy(&config, &config_backup).map_err(io_error)?;
    job.config_backup = Some(config_backup.to_string_lossy().into_owned());
    // The complete plan is on disk before the first game file changes.
    job.save(&task)?;

    let applied = apply(&directory, &plan, &bundles);
    let verified = applied.and_then(|()| {
        control.set_stage(UpdateStage::Verifying);
        job.phase = JournalPhase::Verifying;
        job.save(&task)?;
        verify(&directory, &plan, &target)
    });
    match verified {
        Ok(()) => {
            job.phase = JournalPhase::Complete;
            job.save(&task)?;
            cleanup(&job, &task);
            Ok(UpdateReport::Applied { target })
        }
        Err(error) => match rollback(&job, &directory) {
            Ok(()) => {
                cleanup(&job, &task);
                Ok(UpdateReport::Failed {
                    error,
                    rollback: RollbackReport::RolledBack,
                })
            }
            Err(rollback_error) => Ok(UpdateReport::Failed {
                error,
                rollback: RollbackReport::ManualRepair(format!(
                    "回退未完全成功：{rollback_error}。备份保存在 {}，请手动修复或重新全量安装",
                    stage.display()
                )),
            }),
        },
    }
}

/// Recovers a saved task that was interrupted by a restart.
fn recover(job: &UpdateJob, task: &DirectoryTaskRuntime) -> Option<UpdateReport> {
    match update::recovery(job.phase) {
        Recovery::ResumeDownload | Recovery::WaitForExit => None,
        Recovery::RollBack => {
            let report = match rollback(job, &job.directory) {
                Ok(()) => {
                    cleanup(job, task);
                    UpdateReport::Failed {
                        error: "上次应用更新被中断".into(),
                        rollback: RollbackReport::RolledBack,
                    }
                }
                Err(error) => UpdateReport::Failed {
                    error: "上次应用更新被中断".into(),
                    rollback: RollbackReport::ManualRepair(error),
                },
            };
            Some(report)
        }
        Recovery::Verify => {
            let verified = local_tag(&job.directory).as_deref() == Ok(job.to_tag.as_str())
                && validate_installation(&job.directory).is_ok();
            if verified {
                cleanup(job, task);
                Some(UpdateReport::Applied {
                    target: job.to_tag.clone(),
                })
            } else {
                let rollback = match rollback(job, &job.directory) {
                    Ok(()) => RollbackReport::RolledBack,
                    Err(error) => RollbackReport::ManualRepair(error),
                };
                Some(UpdateReport::Failed {
                    error: "上次更新未能通过完成校验".into(),
                    rollback,
                })
            }
        }
        Recovery::CleanUp => {
            cleanup(job, task);
            Some(UpdateReport::Applied {
                target: job.to_tag.clone(),
            })
        }
    }
}

fn cleanup(job: &UpdateJob, task: &DirectoryTaskRuntime) {
    if let Ok(stage) = job.stage() {
        DirectoryTaskRuntime::cleanup_stage(&stage);
    }
    task.remove_journal();
}

/// Copies pre-staged preload bundles into the update staging area.
///
/// Only bundles the current plan needs are seeded, and only when nothing is
/// staged yet; the download step that follows re-verifies each seeded bundle
/// before reuse.
fn copy_seed_bundles(plan: &PatchPlan, seed: &Path, bundles: &Path) -> Result<(), String> {
    for id in plan.bundles.keys() {
        let source = seed.join(id);
        let destination = bundles.join(id);
        if optional(fs::symlink_metadata(&destination))?.is_some()
            || optional(fs::symlink_metadata(&source))?.is_none()
        {
            continue;
        }
        fs::hard_link(&source, &destination)
            .or_else(|_| fs::copy(&source, &destination).map(drop))
            .map_err(|error| format!("无法复用预下载文件 {id}：{error}"))?;
    }
    Ok(())
}

pub(super) async fn download_bundles(
    transfer: Option<&dyn sophon::Transfer>,
    build: &sophon::PatchBuild,
    plan: &PatchPlan,
    bundles: &Path,
    control: &UpdateControl,
) -> Result<bool, String> {
    let mut owned = None;
    let transfer = open_transfer(transfer, &mut owned)?;
    let mut written = 0_u64;
    control.set_stage(UpdateStage::Downloading);
    control.report(written, plan.download_bytes);
    for (id, bundle) in &plan.bundles {
        if control.is_paused() {
            return Ok(false);
        }
        let path = bundles.join(id);
        if let Some(metadata) = regular_file(&path)?
            && metadata.len() == bundle.size
        {
            let bytes = fs::read(&path).map_err(io_error)?;
            if update::verify_bundle(bundle, &bytes).is_ok() {
                written = written.saturating_add(bundle.size);
                control.report(written, plan.download_bytes);
                continue;
            }
            fs::remove_file(&path).map_err(io_error)?;
        }
        let category = build
            .category(&bundle.category)
            .ok_or_else(|| format!("增量构建缺少 {} 资源", bundle.category))?;
        let url = category.diff_url(id)?;
        let partial = bundles.join(format!("{id}.part"));
        if transfer
            .get_file(&url, &partial, bundle.size, &|| control.is_paused())
            .await?
            == sophon::FileDownload::Paused
        {
            return Ok(false);
        }
        let bytes = tokio::fs::read(&partial).await.map_err(io_error)?;
        if let Err(error) = update::verify_bundle(bundle, &bytes) {
            let _ = tokio::fs::remove_file(&partial).await;
            return Err(error);
        }
        tokio::fs::rename(&partial, &path).await.map_err(io_error)?;
        written = written.saturating_add(bundle.size);
        control.report(written, plan.download_bytes);
    }
    Ok(true)
}

fn temp_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(TEMP_SUFFIX);
    PathBuf::from(name)
}

fn is_temp_name(name: &OsStr) -> bool {
    name.to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(TEMP_SUFFIX)
}

/// Deletes temporary files an interrupted apply left in the game tree.
///
/// Only regular files carrying our suffix are removed; directories and links
/// are never followed or deleted, so reparse points cannot escape `directory`.
fn remove_stale_temps(directory: &Path) -> Result<(), String> {
    let mut pending = vec![directory.to_path_buf()];
    let mut failures = Vec::new();
    while let Some(current) = pending.pop() {
        let entries = match fs::read_dir(&current) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                failures.push(format!("{}：{error}", current.display()));
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    failures.push(format!("{}：{error}", current.display()));
                    continue;
                }
            };
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(error) => {
                    failures.push(format!("{}：{error}", entry.path().display()));
                    continue;
                }
            };
            if file_type.is_dir() {
                pending.push(entry.path());
            } else if file_type.is_file()
                && is_temp_name(&entry.file_name())
                && let Err(error) = fs::remove_file(entry.path())
                && error.kind() != std::io::ErrorKind::NotFound
            {
                failures.push(format!(
                    "无法删除增量更新临时文件 {}：{error}",
                    entry.path().display()
                ));
            }
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("；"))
    }
}

/// Verifies target files the patch leaves untouched already match the target.
fn verify_kept(directory: &Path, plan: &PatchPlan) -> Result<(), String> {
    for entry in &plan.kept {
        let target = directory.join(&entry.path);
        let metadata = regular_file(&target)?
            .ok_or_else(|| format!("缺少无需更新的目标文件：{}", entry.path))?;
        if metadata.len() != entry.size || file_md5(&target)? != entry.md5.to_ascii_lowercase() {
            return Err(format!("无需更新的目标文件与目标版本不符：{}", entry.path));
        }
    }
    Ok(())
}

/// Backs up every target and verifies every original before any write.
fn prepare_apply(
    directory: &Path,
    plan: &PatchPlan,
    backup_dir: &Path,
) -> Result<Vec<ApplyRecord>, String> {
    verify_kept(directory, plan)?;
    for entry in &plan.entries {
        let target = directory.join(&entry.path);
        if let Some(original) = &entry.original {
            let source = directory.join(&original.path);
            let metadata = regular_file(&source)?
                .ok_or_else(|| format!("缺少待更新的原文件：{}", original.path))?;
            if metadata.len() != original.size
                || file_md5(&source)? != original.md5.to_ascii_lowercase()
            {
                return Err(format!("原文件与增量清单不符：{}", original.path));
            }
        } else {
            require_absent(&target)?;
        }
        let parent = target.parent().ok_or("官方文件缺少父目录")?;
        create_subdirectories(directory, parent)?;
    }
    let largest = plan
        .entries
        .iter()
        .map(|entry| entry.size)
        .max()
        .unwrap_or(0);
    ensure_capacity(
        plan.needed_space(largest),
        available_bytes(directory)?,
        directory,
    )?;

    let mut records = Vec::new();
    for (index, entry) in plan.entries.iter().enumerate() {
        records.push(backup_record(
            directory,
            &entry.path,
            &backup_dir.join(format!("file-{index}")),
            entry.md5.clone(),
        )?);
        if let Some(original) = &entry.original
            && update::folded_path(&original.path) != update::folded_path(&entry.path)
        {
            records.push(backup_record(
                directory,
                &original.path,
                &backup_dir.join(format!("original-{index}")),
                String::new(),
            )?);
        }
    }
    for (index, path) in plan.deletes.iter().enumerate() {
        let record = backup_record(
            directory,
            path,
            &backup_dir.join(format!("deleted-{index}")),
            String::new(),
        )?;
        if record.existed {
            records.push(record);
        }
    }
    Ok(records)
}

fn apply(directory: &Path, plan: &PatchPlan, bundles: &Path) -> Result<(), String> {
    for entry in &plan.entries {
        let target = directory.join(&entry.path);
        let bundle_path = bundles.join(&entry.bundle);
        let temp = temp_path(&target);
        let outcome = (|| -> Result<(), String> {
            let mut output = File::create(&temp).map_err(io_error)?;
            match entry.apply_kind(plan.patch_mode) {
                ApplyKind::Copy => {
                    let mut bundle = File::open(&bundle_path).map_err(io_error)?;
                    bundle
                        .seek(SeekFrom::Start(entry.offset))
                        .map_err(io_error)?;
                    std::io::copy(&mut bundle.take(entry.length), &mut output).map_err(io_error)?;
                }
                ApplyKind::Hdiff => {
                    let mut bundle = File::open(&bundle_path).map_err(io_error)?;
                    let mut old = entry
                        .original
                        .as_ref()
                        .map(|original| {
                            File::open(directory.join(&original.path)).map_err(io_error)
                        })
                        .transpose()?;
                    super::hdiff::apply(
                        old.as_mut(),
                        &mut bundle,
                        entry.offset,
                        entry.length,
                        &mut output,
                    )?;
                }
            }
            // Flush the new file before its atomic rename so a later journal
            // `Complete` entry cannot point at unflushed data after power loss.
            // This runs once per file, not per byte, so buffered HDIFF13 output
            // keeps its throughput while preserving crash durability.
            output.sync_all().map_err(io_error)
        })();
        if let Err(error) = outcome {
            let _ = fs::remove_file(&temp);
            return Err(format!("{}：{error}", entry.path));
        }
        if file_md5(&temp)? != entry.md5.to_ascii_lowercase() {
            let _ = fs::remove_file(&temp);
            return Err(format!("写入后的文件校验失败：{}", entry.path));
        }
        fs::rename(&temp, &target).map_err(io_error)?;
    }
    // A patch may rename a file; the old name is removed after publishing.
    for entry in &plan.entries {
        if let Some(original) = &entry.original
            && update::folded_path(&original.path) != update::folded_path(&entry.path)
        {
            let source = directory.join(&original.path);
            if optional(fs::symlink_metadata(&source))?.is_some() {
                fs::remove_file(&source).map_err(io_error)?;
            }
        }
    }
    // Files absent from the target version are removed after publishing;
    // their backups let a failed verification restore them.
    for path in &plan.deletes {
        let target = directory.join(path);
        if optional(fs::symlink_metadata(&target))?.is_some() {
            fs::remove_file(&target).map_err(io_error)?;
        }
    }
    let config = directory.join(CONFIG);
    let contents = fs::read_to_string(&config).map_err(io_error)?;
    atomic_write(
        &config,
        update::set_game_version(&contents, &plan.target).as_bytes(),
    )
}

fn verify(directory: &Path, plan: &PatchPlan, target: &str) -> Result<(), String> {
    if local_tag(directory)? != target {
        return Err("更新后的版本号与目标版本不一致".into());
    }
    for entry in &plan.entries {
        let path = directory.join(&entry.path);
        let metadata =
            regular_file(&path)?.ok_or_else(|| format!("更新后缺少文件：{}", entry.path))?;
        if metadata.len() != entry.size || file_md5(&path)? != entry.md5.to_ascii_lowercase() {
            return Err(format!("更新后文件校验失败：{}", entry.path));
        }
    }
    verify_kept(directory, plan)?;
    for path in &plan.deletes {
        if optional(fs::symlink_metadata(directory.join(path)))?.is_some() {
            return Err(format!("更新后仍存在应删除的文件：{path}"));
        }
    }
    validate_installation(directory)?;
    Ok(())
}

fn rollback(job: &UpdateJob, directory: &Path) -> Result<(), String> {
    let mut failures = Vec::new();
    if let Err(error) = rollback_records(&job.records, directory) {
        failures.push(error);
    }
    if let Some(backup) = &job.config_backup
        && let Err(error) = fs::copy(backup, directory.join(CONFIG))
    {
        failures.push(format!("恢复 config.ini 失败：{error}"));
    }
    if let Err(error) = remove_stale_temps(directory) {
        log::warn!("清理增量更新临时文件失败：{error}");
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("；"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message as _;
    use reqwest::Url;
    use std::{
        future::Future,
        pin::Pin,
        sync::atomic::{AtomicUsize, Ordering},
        time::SystemTime,
    };

    fn patch_build() -> Result<sophon::PatchBuild, String> {
        serde_json::from_value(serde_json::json!({
            "tag": "7.3.0",
            "build_id": "patch-build",
            "manifests": [{
                "matching_field": "game",
                "manifest": {
                    "id": "manifest",
                    "checksum": "d41d8cd98f00b204e9800998ecf8427e",
                    "compressed_size": "1",
                    "uncompressed_size": "1"
                },
                "manifest_download": {
                    "url_prefix": "https://autopatchcn.yuanshen.com/client_app/sophon/manifests/fixture",
                    "url_suffix": "", "compression": 1, "encryption": 0
                },
                "diff_download": {
                    "url_prefix": "https://autopatchcn.yuanshen.com/client_app/sophon/diff/fixture",
                    "url_suffix": "", "compression": 0, "encryption": 0
                },
                "stats": {"7.2.0": {"compressed_size": "1"}}
            }]
        }))
        .map_err(|error| error.to_string())
    }

    #[test]
    fn converts_official_patch_manifests_into_a_domain_plan() -> Result<(), String> {
        let build = patch_build()?;
        let manifest = sophon::PatchManifest {
            files: vec![sophon::PatchFile {
                path: "a.bin".into(),
                size: 24,
                md5: "900150983cd24fb0d6963f7d28e17f72".into(),
                diffs: vec![sophon::DiffInfo {
                    tag: "7.2.0".into(),
                    diff: Some(sophon::DiffFile {
                        id: "bundle".into(),
                        tag: "7.3.0".into(),
                        build_id: "patch-build".into(),
                        bundle_size: 64,
                        bundle_md5: "d41d8cd98f00b204e9800998ecf8427e".into(),
                        offset: 0,
                        length: 16,
                        original_file_name: String::new(),
                        original_file_size: 0,
                        original_file_md5: String::new(),
                    }),
                }],
            }],
            delete_tags: Vec::new(),
            patch_mode: 2,
        };
        let input = patch_input(&build, &[("game".to_owned(), manifest)], "7.2.0");
        assert_eq!(input.target, "7.3.0");
        assert_eq!(input.patch_mode, 2);
        assert_eq!(input.files.len(), 1);
        let plan = PatchPlan::build("7.2.0", &input).map_err(|reason| reason.message())?;
        assert_eq!(plan.download_bytes, 64);
        assert_eq!(plan.bundles.len(), 1);
        assert_eq!(plan.entries[0].size, 24);
        Ok(())
    }

    const OLD_EXE: &[u8] = b"old-exe-virtual-content";
    const NEW_EXE: &[u8] = b"new-exe-virtual-content-v2x";
    const NEW_DATA: &[u8] = b"brand-new-file-bytes";
    const OBSOLETE: &[u8] = b"obsolete";
    const KEPT: &[u8] = b"unchanged-file-content";
    const CONFIG_OLD: &str =
        "[General]\nchannel=1\nsub_channel=1\ngame_biz=hk4e_cn\ngame_version=7.2.0\n";

    fn packed(value: u64, out: &mut Vec<u8>) {
        let mut value = value;
        while value >= 0x80 {
            out.push(u8::try_from(value & 0x7F).unwrap_or_default() | 0x80);
            value >>= 7;
        }
        out.push(u8::try_from(value).unwrap_or_default());
    }

    /// Literal-only HDIFF13 patch replacing the whole old file.
    fn hdiff_literal(old: &[u8], new: &[u8]) -> Vec<u8> {
        assert!(new.len() <= 32, "fixture ctrl byte encodes runs up to 32");
        let mut out = b"HDIFF13&".to_vec();
        out.push(0);
        packed(new.len() as u64, &mut out);
        packed(old.len() as u64, &mut out);
        packed(0, &mut out);
        for (raw, compressed) in [
            (0_u64, 0_u64),
            (1_u64, 0_u64),
            (0_u64, 0_u64),
            (new.len() as u64, 0_u64),
        ] {
            packed(raw, &mut out);
            packed(compressed, &mut out);
        }
        out.push(u8::try_from(new.len() - 1).unwrap_or_default());
        out.extend_from_slice(new);
        out
    }

    fn md5_hex(bytes: &[u8]) -> String {
        format!("{:x}", md5::compute(bytes))
    }

    struct FixtureTransfer {
        branches: Vec<u8>,
        build: Vec<u8>,
        patch_build: Vec<u8>,
        manifest: Vec<u8>,
        bundle: Vec<u8>,
        requests: AtomicUsize,
    }

    impl sophon::Transfer for FixtureTransfer {
        fn get<'a>(
            &'a self,
            url: &'a Url,
            _limit: u64,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + 'a>> {
            self.requests.fetch_add(1, Ordering::SeqCst);
            let path = url.path().to_owned();
            let result = if path.ends_with("getGameBranches") {
                Ok(self.branches.clone())
            } else if path.ends_with("getBuild") {
                Ok(self.build.clone())
            } else if path.ends_with("patchmanifest") {
                Ok(self.manifest.clone())
            } else if path.ends_with("bundle1") {
                Ok(self.bundle.clone())
            } else {
                Err(format!("unexpected fixture URL: {path}"))
            };
            Box::pin(async move { result })
        }

        fn post<'a>(
            &'a self,
            _url: &'a Url,
            _limit: u64,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + 'a>> {
            self.requests.fetch_add(1, Ordering::SeqCst);
            let bytes = self.patch_build.clone();
            Box::pin(async move { Ok(bytes) })
        }
    }

    fn task(app_data: &AppDataDir) -> DirectoryTaskRuntime {
        DirectoryTaskRuntime::new(app_data, TaskKind::Update)
    }

    struct UpdateFixture {
        root: PathBuf,
        game: PathBuf,
        app_data: AppDataDir,
        runtime: tokio::runtime::Runtime,
        transfer: FixtureTransfer,
        bundle: Vec<u8>,
    }

    impl Drop for UpdateFixture {
        fn drop(&mut self) {
            // Tests assert with `?`, so a panic or early return must still not
            // leave a staging root behind for the next test or run.
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    impl UpdateFixture {
        fn clean(self) -> Result<(), String> {
            fs::remove_dir_all(&self.root).map_err(io_error)
        }

        fn run(
            &self,
            control: &UpdateControl,
            running: &dyn Fn() -> Result<bool, String>,
        ) -> Result<UpdateReport, String> {
            update(
                &self.app_data,
                &self.game,
                control,
                self.runtime.handle(),
                Some(&self.transfer),
                running,
            )
        }

        fn run_with_access(
            &self,
            control: &UpdateControl,
            running: &dyn Fn() -> Result<bool, String>,
            writable: bool,
            elevated: bool,
        ) -> Result<UpdateReport, String> {
            update_task(
                &self.app_data,
                &self.game,
                control,
                self.runtime.handle(),
                Some(&self.transfer),
                None,
                false,
                running,
                &|_, _| WriteAccess { writable, elevated },
            )
        }

        fn requests(&self) -> usize {
            self.transfer.requests.load(Ordering::SeqCst)
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one fixture builds the complete official response set"
    )]
    fn update_fixture() -> Result<UpdateFixture, String> {
        static FIXTURE_SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let sequence = FIXTURE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "genshin-go-update-test-{}-{seed}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&root).map_err(io_error)?;
        // On CI `temp_dir()` is the 8.3 short form (`RUNNER~1`), while the app
        // stores canonical paths (`runneradmin`). Canonicalising once makes the
        // fixture and every journal comparison agree; `normalize_directory` is
        // the same canonical form production uses (no `\\?\` prefix).
        let root = crate::native_environment::normalize_directory(&root)?;
        let game = root.join("Genshin Impact Game");
        fs::create_dir_all(game.join("YuanShen_Data")).map_err(io_error)?;
        fs::write(game.join(CONFIG), CONFIG_OLD).map_err(io_error)?;
        fs::write(game.join("YuanShen.exe"), OLD_EXE).map_err(io_error)?;
        fs::write(game.join("obsolete.bin"), OBSOLETE).map_err(io_error)?;
        fs::write(game.join("kept.bin"), KEPT).map_err(io_error)?;

        let hdiff = hdiff_literal(OLD_EXE, NEW_EXE);
        let mut bundle = NEW_DATA.to_vec();
        bundle.extend_from_slice(&hdiff);
        let bundle_md5 = md5_hex(&bundle);
        let bundle_size = bundle.len() as u64;
        let diff = |offset: u64, length: u64, original: Option<(&str, u64, String)>| {
            let (name, size, md5) = original.unwrap_or_default();
            sophon::DiffFile {
                id: "bundle1".into(),
                tag: "7.3.0".into(),
                build_id: "patchbuild".into(),
                bundle_size,
                bundle_md5: bundle_md5.clone(),
                offset,
                length,
                original_file_name: name.to_owned(),
                original_file_size: size,
                original_file_md5: md5,
            }
        };
        let manifest = sophon::PatchManifest {
            files: vec![
                sophon::PatchFile {
                    path: "new.bin".into(),
                    size: NEW_DATA.len() as u64,
                    md5: md5_hex(NEW_DATA),
                    diffs: vec![sophon::DiffInfo {
                        tag: "7.2.0".into(),
                        diff: Some(diff(0, NEW_DATA.len() as u64, None)),
                    }],
                },
                sophon::PatchFile {
                    path: "YuanShen.exe".into(),
                    size: NEW_EXE.len() as u64,
                    md5: md5_hex(NEW_EXE),
                    diffs: vec![sophon::DiffInfo {
                        tag: "7.2.0".into(),
                        diff: Some(diff(
                            NEW_DATA.len() as u64,
                            hdiff.len() as u64,
                            Some(("YuanShen.exe", OLD_EXE.len() as u64, md5_hex(OLD_EXE))),
                        )),
                    }],
                },
                // Official patch manifests list unchanged files without a
                // diff; the plan keeps them and verifies they already match.
                sophon::PatchFile {
                    path: "kept.bin".into(),
                    size: KEPT.len() as u64,
                    md5: md5_hex(KEPT),
                    diffs: Vec::new(),
                },
            ],
            delete_tags: vec![sophon::DeleteTag {
                tag: "7.2.0".into(),
                delete: Some(sophon::DeleteCollection {
                    files: vec![sophon::DeleteFile {
                        path: "obsolete.bin".into(),
                        size: OBSOLETE.len() as u64,
                        md5: md5_hex(OBSOLETE),
                    }],
                }),
            }],
            patch_mode: 0,
        }
        .encode_to_vec();
        let compressed = zstd::stream::encode_all(manifest.as_slice(), 1).map_err(io_error)?;
        let manifest_source = serde_json::json!({
            "url_prefix": "https://autopatchcn.yuanshen.com/client_app/sophon/manifests/fixture",
            "url_suffix": "", "compression": 1, "encryption": 0
        });
        let patch_build = serde_json::to_vec(&serde_json::json!({
            "retcode": 0, "message": "OK",
            "data": {
            "tag": "7.3.0", "build_id": "patchbuild",
            "manifests": [{
                "matching_field": "game",
                "manifest": {
                    "id": "patchmanifest", "checksum": md5_hex(&manifest),
                    "compressed_size": compressed.len().to_string(),
                    "uncompressed_size": manifest.len().to_string()
                },
                "manifest_download": manifest_source.clone(),
                "diff_download": {
                    "url_prefix": "https://autopatchcn.yuanshen.com/client_app/sophon/diff/fixture",
                    "url_suffix": "", "compression": 0, "encryption": 0
                },
                "stats": {"7.2.0": {}}
            }]
            }
        }))
        .map_err(|error| error.to_string())?;
        let branches = serde_json::to_vec(&serde_json::json!({
            "retcode": 0, "message": "OK",
            "data": {"game_branches": [{
                "game": {"id": "1Z8W5NHUQb", "biz": "hk4e_cn"},
                "main": {"branch": "main", "package_id": "package", "password": "password", "tag": "7.3.0"}
            }]}
        }))
        .map_err(|error| error.to_string())?;
        let build = serde_json::to_vec(&serde_json::json!({
            "retcode": 0, "message": "OK",
            "data": {"tag": "7.3.0", "build_id": "build", "manifests": [
                {
                    "matching_field": "game",
                    "manifest": {"id": "game", "checksum": "unused", "compressed_size": "1", "uncompressed_size": "1"},
                    "manifest_download": manifest_source.clone(), "chunk_download": manifest_source.clone()
                },
                {
                    "matching_field": "zh-cn",
                    "manifest": {"id": "voice", "checksum": "unused", "compressed_size": "1", "uncompressed_size": "1"},
                    "manifest_download": manifest_source, "chunk_download": manifest_source
                }
            ]}
        }))
        .map_err(|error| error.to_string())?;
        let app_data = AppDataDir::new(&root)?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?;
        Ok(UpdateFixture {
            root,
            game,
            app_data,
            runtime,
            transfer: FixtureTransfer {
                branches,
                build,
                patch_build,
                manifest: compressed,
                bundle: bundle.clone(),
                requests: AtomicUsize::new(0),
            },
            bundle,
        })
    }

    #[test]
    fn downloads_while_running_then_applies_after_the_game_exits() -> Result<(), String> {
        let fixture = update_fixture()?;
        let checks = AtomicUsize::new(0);
        // First check reports the game running (download may proceed); the
        // game has exited by the time the apply phase rechecks.
        let running = || Ok(checks.fetch_add(1, Ordering::SeqCst) == 0);
        let report = fixture.run(&UpdateControl::default(), &running)?;
        assert_eq!(
            report,
            UpdateReport::Applied {
                target: "7.3.0".into()
            }
        );
        assert_eq!(
            fs::read(fixture.game.join("new.bin")).map_err(io_error)?,
            NEW_DATA
        );
        assert_eq!(
            fs::read(fixture.game.join("YuanShen.exe")).map_err(io_error)?,
            NEW_EXE
        );
        assert!(!fixture.game.join("obsolete.bin").exists());
        let config = fs::read_to_string(fixture.game.join(CONFIG)).map_err(io_error)?;
        assert!(config.contains("game_version=7.3.0"), "{config}");
        assert!(config.contains("channel=1"), "{config}");
        assert_eq!(pending(&fixture.app_data)?, None);
        fixture.clean()
    }

    #[test]
    fn never_applies_while_the_game_is_running() -> Result<(), String> {
        let fixture = update_fixture()?;
        let control = UpdateControl::default();
        let checks = AtomicUsize::new(0);
        let running = || {
            // Once past the download, request a pause inside the wait loop.
            if checks.fetch_add(1, Ordering::SeqCst) >= 1 {
                control.pause();
            }
            Ok(true)
        };
        let report = fixture.run(&control, &running)?;
        assert_eq!(report, UpdateReport::WaitingForExit);
        assert_eq!(
            fs::read(fixture.game.join("YuanShen.exe")).map_err(io_error)?,
            OLD_EXE
        );
        assert!(!fixture.game.join("new.bin").exists());
        assert!(fixture.game.join("obsolete.bin").exists());
        let config = fs::read_to_string(fixture.game.join(CONFIG)).map_err(io_error)?;
        assert!(config.contains("game_version=7.2.0"), "{config}");
        assert_eq!(
            pending(&fixture.app_data)?,
            Some(crate::native_environment::normalize_directory(
                &fixture.game
            )?)
        );
        fixture.clean()
    }

    #[test]
    fn a_corrupt_bundle_fails_before_any_game_file_changes() -> Result<(), String> {
        let mut fixture = update_fixture()?;
        fixture.transfer.bundle = vec![0xFF; fixture.bundle.len()];
        let outcome = fixture.run(&UpdateControl::default(), &|| Ok(false));
        let Err(error) = outcome else {
            return Err("corrupt bundle unexpectedly succeeded".into());
        };
        assert!(error.contains("校验失败"), "{error}");
        assert_eq!(
            fs::read(fixture.game.join("YuanShen.exe")).map_err(io_error)?,
            OLD_EXE
        );
        assert!(!fixture.game.join("new.bin").exists());
        let config = fs::read_to_string(fixture.game.join(CONFIG)).map_err(io_error)?;
        assert!(config.contains("game_version=7.2.0"), "{config}");
        let job = UpdateJob::load(&task(&fixture.app_data))?.ok_or("missing update journal")?;
        let bundles = job.stage()?.join("bundles");
        assert!(!bundles.join("bundle1").exists());
        assert!(
            !bundles.join("bundle1.part").exists(),
            "corrupt partial bundle must be discarded"
        );
        fixture.clean()
    }

    #[test]
    fn a_verified_bundle_in_staging_is_reused_without_redownloading() -> Result<(), String> {
        let mut fixture = update_fixture()?;
        let paused = UpdateControl::default();
        paused.pause();
        assert_eq!(fixture.run(&paused, &|| Ok(false))?, UpdateReport::Paused);
        let job = UpdateJob::load(&task(&fixture.app_data))?.ok_or("missing update journal")?;
        let staged = job.stage()?.join("bundles").join("bundle1");
        fs::write(&staged, &fixture.bundle).map_err(io_error)?;
        // A fresh download would now fail verification; the staged copy must win.
        fixture.transfer.bundle = vec![0xFF; fixture.bundle.len()];
        let report = fixture.run(&UpdateControl::default(), &|| Ok(false))?;
        assert_eq!(
            report,
            UpdateReport::Applied {
                target: "7.3.0".into()
            }
        );
        assert_eq!(
            fs::read(fixture.game.join("YuanShen.exe")).map_err(io_error)?,
            NEW_EXE
        );
        fixture.clean()
    }

    #[test]
    fn an_interrupted_apply_rolls_back_on_the_next_run() -> Result<(), String> {
        let fixture = update_fixture()?;
        let stage = fixture.root.join(".genshin-go-update-4242");
        let backups = stage.join("backups");
        fs::create_dir_all(&backups).map_err(io_error)?;
        let exe_backup = backups.join("file-0");
        fs::write(&exe_backup, OLD_EXE).map_err(io_error)?;
        let deleted_backup = backups.join("deleted-0");
        fs::write(&deleted_backup, OBSOLETE).map_err(io_error)?;
        let config_backup = backups.join(CONFIG);
        fs::write(&config_backup, CONFIG_OLD).map_err(io_error)?;
        // Simulate a half-applied directory: exe half-written, new file
        // published, obsolete file already deleted, version already bumped.
        fs::write(fixture.game.join("YuanShen.exe"), b"half").map_err(io_error)?;
        fs::write(fixture.game.join("new.bin"), NEW_DATA).map_err(io_error)?;
        fs::remove_file(fixture.game.join("obsolete.bin")).map_err(io_error)?;
        fs::write(
            fixture.game.join(CONFIG),
            update::set_game_version(CONFIG_OLD, "7.3.0"),
        )
        .map_err(io_error)?;
        // An interrupted apply leaves its per-target temporary file behind.
        let stale_top = fixture.game.join("00101087.blk.genshin-go.tmp");
        fs::write(&stale_top, b"partial").map_err(io_error)?;
        let stale_nested = fixture
            .game
            .join("YuanShen_Data")
            .join("00101087.blk.genshin-go.tmp");
        fs::write(&stale_nested, b"partial").map_err(io_error)?;
        let preserved = fixture.game.join("00101087.blk.genshin-go.tmp.keep");
        fs::write(&preserved, b"keep").map_err(io_error)?;
        let job = UpdateJob {
            id: "4242".into(),
            directory: fixture.game.clone(),
            from_tag: "7.2.0".into(),
            to_tag: "7.3.0".into(),
            phase: JournalPhase::Applying,
            records: vec![
                ApplyRecord {
                    path: "YuanShen.exe".into(),
                    existed: true,
                    backup: Some(exe_backup.to_string_lossy().into_owned()),
                    target_md5: md5_hex(NEW_EXE),
                },
                ApplyRecord {
                    path: "new.bin".into(),
                    existed: false,
                    backup: None,
                    target_md5: md5_hex(NEW_DATA),
                },
                ApplyRecord {
                    path: "obsolete.bin".into(),
                    existed: true,
                    backup: Some(deleted_backup.to_string_lossy().into_owned()),
                    target_md5: String::new(),
                },
            ],
            config_backup: Some(config_backup.to_string_lossy().into_owned()),
        };
        job.save(&task(&fixture.app_data))?;
        let report = fixture.run(&UpdateControl::default(), &|| Ok(false))?;
        assert_eq!(
            report,
            UpdateReport::Failed {
                error: "上次应用更新被中断".into(),
                rollback: RollbackReport::RolledBack,
            }
        );
        assert_eq!(
            fs::read(fixture.game.join("YuanShen.exe")).map_err(io_error)?,
            OLD_EXE
        );
        assert!(!fixture.game.join("new.bin").exists());
        assert_eq!(
            fs::read(fixture.game.join("obsolete.bin")).map_err(io_error)?,
            OBSOLETE
        );
        let config = fs::read_to_string(fixture.game.join(CONFIG)).map_err(io_error)?;
        assert!(config.contains("game_version=7.2.0"), "{config}");
        assert_eq!(pending(&fixture.app_data)?, None);
        assert!(!stale_top.exists());
        assert!(!stale_nested.exists());
        assert_eq!(fs::read(&preserved).map_err(io_error)?, b"keep");
        fixture.clean()
    }

    #[test]
    fn a_failed_apply_rolls_back_and_removes_stale_temp_files() -> Result<(), String> {
        let fixture = update_fixture()?;
        // A directory at the temp path makes the apply fail on `new.bin`.
        let blocked = fixture.game.join("new.bin.genshin-go.tmp");
        fs::create_dir(&blocked).map_err(io_error)?;
        let stale = fixture.game.join("00101087.blk.genshin-go.tmp");
        fs::write(&stale, b"partial").map_err(io_error)?;
        let nested = fixture
            .game
            .join("YuanShen_Data")
            .join("00101087.blk.genshin-go.tmp");
        fs::write(&nested, b"partial").map_err(io_error)?;

        let report = fixture.run(&UpdateControl::default(), &|| Ok(false))?;
        let UpdateReport::Failed { error, rollback } = report else {
            return Err(format!("expected a failed update, got {report:?}"));
        };
        assert!(error.contains("new.bin"), "{error}");
        assert_eq!(rollback, RollbackReport::RolledBack);
        assert!(blocked.is_dir());
        assert!(!stale.exists());
        assert!(!nested.exists());
        assert_eq!(
            fs::read(fixture.game.join("YuanShen.exe")).map_err(io_error)?,
            OLD_EXE
        );
        assert!(fixture.game.join("obsolete.bin").exists());
        assert!(!fixture.game.join("new.bin").exists());
        let config = fs::read_to_string(fixture.game.join(CONFIG)).map_err(io_error)?;
        assert!(config.contains("game_version=7.2.0"), "{config}");
        assert_eq!(pending(&fixture.app_data)?, None);
        fixture.clean()
    }

    #[test]
    fn launch_is_blocked_only_while_applying() -> Result<(), String> {
        let fixture = update_fixture()?;
        assert!(launch_guard(&fixture.app_data, &fixture.game)?.is_none());
        let mut job = UpdateJob::new(&fixture.game)?;
        job.phase = JournalPhase::Applying;
        job.save(&task(&fixture.app_data))?;
        let blocked = launch_guard(&fixture.app_data, &fixture.game).map(|_| "launched".to_owned());
        let Err(blocked) = blocked else {
            return Err("launch unexpectedly allowed while applying".into());
        };
        assert_eq!(blocked, update::UPDATE_BLOCKS_LAUNCH);
        job.phase = JournalPhase::Downloading;
        job.save(&task(&fixture.app_data))?;
        assert!(launch_guard(&fixture.app_data, &fixture.game)?.is_none());
        // A held per-directory lock also blocks launching.
        let lock_path = fixture.game.join(DIRECTORY_LOCK);
        let held = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
            .map_err(io_error)?;
        held.try_lock().map_err(|error| error.to_string())?;
        let locked = launch_guard(&fixture.app_data, &fixture.game).map(|_| "launched".to_owned());
        let Err(locked) = locked else {
            return Err("launch unexpectedly allowed under the directory lock".into());
        };
        assert_eq!(locked, update::UPDATE_BLOCKS_LAUNCH);
        drop(held);
        fixture.clean()
    }

    #[test]
    fn a_read_only_directory_reports_needs_elevation_before_any_request() -> Result<(), String> {
        let fixture = update_fixture()?;
        let report =
            fixture.run_with_access(&UpdateControl::default(), &|| Ok(false), false, false)?;
        assert_eq!(
            report,
            UpdateReport::NeedsElevation {
                directory: crate::native_environment::normalize_directory(&fixture.game)?,
            }
        );
        assert_eq!(fixture.requests(), 0);
        assert_eq!(
            pending(&fixture.app_data)?,
            Some(crate::native_environment::normalize_directory(
                &fixture.game
            )?)
        );
        let job = UpdateJob::load(&task(&fixture.app_data))?.ok_or("missing update journal")?;
        assert_eq!(job.phase, JournalPhase::NeedsElevation);
        assert_eq!(
            fs::read(fixture.game.join("YuanShen.exe")).map_err(io_error)?,
            OLD_EXE
        );
        let elevated =
            fixture.run_with_access(&UpdateControl::default(), &|| Ok(false), false, true);
        let Err(error) = elevated else {
            return Err("an elevated read-only directory must still fail".into());
        };
        assert!(error.contains("仍无法写入游戏目录"), "{error}");
        assert_eq!(fixture.requests(), 0);
        discard(&fixture.app_data)?;
        assert_eq!(pending(&fixture.app_data)?, None);
        fixture.clean()
    }

    #[test]
    fn only_a_needs_elevation_update_can_be_discarded() -> Result<(), String> {
        let fixture = update_fixture()?;
        let paused = UpdateControl::default();
        paused.pause();
        assert_eq!(fixture.run(&paused, &|| Ok(false))?, UpdateReport::Paused);
        let Err(error) = discard(&fixture.app_data) else {
            return Err("a started update was discarded".into());
        };
        assert!(error.contains("更新已经开始"), "{error}");
        assert!(pending(&fixture.app_data)?.is_some());
        fixture.clean()
    }

    #[test]
    fn update_refuses_a_directory_owned_by_another_directory_task() -> Result<(), String> {
        for (journal, kind) in [
            ("game-verify.json", "修复"),
            ("game-preload.json", "预下载"),
        ] {
            let fixture = update_fixture()?;
            fs::create_dir_all(fixture.app_data.root()).map_err(io_error)?;
            let body = serde_json::json!({
                "id": "123",
                "directory": fixture.game,
                "target": "7.2.0",
                "phase": "downloading",
                "from_tag": "7.2.0",
                "to_tag": "7.3.0",
            });
            fs::write(
                fixture.app_data.root().join(journal),
                serde_json::to_vec(&body).map_err(|error| error.to_string())?,
            )
            .map_err(io_error)?;
            let outcome = fixture.run(&UpdateControl::default(), &|| Ok(false));
            let Err(error) = outcome else {
                return Err(format!("update did not reject pending {journal}"));
            };
            assert!(error.contains(kind), "{error}");
            assert_eq!(fixture.requests(), 0);
            fixture.clean()?;
        }
        Ok(())
    }
}
