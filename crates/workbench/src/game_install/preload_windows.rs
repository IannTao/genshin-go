//! Windows executor for preloading the next version without applying it.
//!
//! Discovery compares the installed version, the release branch tag, and the
//! patch build of the official `pre_download` branch. When that branch exists
//! and runs ahead of the installed version it supplies its own credentials and
//! patch build; otherwise discovery falls back to the release branch, which
//! keeps the "no preload available" conclusion. Downloading reuses the
//! incremental bundle transfer into an independent staging area beside the
//! game directory, so it may run while the game is open and never rewrites
//! game files. Installing seeds the verified staged bundles into the
//! incremental update task, which then owns waiting for exit, the directory
//! lock, backups, applying, verifying, and rollback.

use super::{
    preload::{
        PendingPreload, PreloadDecision, PreloadJournalPhase, PreloadReport, decide_preload,
        is_staged_target_expired, remaining_to_download,
    },
    runtime::{DirectoryTaskRuntime, TaskKind, WriteAccess, WritePermission, probe_write_access},
    update::{PatchPlan, RollbackReport, UpdateControl, UpdateReport, Version, verify_bundle},
    update_windows::{
        download_bundles, fetch_manifests, local_tag, open_transfer, patch_input, update_with_seed,
    },
    windows::{available_bytes, ensure_capacity, ensure_directory, io_error, regular_file, sophon},
};
use crate::{local_db::AppDataDir, native_environment::validate_installation};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Persisted preload task, enough to resume downloads or install after a restart.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct PreloadJob {
    id: String,
    directory: PathBuf,
    from_tag: String,
    to_tag: String,
    phase: PreloadJournalPhase,
    /// Total bytes of the preload bundle set, persisted so a restored card can
    /// show the real size. Older journals lack this field and default to 0.
    #[serde(default)]
    download_bytes: u64,
    /// Whether this saved task was stopped because the directory needs
    /// administrator rights. Only such a task may be discarded.
    #[serde(default)]
    needs_elevation: bool,
}

impl PreloadJob {
    fn load(runtime: &DirectoryTaskRuntime) -> Result<Option<Self>, String> {
        let Some(bytes) = runtime.read_bytes()? else {
            return Ok(None);
        };
        let job: Self = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        if !job.directory.is_absolute()
            || job.id.is_empty()
            || !job.id.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err("本机预下载任务记录无效".into());
        }
        Ok(Some(job))
    }

    fn save(&self, runtime: &DirectoryTaskRuntime) -> Result<(), String> {
        runtime.write(self)
    }

    fn new(directory: &Path) -> Self {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or_else(|_| "0".to_owned(), |span| span.as_nanos().to_string());
        Self {
            id,
            directory: directory.to_path_buf(),
            from_tag: String::new(),
            to_tag: String::new(),
            phase: PreloadJournalPhase::Downloading,
            download_bytes: 0,
            needs_elevation: false,
        }
    }

    /// Staging lives beside the game directory on the same volume, so the
    /// install step can hard-link verified bundles into the update staging.
    fn stage(&self) -> Result<PathBuf, String> {
        self.directory
            .parent()
            .map(|parent| parent.join(format!(".genshin-go-preload-{}", self.id)))
            .ok_or_else(|| "游戏目录缺少上一级目录".into())
    }

    fn bundles(&self) -> Result<PathBuf, String> {
        Ok(self.stage()?.join("bundles"))
    }
}

fn cleanup(job: &PreloadJob, runtime: &DirectoryTaskRuntime) {
    if let Ok(stage) = job.stage() {
        DirectoryTaskRuntime::cleanup_stage(&stage);
    }
    runtime.remove_journal();
}

/// Reads a saved preload task back at startup, if present.
pub(crate) fn pending(app_data: &AppDataDir) -> Result<Option<PendingPreload>, String> {
    let runtime = DirectoryTaskRuntime::new(app_data, TaskKind::Preload);
    Ok(PreloadJob::load(&runtime)?.map(|job| PendingPreload {
        directory: job.directory,
        current: job.from_tag,
        target: job.to_tag,
        downloaded: job.phase == PreloadJournalPhase::Downloaded,
        download_bytes: job.download_bytes,
    }))
}

struct Discovery {
    released: String,
    patch_target: String,
    decision: PreloadDecision,
    build: sophon::PatchBuild,
    plan: Option<PatchPlan>,
}

/// Whether the official `pre_download` tag runs ahead of the installation.
fn is_ahead(tag: &str, current: &str) -> bool {
    matches!(
        (Version::parse(tag), Version::parse(current)),
        (Some(tag), Some(current)) if tag > current
    )
}

/// Fetches the official branches and the patch build preload should target.
///
/// The `pre_download` branch is only used when it is ahead of `current`; its
/// package id, branch name, and password belong together, so mixing them with
/// the release credentials would request the wrong build.
async fn discover(transfer: &dyn sophon::Transfer, current: &str) -> Result<Discovery, String> {
    let branches = sophon::releases(transfer).await?;
    let released = branches.main.tag.clone();
    let source = match branches.pre_download {
        Some(pre_download) if is_ahead(&pre_download.tag, current) => pre_download,
        _ => branches.main,
    };
    let build = sophon::patch_build_for(transfer, &source).await?;
    let patch_target = build.tag.clone();
    let plan_result = match fetch_manifests(transfer, &build, current).await {
        Ok(manifests) => PatchPlan::build(current, &patch_input(&build, &manifests, current)),
        Err(reason) => Err(reason),
    };
    let decision = decide_preload(current, &released, Some(&patch_target), plan_result.clone());
    Ok(Discovery {
        released,
        patch_target,
        decision,
        build,
        plan: plan_result.ok(),
    })
}

/// Verified bundle bytes already staged for `plan`.
fn staged_verified(plan: &PatchPlan, bundles: &Path) -> Result<u64, String> {
    let mut staged = 0_u64;
    for (id, bundle) in &plan.bundles {
        let path = bundles.join(id);
        if let Some(metadata) = regular_file(&path)?
            && metadata.len() == bundle.size
        {
            let bytes = fs::read(&path).map_err(io_error)?;
            if verify_bundle(bundle, &bytes).is_ok() {
                staged = staged.saturating_add(bundle.size);
            }
        }
    }
    Ok(staged)
}

fn staged_bytes_for(
    job: Option<&PreloadJob>,
    directory: &Path,
    current: &str,
    target: &str,
    plan: Option<&PatchPlan>,
) -> Result<u64, String> {
    let (Some(job), Some(plan)) = (job, plan) else {
        return Ok(0);
    };
    if job.directory != directory || job.from_tag != current || job.to_tag != target {
        return Ok(0);
    }
    staged_verified(plan, &job.bundles()?)
}

fn expired_report(
    job: Option<&PreloadJob>,
    directory: &Path,
    current: &str,
    discovery: &Discovery,
) -> Option<PreloadReport> {
    let job = job.filter(|job| job.directory == directory)?;
    if job.to_tag.is_empty()
        || !is_staged_target_expired(
            &job.to_tag,
            current,
            &discovery.released,
            Some(&discovery.patch_target),
        )
    {
        return None;
    }
    Some(PreloadReport::Expired {
        target: job.to_tag.clone(),
        released: discovery.released.clone(),
    })
}

fn decision_report(
    discovery: &Discovery,
    directory: &Path,
    current: &str,
    job: Option<&PreloadJob>,
) -> Result<PreloadReport, String> {
    Ok(match &discovery.decision {
        PreloadDecision::UpToDate { .. } | PreloadDecision::NotAvailable { .. } => {
            PreloadReport::NotAvailable {
                current: current.to_owned(),
                released: discovery.released.clone(),
            }
        }
        PreloadDecision::Available {
            target,
            download_bytes,
            ..
        } => PreloadReport::Available {
            current: current.to_owned(),
            released: discovery.released.clone(),
            target: target.clone(),
            download_bytes: *download_bytes,
            staged_bytes: staged_bytes_for(
                job,
                directory,
                current,
                target,
                discovery.plan.as_ref(),
            )?,
        },
        PreloadDecision::Released {
            target,
            download_bytes,
            ..
        } => PreloadReport::Released {
            current: current.to_owned(),
            target: target.clone(),
            download_bytes: *download_bytes,
            staged_bytes: staged_bytes_for(
                job,
                directory,
                current,
                target,
                discovery.plan.as_ref(),
            )?,
        },
        PreloadDecision::Unavailable { target, reason, .. } => PreloadReport::Unavailable {
            current: current.to_owned(),
            released: discovery.released.clone(),
            target: target.clone(),
            reason: reason.message(),
        },
    })
}

/// Checks whether a preload target exists, without downloading anything.
pub(crate) fn check(
    app_data: &AppDataDir,
    directory: &Path,
    control: &UpdateControl,
    runtime: &tokio::runtime::Handle,
    transfer: Option<&dyn sophon::Transfer>,
) -> Result<PreloadReport, String> {
    let directory = validate_installation(directory)?;
    let current = local_tag(&directory)?;
    let task = DirectoryTaskRuntime::new(app_data, TaskKind::Preload);
    let job = PreloadJob::load(&task)?;
    control.set_stage(super::update::UpdateStage::Checking);
    let mut owned = None;
    let discovery = runtime.block_on(async {
        let transfer = open_transfer(transfer, &mut owned)?;
        discover(transfer, &current).await
    })?;
    if let Some(report) = expired_report(job.as_ref(), &directory, &current, &discovery) {
        return Ok(report);
    }
    decision_report(&discovery, &directory, &current, job.as_ref())
}

/// Downloads every bundle of the preload target into staging, never applying.
pub(crate) fn download(
    app_data: &AppDataDir,
    directory: &Path,
    control: &UpdateControl,
    runtime: &tokio::runtime::Handle,
    transfer: Option<&dyn sophon::Transfer>,
) -> Result<PreloadReport, String> {
    download_with_access(
        app_data,
        directory,
        control,
        runtime,
        transfer,
        &probe_write_access,
    )
}

fn download_with_access(
    app_data: &AppDataDir,
    directory: &Path,
    control: &UpdateControl,
    runtime: &tokio::runtime::Handle,
    transfer: Option<&dyn sophon::Transfer>,
    write_access: &dyn Fn(&Path, &Path) -> WriteAccess,
) -> Result<PreloadReport, String> {
    let task = DirectoryTaskRuntime::new(app_data, TaskKind::Preload);
    let _lock = task.lock()?;
    task.ensure_directory_available(directory)?;

    let directory = directory.to_path_buf();
    let mut job = match PreloadJob::load(&task)? {
        Some(existing) if existing.directory != directory => {
            return Err("已有未完成的其他游戏预下载，请先继续该任务".into());
        }
        Some(existing) => existing,
        None => PreloadJob::new(&directory),
    };
    let directory = validate_installation(&directory)?;
    let current = local_tag(&directory)?;
    if !job.from_tag.is_empty() && job.from_tag != current {
        // The installation changed behind our back; the old staging no
        // longer describes this directory.
        if let Ok(stage) = job.stage() {
            DirectoryTaskRuntime::cleanup_stage(&stage);
        }
        job = PreloadJob::new(&directory);
    }
    let stage_parent = directory
        .parent()
        .ok_or_else(|| "游戏目录缺少上一级目录".to_owned())?;
    if DirectoryTaskRuntime::write_permission_with(stage_parent, &directory, write_access)?
        == WritePermission::NeedsElevation
    {
        job.needs_elevation = true;
        job.save(&task)?;
        log::info!(
            "预下载需要管理员权限，已保存待预下载项：{}",
            directory.display()
        );
        return Ok(PreloadReport::NeedsElevation { directory });
    }
    if job.needs_elevation {
        job.needs_elevation = false;
        job.save(&task)?;
    }

    control.set_stage(super::update::UpdateStage::Checking);
    let mut owned = None;
    let discovery = runtime.block_on(async {
        let transfer = open_transfer(transfer, &mut owned)?;
        discover(transfer, &current).await
    })?;
    if let Some(report) = expired_report(Some(&job), &directory, &current, &discovery) {
        return Ok(report);
    }
    let plan = match &discovery.decision {
        PreloadDecision::Available { .. } | PreloadDecision::Released { .. } => discovery
            .plan
            .clone()
            .ok_or_else(|| "预下载清单不可用".to_owned())?,
        _ => {
            if job.from_tag.is_empty() && job.to_tag.is_empty() {
                cleanup(&job, &task);
            }
            return decision_report(&discovery, &directory, &current, Some(&job));
        }
    };
    let target = discovery.patch_target.clone();
    let bundles = job.bundles()?;
    ensure_directory(&job.stage()?)?;
    ensure_directory(&bundles)?;
    let staged = staged_verified(&plan, &bundles)?;
    ensure_capacity(
        remaining_to_download(plan.download_bytes, staged),
        available_bytes(&directory)?,
        &directory,
    )?;

    job.from_tag.clone_from(&current);
    job.to_tag.clone_from(&target);
    job.phase = PreloadJournalPhase::Downloading;
    job.download_bytes = plan.download_bytes;
    job.needs_elevation = false;
    job.save(&task)?;

    let downloaded = runtime.block_on(download_bundles(
        transfer,
        &discovery.build,
        &plan,
        &bundles,
        control,
    ))?;
    if !downloaded {
        return Ok(PreloadReport::Paused);
    }
    job.phase = PreloadJournalPhase::Downloaded;
    job.save(&task)?;
    if discovery.released == target {
        Ok(PreloadReport::ReadyToInstall {
            current,
            target,
            download_bytes: plan.download_bytes,
        })
    } else {
        Ok(PreloadReport::Downloaded {
            current,
            target,
            download_bytes: plan.download_bytes,
        })
    }
}

/// Installs staged bundles once the target is officially released.
///
/// The incremental update task owns the whole apply: it reuses the seeded
/// verified bundles, downloads only what is missing, waits for the game to
/// exit, and rewrites files under the directory lock with rollback.
pub(crate) fn install(
    app_data: &AppDataDir,
    directory: &Path,
    control: &UpdateControl,
    runtime: &tokio::runtime::Handle,
    transfer: Option<&dyn sophon::Transfer>,
    game_running: &dyn Fn() -> Result<bool, String>,
) -> Result<PreloadReport, String> {
    let task = DirectoryTaskRuntime::new(app_data, TaskKind::Preload);
    let _lock = task.lock()?;
    task.ensure_directory_available_allowing(directory, &[TaskKind::Update])?;

    let mut job = PreloadJob::load(&task)?
        .filter(|job| job.directory == directory)
        .ok_or_else(|| "没有已下载的预下载资源，请先完成预下载".to_owned())?;
    let directory = validate_installation(directory)?;
    let current = local_tag(&directory)?;
    if job.from_tag != current {
        return Ok(PreloadReport::Expired {
            target: job.to_tag.clone(),
            released: current,
        });
    }
    let stage_parent = directory
        .parent()
        .ok_or_else(|| "游戏目录缺少上一级目录".to_owned())?;
    if DirectoryTaskRuntime::write_permission(stage_parent, &directory)?
        == WritePermission::NeedsElevation
    {
        job.needs_elevation = true;
        job.save(&task)?;
        log::info!(
            "预下载安装需要管理员权限，已保存待预下载项：{}",
            directory.display()
        );
        return Ok(PreloadReport::NeedsElevation { directory });
    }
    if job.needs_elevation {
        job.needs_elevation = false;
        job.save(&task)?;
    }

    control.set_stage(super::update::UpdateStage::Checking);
    let mut owned = None;
    let discovery = runtime.block_on(async {
        let transfer = open_transfer(transfer, &mut owned)?;
        discover(transfer, &current).await
    })?;
    if let Some(report) = expired_report(Some(&job), &directory, &current, &discovery) {
        return Ok(report);
    }
    if discovery.released != job.to_tag {
        return Ok(PreloadReport::NotReleased {
            target: job.to_tag.clone(),
            released: discovery.released,
        });
    }

    let seed = job.bundles()?;
    let report = update_with_seed(
        app_data,
        &directory,
        control,
        runtime,
        transfer,
        Some(&seed),
        game_running,
    )?;
    Ok(match report {
        UpdateReport::Applied { target } => {
            cleanup(&job, &task);
            PreloadReport::Applied { target }
        }
        UpdateReport::UpToDate { current, .. } => {
            cleanup(&job, &task);
            PreloadReport::Applied { target: current }
        }
        UpdateReport::WaitingForExit => PreloadReport::WaitingForExit,
        UpdateReport::Paused => PreloadReport::Paused,
        UpdateReport::NeedsElevation { directory } => {
            super::update_windows::discard(app_data)?;
            job.needs_elevation = true;
            job.save(&task)?;
            PreloadReport::NeedsElevation { directory }
        }
        UpdateReport::Failed { error, rollback } => PreloadReport::Failed { error, rollback },
        UpdateReport::FullOnly { reason, .. } => PreloadReport::Failed {
            error: format!("预下载无法安装：{reason}"),
            rollback: RollbackReport::RolledBack,
        },
    })
}

/// Clears staged bundles and the preload journal for `directory`.
pub(crate) fn clear(app_data: &AppDataDir, directory: &Path) -> Result<(), String> {
    let task = DirectoryTaskRuntime::new(app_data, TaskKind::Preload);
    let _lock = task.lock()?;
    let Some(job) = PreloadJob::load(&task)? else {
        return Ok(());
    };
    if job.directory != directory {
        return Err("已有未完成的其他游戏预下载，请先处理该任务".into());
    }
    cleanup(&job, &task);
    Ok(())
}

/// Drops a saved preload task that waits for administrator rights.
///
/// Only a task stopped before touching the game files may be dropped. Staged
/// bundles are removed with the journal so no stale task stays behind.
pub(crate) fn discard(app_data: &AppDataDir) -> Result<(), String> {
    let task = DirectoryTaskRuntime::new(app_data, TaskKind::Preload);
    let _lock = task.lock()?;
    match PreloadJob::load(&task)? {
        Some(job) if job.needs_elevation => {
            cleanup(&job, &task);
            Ok(())
        }
        Some(_) => Err("预下载已经开始，不能取消；请继续预下载或清理暂存".into()),
        None => Ok(()),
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
        sync::{
            Mutex,
            atomic::{AtomicUsize, Ordering},
        },
        time::SystemTime,
    };

    const OLD_EXE: &[u8] = b"old-exe-virtual-content";
    const NEW_EXE: &[u8] = b"new-exe-virtual-content-v2x";
    const NEW_DATA: &[u8] = b"brand-new-file-bytes";
    const OBSOLETE: &[u8] = b"obsolete";
    const KEPT: &[u8] = b"unchanged-file-content";
    const CONFIG_OLD: &str =
        "[General]\nchannel=1\nsub_channel=1\ngame_biz=hk4e_cn\ngame_version=7.2.0\n";

    fn task(app_data: &AppDataDir) -> DirectoryTaskRuntime {
        DirectoryTaskRuntime::new(app_data, TaskKind::Preload)
    }

    fn journal_path(app_data: &AppDataDir) -> PathBuf {
        task(app_data).journal_path()
    }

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

    fn branches_json(tag: &str) -> Result<Vec<u8>, String> {
        branches_json_with_preload(tag, None)
    }

    /// Builds `getGameBranches`; `pre_download` carries its own credentials.
    fn branches_json_with_preload(
        tag: &str,
        pre_download: Option<(&str, &str, &str)>,
    ) -> Result<Vec<u8>, String> {
        let mut game = serde_json::json!({
            "game": {"id": "1Z8W5NHUQb", "biz": "hk4e_cn"},
            "main": {"branch": "main", "package_id": "package", "password": "password", "tag": tag}
        });
        if let Some((tag, package_id, password)) = pre_download {
            game["pre_download"] = serde_json::json!({
                "branch": "predownload",
                "package_id": package_id,
                "password": password,
                "tag": tag
            });
        }
        serde_json::to_vec(&serde_json::json!({
            "retcode": 0, "message": "OK",
            "data": {"game_branches": [game]}
        }))
        .map_err(|error| error.to_string())
    }

    fn build_json(tag: &str) -> Result<Vec<u8>, String> {
        let source = serde_json::json!({
            "url_prefix": "https://autopatchcn.yuanshen.com/client_app/sophon/manifests/fixture",
            "url_suffix": "", "compression": 1, "encryption": 0
        });
        serde_json::to_vec(&serde_json::json!({
            "retcode": 0, "message": "OK",
            "data": {"tag": tag, "build_id": "build", "manifests": [
                {
                    "matching_field": "game",
                    "manifest": {"id": "game", "checksum": "unused", "compressed_size": "1", "uncompressed_size": "1"},
                    "manifest_download": source.clone(), "chunk_download": source.clone()
                },
                {
                    "matching_field": "zh-cn",
                    "manifest": {"id": "voice", "checksum": "unused", "compressed_size": "1", "uncompressed_size": "1"},
                    "manifest_download": source, "chunk_download": source
                }
            ]}
        }))
        .map_err(|error| error.to_string())
    }

    fn patch_build_json(tag: &str) -> Result<Vec<u8>, String> {
        let source = serde_json::json!({
            "url_prefix": "https://autopatchcn.yuanshen.com/client_app/sophon/manifests/fixture",
            "url_suffix": "", "compression": 1, "encryption": 0
        });
        serde_json::to_vec(&serde_json::json!({
            "retcode": 0, "message": "OK",
            "data": {
            "tag": tag, "build_id": "patchbuild",
            "manifests": [{
                "matching_field": "game",
                "manifest": {
                    "id": "patchmanifest", "checksum": "unused",
                    "compressed_size": "1", "uncompressed_size": "1"
                },
                "manifest_download": source,
                "diff_download": {
                    "url_prefix": "https://autopatchcn.yuanshen.com/client_app/sophon/diff/fixture",
                    "url_suffix": "", "compression": 0, "encryption": 0
                },
                "stats": {"7.2.0": {}}
            }]
            }
        }))
        .map_err(|error| error.to_string())
    }

    struct FixtureTransfer {
        branches: Vec<u8>,
        build: Vec<u8>,
        patch_build: Vec<u8>,
        manifest: Vec<u8>,
        bundle: Vec<u8>,
        bundle_requests: AtomicUsize,
        patch_requests: Mutex<Vec<Vec<(String, String)>>>,
    }

    impl sophon::Transfer for FixtureTransfer {
        fn get<'a>(
            &'a self,
            url: &'a Url,
            _limit: u64,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + 'a>> {
            let path = url.path().to_owned();
            let result = if path.ends_with("getGameBranches") {
                Ok(self.branches.clone())
            } else if path.ends_with("getBuild") {
                Ok(self.build.clone())
            } else if path.ends_with("patchmanifest") {
                Ok(self.manifest.clone())
            } else if path.ends_with("bundle1") {
                self.bundle_requests.fetch_add(1, Ordering::SeqCst);
                Ok(self.bundle.clone())
            } else {
                Err(format!("unexpected fixture URL: {path}"))
            };
            Box::pin(async move { result })
        }

        fn post<'a>(
            &'a self,
            url: &'a Url,
            _limit: u64,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + 'a>> {
            let params = url
                .query_pairs()
                .map(|(key, value)| (key.into_owned(), value.into_owned()))
                .collect();
            if let Ok(mut requests) = self.patch_requests.lock() {
                requests.push(params);
            }
            let bytes = self.patch_build.clone();
            Box::pin(async move { Ok(bytes) })
        }
    }

    struct Fixture {
        root: PathBuf,
        game: PathBuf,
        app_data: AppDataDir,
        runtime: tokio::runtime::Runtime,
        transfer: FixtureTransfer,
        bundle_len: u64,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            // Tests assert with `?`, so a panic or early return must still not
            // leave a staging root behind for the next test or run.
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    impl Fixture {
        fn clean(self) -> Result<(), String> {
            fs::remove_dir_all(&self.root).map_err(io_error)
        }

        fn set_release(&mut self, tag: &str) -> Result<(), String> {
            self.transfer.branches = branches_json(tag)?;
            self.transfer.build = build_json(tag)?;
            Ok(())
        }

        fn set_patch_tag(&mut self, tag: &str) -> Result<(), String> {
            self.transfer.patch_build = patch_build_json(tag)?;
            Ok(())
        }

        fn set_pre_download(
            &mut self,
            pre_download: Option<(&str, &str, &str)>,
        ) -> Result<(), String> {
            self.transfer.branches = branches_json_with_preload("7.2.0", pre_download)?;
            Ok(())
        }

        /// Last `getPatchBuild` query, to assert which credentials were used.
        fn patch_param(&self, key: &str) -> Option<String> {
            self.transfer
                .patch_requests
                .lock()
                .ok()?
                .last()?
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.clone())
        }

        fn check(&self) -> Result<PreloadReport, String> {
            check(
                &self.app_data,
                &self.game,
                &UpdateControl::default(),
                self.runtime.handle(),
                Some(&self.transfer),
            )
        }

        fn download(&self, control: &UpdateControl) -> Result<PreloadReport, String> {
            download(
                &self.app_data,
                &self.game,
                control,
                self.runtime.handle(),
                Some(&self.transfer),
            )
        }

        fn download_with_access(
            &self,
            control: &UpdateControl,
            writable: bool,
            elevated: bool,
        ) -> Result<PreloadReport, String> {
            download_with_access(
                &self.app_data,
                &self.game,
                control,
                self.runtime.handle(),
                Some(&self.transfer),
                &|_, _| WriteAccess { writable, elevated },
            )
        }

        fn install(&self) -> Result<PreloadReport, String> {
            install(
                &self.app_data,
                &self.game,
                &UpdateControl::default(),
                self.runtime.handle(),
                Some(&self.transfer),
                &|| Ok(false),
            )
        }

        fn bundle_requests(&self) -> usize {
            self.transfer.bundle_requests.load(Ordering::SeqCst)
        }

        fn assert_untouched(&self) -> Result<(), String> {
            assert_eq!(
                fs::read(self.game.join("YuanShen.exe")).map_err(io_error)?,
                OLD_EXE
            );
            assert!(!self.game.join("new.bin").exists());
            assert!(self.game.join("obsolete.bin").exists());
            assert_eq!(
                fs::read(self.game.join("kept.bin")).map_err(io_error)?,
                KEPT
            );
            let config = fs::read_to_string(self.game.join("config.ini")).map_err(io_error)?;
            assert!(config.contains("game_version=7.2.0"), "{config}");
            Ok(())
        }

        /// A check must never create the journal or a staging directory.
        fn assert_no_staging(&self) -> Result<(), String> {
            assert!(!journal_path(&self.app_data).exists());
            for entry in fs::read_dir(&self.root).map_err(io_error)? {
                let name = entry.map_err(io_error)?.file_name();
                assert!(
                    !name.to_string_lossy().starts_with(".genshin-go-preload-"),
                    "{name:?}"
                );
            }
            Ok(())
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one fixture builds the complete official response set"
    )]
    fn fixture(bundle_size: Option<u64>) -> Result<Fixture, String> {
        static FIXTURE_SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let sequence = FIXTURE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "genshin-go-preload-test-{}-{seed}-{sequence}",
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
        fs::write(game.join("config.ini"), CONFIG_OLD).map_err(io_error)?;
        fs::write(game.join("YuanShen.exe"), OLD_EXE).map_err(io_error)?;
        fs::write(game.join("obsolete.bin"), OBSOLETE).map_err(io_error)?;
        fs::write(game.join("kept.bin"), KEPT).map_err(io_error)?;

        let hdiff = hdiff_literal(OLD_EXE, NEW_EXE);
        let mut bundle = NEW_DATA.to_vec();
        bundle.extend_from_slice(&hdiff);
        let bundle_md5 = md5_hex(&bundle);
        let bundle_size = bundle_size.unwrap_or(bundle.len() as u64);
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
        let app_data = AppDataDir::new(&root)?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Fixture {
            bundle_len: bundle.len() as u64,
            root,
            game,
            app_data,
            runtime,
            transfer: FixtureTransfer {
                branches: branches_json("7.2.0")?,
                build: build_json("7.2.0")?,
                patch_build,
                manifest: compressed,
                bundle,
                bundle_requests: AtomicUsize::new(0),
                patch_requests: Mutex::new(Vec::new()),
            },
        })
    }

    #[test]
    fn check_prefers_an_ahead_pre_download_branch_with_its_own_credentials() -> Result<(), String> {
        let mut fixture = fixture(None)?;
        fixture.set_pre_download(Some(("7.3.0", "prepackage", "prepassword")))?;
        assert_eq!(
            fixture.check()?,
            PreloadReport::Available {
                current: "7.2.0".into(),
                released: "7.2.0".into(),
                target: "7.3.0".into(),
                download_bytes: fixture.bundle_len,
                staged_bytes: 0,
            }
        );
        // The branch credentials travel together: the build must be requested
        // with the pre_download package id, branch, and password.
        assert_eq!(
            fixture.patch_param("branch").as_deref(),
            Some("predownload")
        );
        assert_eq!(
            fixture.patch_param("package_id").as_deref(),
            Some("prepackage")
        );
        assert_eq!(
            fixture.patch_param("password").as_deref(),
            Some("prepassword")
        );
        fixture.assert_untouched()?;
        fixture.assert_no_staging()?;
        assert_eq!(fixture.bundle_requests(), 0);
        fixture.clean()
    }

    #[test]
    fn pre_download_not_ahead_falls_back_to_the_release_branch() -> Result<(), String> {
        for tag in ["7.2.0", "7.1.0"] {
            let mut fixture = fixture(None)?;
            fixture.set_pre_download(Some((tag, "prepackage", "prepassword")))?;
            fixture.set_patch_tag("7.2.0")?;
            assert_eq!(
                fixture.check()?,
                PreloadReport::NotAvailable {
                    current: "7.2.0".into(),
                    released: "7.2.0".into(),
                }
            );
            assert_eq!(fixture.patch_param("branch").as_deref(), Some("main"));
            assert_eq!(
                fixture.patch_param("package_id").as_deref(),
                Some("package")
            );
            assert_eq!(fixture.patch_param("password").as_deref(), Some("password"));
            fixture.assert_untouched()?;
            fixture.assert_no_staging()?;
            fixture.clean()?;
        }
        Ok(())
    }

    #[test]
    fn missing_pre_download_falls_back_to_the_release_branch() -> Result<(), String> {
        let mut fixture = fixture(None)?;
        fixture.set_pre_download(None)?;
        fixture.set_patch_tag("7.2.0")?;
        assert_eq!(
            fixture.check()?,
            PreloadReport::NotAvailable {
                current: "7.2.0".into(),
                released: "7.2.0".into(),
            }
        );
        assert_eq!(fixture.patch_param("branch").as_deref(), Some("main"));
        fixture.assert_untouched()?;
        fixture.assert_no_staging()?;
        fixture.clean()
    }

    #[test]
    fn check_reports_available_then_download_stages_without_applying() -> Result<(), String> {
        let fixture = fixture(None)?;
        assert_eq!(
            fixture.check()?,
            PreloadReport::Available {
                current: "7.2.0".into(),
                released: "7.2.0".into(),
                target: "7.3.0".into(),
                download_bytes: fixture.bundle_len,
                staged_bytes: 0,
            }
        );
        assert_eq!(pending(&fixture.app_data)?, None);
        assert_eq!(fixture.bundle_requests(), 0);

        assert_eq!(
            fixture.download(&UpdateControl::default())?,
            PreloadReport::Downloaded {
                current: "7.2.0".into(),
                target: "7.3.0".into(),
                download_bytes: fixture.bundle_len,
            }
        );
        fixture.assert_untouched()?;
        assert_eq!(fixture.bundle_requests(), 1);
        let saved =
            pending(&fixture.app_data)?.ok_or_else(|| "missing preload journal".to_owned())?;
        assert!(saved.downloaded);
        assert_eq!(saved.target, "7.3.0");
        assert_eq!(saved.download_bytes, fixture.bundle_len);
        // A later check sees the staged bytes and still applies nothing.
        assert_eq!(
            fixture.check()?,
            PreloadReport::Available {
                current: "7.2.0".into(),
                released: "7.2.0".into(),
                target: "7.3.0".into(),
                download_bytes: fixture.bundle_len,
                staged_bytes: fixture.bundle_len,
            }
        );
        // Preload staging never blocks launching the game.
        assert!(
            super::super::update_windows::launch_guard(&fixture.app_data, &fixture.game)?.is_none()
        );
        fixture.clean()
    }

    #[test]
    fn a_paused_download_resumes_from_verified_staging() -> Result<(), String> {
        let mut fixture = fixture(None)?;
        let paused = UpdateControl::default();
        paused.pause();
        assert_eq!(fixture.download(&paused)?, PreloadReport::Paused);
        assert_eq!(fixture.bundle_requests(), 0);
        let saved =
            pending(&fixture.app_data)?.ok_or_else(|| "missing preload journal".to_owned())?;
        assert!(!saved.downloaded);
        assert_eq!(saved.download_bytes, fixture.bundle_len);

        // Stage the correct bundle by hand, then make the network copy fail:
        // the resume must reuse the verified staging instead of fetching.
        let job = PreloadJob::load(&task(&fixture.app_data))?
            .ok_or_else(|| "missing preload job".to_owned())?;
        let staged = job.bundles()?.join("bundle1");
        fs::write(&staged, &fixture.transfer.bundle).map_err(io_error)?;
        fixture.transfer.bundle = vec![0xFF; fixture.transfer.bundle.len()];
        assert!(matches!(
            fixture.download(&UpdateControl::default())?,
            PreloadReport::Downloaded { .. }
        ));
        assert_eq!(fixture.bundle_requests(), 0);
        fixture.assert_untouched()?;
        fixture.clean()
    }

    #[test]
    fn legacy_journal_without_download_bytes_still_loads() -> Result<(), String> {
        let fixture = fixture(None)?;
        let journal = journal_path(&fixture.app_data);
        let legacy = serde_json::json!({
            "id": "123",
            "directory": fixture.game,
            "from_tag": "7.2.0",
            "to_tag": "7.3.0",
            "phase": "downloading"
        });
        fs::write(
            &journal,
            serde_json::to_vec(&legacy).map_err(|e| e.to_string())?,
        )
        .map_err(io_error)?;
        assert_eq!(
            pending(&fixture.app_data)?,
            Some(PendingPreload {
                directory: fixture.game.clone(),
                current: "7.2.0".into(),
                target: "7.3.0".into(),
                downloaded: false,
                download_bytes: 0,
            })
        );
        fixture.clean()
    }

    #[test]
    fn install_reuses_staged_bundles_once_the_target_is_released() -> Result<(), String> {
        let mut fixture = fixture(None)?;
        assert!(matches!(
            fixture.download(&UpdateControl::default())?,
            PreloadReport::Downloaded { .. }
        ));
        // Before the release switches, installing is refused without writes.
        assert_eq!(
            fixture.install()?,
            PreloadReport::NotReleased {
                target: "7.3.0".into(),
                released: "7.2.0".into(),
            }
        );
        fixture.assert_untouched()?;

        fixture.set_release("7.3.0")?;
        let requests = fixture.bundle_requests();
        // A fresh download would now fail verification; the staged copy wins.
        fixture.transfer.bundle = vec![0xFF; fixture.transfer.bundle.len()];
        assert_eq!(
            fixture.install()?,
            PreloadReport::Applied {
                target: "7.3.0".into()
            }
        );
        assert_eq!(fixture.bundle_requests(), requests);
        assert_eq!(
            fs::read(fixture.game.join("YuanShen.exe")).map_err(io_error)?,
            NEW_EXE
        );
        assert_eq!(
            fs::read(fixture.game.join("new.bin")).map_err(io_error)?,
            NEW_DATA
        );
        assert!(!fixture.game.join("obsolete.bin").exists());
        let config = fs::read_to_string(fixture.game.join("config.ini")).map_err(io_error)?;
        assert!(config.contains("game_version=7.3.0"), "{config}");
        assert_eq!(pending(&fixture.app_data)?, None);
        fixture.clean()
    }

    #[test]
    fn expired_staging_is_reported_and_can_be_cleared() -> Result<(), String> {
        let mut fixture = fixture(None)?;
        assert!(matches!(
            fixture.download(&UpdateControl::default())?,
            PreloadReport::Downloaded { .. }
        ));
        fixture.set_patch_tag("7.4.0")?;
        assert_eq!(
            fixture.check()?,
            PreloadReport::Expired {
                target: "7.3.0".into(),
                released: "7.2.0".into(),
            }
        );
        assert_eq!(
            fixture.install()?,
            PreloadReport::Expired {
                target: "7.3.0".into(),
                released: "7.2.0".into(),
            }
        );
        fixture.assert_untouched()?;
        let job = PreloadJob::load(&task(&fixture.app_data))?
            .ok_or_else(|| "missing preload job".to_owned())?;
        let stage = job.stage()?;
        assert!(stage.exists());
        clear(&fixture.app_data, &fixture.game)?;
        assert!(!stage.exists());
        assert_eq!(pending(&fixture.app_data)?, None);
        fixture.clean()
    }

    #[test]
    fn insufficient_space_blocks_the_download_before_any_fetch() -> Result<(), String> {
        let fixture = fixture(Some(10_000_000_000_000))?;
        let outcome = fixture.download(&UpdateControl::default());
        let Err(error) = outcome else {
            return Err("oversized preload unexpectedly proceeded".into());
        };
        assert!(error.contains("空间不足"), "{error}");
        assert!(
            error.contains(&super::super::format_bytes(10_000_000_000_000)),
            "{error}"
        );
        assert_eq!(fixture.bundle_requests(), 0);
        fixture.assert_untouched()?;
        fixture.clean()
    }

    #[test]
    fn a_read_only_directory_reports_needs_elevation_before_any_fetch() -> Result<(), String> {
        let fixture = fixture(None)?;
        let report = fixture.download_with_access(&UpdateControl::default(), false, false)?;
        assert_eq!(
            report,
            PreloadReport::NeedsElevation {
                directory: crate::native_environment::normalize_directory(&fixture.game)?,
            }
        );
        assert_eq!(fixture.bundle_requests(), 0);
        assert_eq!(
            pending(&fixture.app_data)?,
            Some(PendingPreload {
                directory: crate::native_environment::normalize_directory(&fixture.game)?,
                current: String::new(),
                target: String::new(),
                downloaded: false,
                download_bytes: 0,
            })
        );
        fixture.assert_untouched()?;
        discard(&fixture.app_data)?;
        assert_eq!(pending(&fixture.app_data)?, None);
        fixture.assert_no_staging()?;
        let elevated = fixture.download_with_access(&UpdateControl::default(), false, true);
        let Err(error) = elevated else {
            return Err("an elevated read-only directory must still fail".into());
        };
        assert!(error.contains("仍无法写入游戏目录"), "{error}");
        assert_eq!(fixture.bundle_requests(), 0);
        fixture.clean()
    }

    #[test]
    fn only_a_needs_elevation_preload_can_be_discarded() -> Result<(), String> {
        let fixture = fixture(None)?;
        let paused = UpdateControl::default();
        paused.pause();
        assert_eq!(fixture.download(&paused)?, PreloadReport::Paused);
        let Err(error) = discard(&fixture.app_data) else {
            return Err("a started preload was discarded".into());
        };
        assert!(error.contains("预下载已经开始"), "{error}");
        assert!(pending(&fixture.app_data)?.is_some());
        fixture.clean()
    }

    #[test]
    fn preload_refuses_a_directory_owned_by_another_directory_task() -> Result<(), String> {
        for (journal, kind) in [
            ("game-update.json", "增量更新"),
            ("game-verify.json", "校验修复"),
        ] {
            let fixture = fixture(None)?;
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
            let outcome = fixture.download(&UpdateControl::default());
            let Err(error) = outcome else {
                return Err(format!("preload did not reject pending {journal}"));
            };
            assert!(error.contains(kind), "{error}");
            assert_eq!(fixture.bundle_requests(), 0);
            fixture.assert_untouched()?;
            fixture.clean()?;
        }
        Ok(())
    }

    #[test]
    fn preload_install_rolls_back_an_interrupted_update_apply() -> Result<(), String> {
        let mut fixture = fixture(None)?;
        assert!(matches!(
            fixture.download(&UpdateControl::default())?,
            PreloadReport::Downloaded { .. }
        ));
        fixture.set_release("7.3.0")?;
        let stage = fixture.root.join(".genshin-go-update-4242");
        let backups = stage.join("backups");
        fs::create_dir_all(&backups).map_err(io_error)?;
        let exe_backup = backups.join("file-0");
        let deleted_backup = backups.join("deleted-0");
        let config_backup = backups.join("config.ini");
        fs::write(&exe_backup, OLD_EXE).map_err(io_error)?;
        fs::write(&deleted_backup, OBSOLETE).map_err(io_error)?;
        fs::write(&config_backup, CONFIG_OLD).map_err(io_error)?;
        fs::write(fixture.game.join("YuanShen.exe"), b"half").map_err(io_error)?;
        fs::write(fixture.game.join("new.bin"), NEW_DATA).map_err(io_error)?;
        fs::remove_file(fixture.game.join("obsolete.bin")).map_err(io_error)?;
        let job = serde_json::json!({
            "id": "4242",
            "directory": fixture.game,
            "from_tag": "7.2.0",
            "to_tag": "7.3.0",
            "phase": "applying",
            "records": [
                {
                    "path": "YuanShen.exe",
                    "existed": true,
                    "backup": exe_backup.to_string_lossy(),
                    "target_md5": md5_hex(NEW_EXE),
                },
                {
                    "path": "new.bin",
                    "existed": false,
                    "backup": null,
                    "target_md5": md5_hex(NEW_DATA),
                },
                {
                    "path": "obsolete.bin",
                    "existed": true,
                    "backup": deleted_backup.to_string_lossy(),
                    "target_md5": "",
                }
            ],
            "config_backup": config_backup.to_string_lossy(),
        });
        fs::write(
            fixture.app_data.root().join("game-update.json"),
            serde_json::to_vec(&job).map_err(|error| error.to_string())?,
        )
        .map_err(io_error)?;

        let report = fixture.install()?;
        let PreloadReport::Failed { error, rollback } = report else {
            return Err(format!("interrupted apply did not roll back: {report:?}"));
        };
        assert!(error.contains("上次应用更新被中断"), "{error}");
        assert_eq!(rollback, RollbackReport::RolledBack);
        fixture.assert_untouched()?;
        fixture.clean()
    }
}
