//! Windows executor for game-file verification and repair.
//!
//! Scanning is read-only: it checks every manifest file's size and MD5
//! against a checksum-verified Sophon manifest and may run while the game is
//! open. Repair re-downloads only the selected problem files through the
//! full-install chunk transfer into staging beside the game directory, waits
//! for the game to exit, then backs up, rewrites, and fully rechecks under
//! the shared directory lock; any failure rolls back to the pre-repair state
//! and is never reported as complete.

use super::{
    update::{ApplyRecord, RollbackReport},
    update_windows::{
        DIRECTORY_LOCK, backup_existing, file_md5, local_tag, open_transfer, rollback_records,
    },
    verify::{
        ExpectedFile, Issue, ObservedFile, RepairReport, ScanReport, VerifyControl,
        VerifyJournalPhase, VerifyRecovery, VerifyReport, VerifyStage, classify, recovery,
        repair_conclusion, repair_needed_space,
    },
    windows::{
        AssetTransfer, available_bytes, create_subdirectories, ensure_capacity, ensure_directory,
        io_error, load_manifest, optional, regular_file, sophon,
    },
};
use crate::{
    local_db::{AppDataDir, atomic_write},
    native_environment::validate_installation,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const JOURNAL: &str = "game-verify.json";

/// Persisted repair task, enough to resume downloads or roll back after a restart.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct RepairJob {
    id: String,
    directory: PathBuf,
    target: String,
    phase: VerifyJournalPhase,
    #[serde(default)]
    selection: Vec<ExpectedFile>,
    #[serde(default)]
    records: Vec<ApplyRecord>,
}

impl RepairJob {
    fn load(path: &Path) -> Result<Option<Self>, String> {
        let Some(bytes) = optional(fs::read(path))? else {
            return Ok(None);
        };
        let job: Self = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        if !job.directory.is_absolute()
            || job.id.is_empty()
            || !job.id.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err("本机修复任务记录无效".into());
        }
        Ok(Some(job))
    }

    fn save(&self, path: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|error| error.to_string())?;
        atomic_write(path, &bytes)
    }

    fn new(directory: &Path, selection: Vec<ExpectedFile>) -> Self {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or_else(|_| "0".to_owned(), |span| span.as_nanos().to_string());
        Self {
            id,
            directory: directory.to_path_buf(),
            target: String::new(),
            phase: VerifyJournalPhase::Downloading,
            selection,
            records: Vec::new(),
        }
    }

    /// Staging and backups live beside the game directory on the same volume,
    /// so publishing uses atomic renames and backups can be hard links.
    fn stage(&self) -> Result<PathBuf, String> {
        self.directory
            .parent()
            .map(|parent| parent.join(format!(".genshin-go-verify-{}", self.id)))
            .ok_or_else(|| "游戏目录缺少上一级目录".into())
    }
}

fn journal_path(app_data: &AppDataDir) -> PathBuf {
    app_data.root().join(JOURNAL)
}

/// Reads the destination of an unfinished repair task, if present.
pub(crate) fn pending(app_data: &AppDataDir) -> Result<Option<PathBuf>, String> {
    Ok(RepairJob::load(&journal_path(app_data))?.map(|job| job.directory))
}

/// Whether a repair is rewriting `directory` files right now.
pub(crate) fn blocks_launch(app_data: &AppDataDir, directory: &Path) -> Result<bool, String> {
    Ok(
        RepairJob::load(&journal_path(app_data))?.is_some_and(|job| {
            job.directory == directory && super::verify::journal_blocks_launch(job.phase)
        }),
    )
}

fn cleanup(job: &RepairJob, journal: &Path) {
    if let Ok(stage) = job.stage() {
        let _ = fs::remove_dir_all(stage);
    }
    let _ = fs::remove_file(journal);
    let _ = fs::remove_file(job.directory.join(DIRECTORY_LOCK));
}

/// Fetches the latest build and its checksum-verified manifests.
async fn load_build(
    transfer: &dyn sophon::Transfer,
    cache_dir: &Path,
) -> Result<(sophon::Build, Vec<sophon::Manifest>), String> {
    let build = sophon::latest(transfer).await?;
    ensure_directory(cache_dir)?;
    let mut manifests = Vec::new();
    for category in &build.manifests {
        let cache = cache_dir.join(format!("{}.pb.zst", category.matching_field));
        manifests.push(load_manifest(transfer, category, &cache).await?);
    }
    Ok((build, manifests))
}

/// Validates every manifest asset and collects the non-directory files.
fn expected_files(
    build: &sophon::Build,
    manifests: &mut [sophon::Manifest],
) -> Result<Vec<ExpectedFile>, String> {
    if build.manifests.len() != manifests.len() {
        return Err("官方清单数量不一致".into());
    }
    let mut seen = BTreeMap::<String, bool>::new();
    let mut expected = Vec::new();
    for (category, manifest) in build.manifests.iter().zip(manifests.iter_mut()) {
        for asset in &mut manifest.assets {
            super::paths::validate(&asset.path)?;
            asset.validate_chunks()?;
            let key = super::update::folded_path(&asset.path);
            if let Some(previous) = seen.insert(key, asset.directory)
                && !(previous && asset.directory)
            {
                return Err(format!("官方清单含有重复路径：{}", asset.path));
            }
            if !asset.directory {
                expected.push(ExpectedFile {
                    category: category.matching_field.clone(),
                    path: asset.path.clone(),
                    size: asset.size,
                    md5: asset.md5.clone(),
                });
            }
        }
    }
    Ok(expected)
}

enum ScanOutcome {
    Done(ScanReport),
    Paused,
    Cancelled,
}

/// Read-only scan of `expected` files under `directory`.
///
/// A file is hashed only when its size already matches, and pause/cancel
/// requests stop the scan at the next file boundary.
fn scan_files(
    directory: &Path,
    expected: &[ExpectedFile],
    target: &str,
    control: &VerifyControl,
) -> Result<ScanOutcome, String> {
    let total = expected.len();
    let mut issues = Vec::new();
    for (index, file) in expected.iter().enumerate() {
        if control.is_cancelled() {
            return Ok(ScanOutcome::Cancelled);
        }
        if control.is_paused() {
            return Ok(ScanOutcome::Paused);
        }
        let path = directory.join(&file.path);
        let observed = match regular_file(&path)? {
            None => None,
            Some(metadata) if metadata.len() != file.size => Some(ObservedFile {
                size: metadata.len(),
                md5: String::new(),
            }),
            Some(metadata) => Some(ObservedFile {
                size: metadata.len(),
                md5: file_md5(&path)?,
            }),
        };
        if let Some(kind) = classify(file, observed.as_ref()) {
            issues.push(Issue {
                file: file.clone(),
                kind,
            });
        }
        control.report_scan(index + 1, total);
    }
    Ok(ScanOutcome::Done(ScanReport::build(target, total, issues)))
}

enum LoadedBuild {
    Ready(sophon::Build, Vec<sophon::Manifest>),
    Mismatch { current: String, target: String },
}

/// Runs one read-only verification scan of `directory`.
///
/// The scan only judges the installation when its recorded version equals
/// the manifest version; otherwise it reports the mismatch instead of
/// classifying a whole older installation as damaged.
pub(crate) fn verify(
    app_data: &AppDataDir,
    directory: &Path,
    control: &VerifyControl,
    runtime: &tokio::runtime::Handle,
    transfer: Option<&dyn sophon::Transfer>,
) -> Result<VerifyReport, String> {
    let directory = validate_installation(directory)?;
    let current = local_tag(&directory)?;
    fs::create_dir_all(app_data.root()).map_err(io_error)?;
    let cache_dir = app_data.root().join("verify-cache");
    control.set_stage(VerifyStage::Scanning);
    let mut owned = None;
    let loaded = runtime.block_on(async {
        let transfer = open_transfer(transfer, &mut owned)?;
        let (build, manifests) = load_build(transfer, &cache_dir).await?;
        if build.tag != current {
            return Ok::<LoadedBuild, String>(LoadedBuild::Mismatch {
                current: current.clone(),
                target: build.tag.clone(),
            });
        }
        Ok(LoadedBuild::Ready(build, manifests))
    })?;
    let (build, mut manifests) = match loaded {
        LoadedBuild::Ready(build, manifests) => (build, manifests),
        LoadedBuild::Mismatch { current, target } => {
            return Ok(VerifyReport::VersionMismatch { current, target });
        }
    };
    let target = build.tag.clone();
    let expected = expected_files(&build, &mut manifests)?;
    Ok(match scan_files(&directory, &expected, &target, control)? {
        ScanOutcome::Done(report) => VerifyReport::Scanned(report),
        ScanOutcome::Paused => VerifyReport::Paused,
        ScanOutcome::Cancelled => VerifyReport::Cancelled,
    })
}

async fn download_repairs(
    transfer: Option<&dyn sophon::Transfer>,
    build: &sophon::Build,
    manifests: &[sophon::Manifest],
    lookup: &BTreeMap<String, (usize, usize)>,
    selection: &[ExpectedFile],
    stage: &Path,
    control: &VerifyControl,
) -> Result<bool, String> {
    let mut owned = None;
    let transfer = open_transfer(transfer, &mut owned)?;
    let total = selection
        .iter()
        .try_fold(0_u64, |sum, file| sum.checked_add(file.size))
        .ok_or("修复文件总大小溢出")?;
    let install_control = control.install_control();
    let repaired_dir = stage.join("repaired");
    let mut written = 0_u64;
    control.report_repair(written, total);
    for (index, file) in selection.iter().enumerate() {
        if control.is_paused() || control.is_cancelled() {
            return Ok(false);
        }
        let staged = repaired_dir.join(format!("file-{index}"));
        if let Some(metadata) = regular_file(&staged)?
            && metadata.len() == file.size
            && file_md5(&staged)?.eq_ignore_ascii_case(&file.md5)
        {
            written = written.saturating_add(file.size);
            control.report_repair(written, total);
            continue;
        }
        if optional(fs::symlink_metadata(&staged))?.is_some() {
            fs::remove_file(&staged).map_err(io_error)?;
        }
        let folded = super::update::folded_path(&file.path);
        let &(category_index, asset_index) = lookup
            .get(&folded)
            .ok_or_else(|| format!("修复文件不在官方清单中：{}", file.path))?;
        let asset_transfer = AssetTransfer {
            transfer,
            category: &build.manifests[category_index],
            control: &install_control,
            total,
        };
        let asset = &manifests[category_index].assets[asset_index];
        if !asset_transfer
            .file(stage, asset, &staged, &mut written)
            .await?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

fn records_match(directory: &Path, records: &[ApplyRecord]) -> bool {
    records.iter().all(|record| {
        record.target_md5.is_empty() || {
            let path = directory.join(&record.path);
            regular_file(&path).is_ok_and(|metadata| metadata.is_some())
                && file_md5(&path).is_ok_and(|md5| md5.eq_ignore_ascii_case(&record.target_md5))
        }
    })
}

fn rollback_report(job: &RepairJob, journal: &Path, error: String) -> RepairReport {
    match rollback_records(&job.records, &job.directory) {
        Ok(()) => {
            cleanup(job, journal);
            RepairReport::Failed {
                error,
                rollback: RollbackReport::RolledBack,
            }
        }
        Err(rollback_error) => RepairReport::Failed {
            error,
            rollback: RollbackReport::ManualRepair(format!(
                "回退未完全成功：{rollback_error}。备份保存在 {}，请手动修复或重新校验",
                job.stage().map_or_else(
                    |_| "修复暂存目录".into(),
                    |stage| stage.display().to_string()
                )
            )),
        },
    }
}

fn recovered_report(job: &RepairJob, journal: &Path) -> RepairReport {
    let recheck = ScanReport::build(&job.target, job.selection.len(), Vec::new());
    cleanup(job, journal);
    RepairReport::Repaired {
        target: job.target.clone(),
        repaired: job.selection.len(),
        recheck,
    }
}

/// Runs one repair task: stage replacements, wait for the game to exit,
/// back up and rewrite only the selected files, then fully recheck.
#[expect(
    clippy::too_many_lines,
    reason = "one task spans recovery, staging, waiting, applying, rechecking, and rollback"
)]
pub(crate) fn repair(
    app_data: &AppDataDir,
    directory: &Path,
    files: &[ExpectedFile],
    control: &VerifyControl,
    runtime: &tokio::runtime::Handle,
    transfer: Option<&dyn sophon::Transfer>,
    game_running: &dyn Fn() -> Result<bool, String>,
) -> Result<RepairReport, String> {
    let journal = journal_path(app_data);
    fs::create_dir_all(app_data.root()).map_err(io_error)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(journal.with_extension("lock"))
        .map_err(io_error)?;
    lock.try_lock()
        .map_err(|error| format!("无法锁定本机修复任务，请在另一启动器停止修复后重试：{error}"))?;

    if let Some(update_directory) = super::update_windows::pending(app_data)?
        && update_directory.as_path() == directory
    {
        return Err("游戏目录正在增量更新，请等待更新完成后再修复".into());
    }

    let mut job = match RepairJob::load(&journal)? {
        Some(existing) if existing.directory != directory => {
            return Err("已有未完成的其他游戏修复，请先继续该任务".into());
        }
        Some(existing) => match recovery(existing.phase) {
            VerifyRecovery::RollBack => {
                return Ok(rollback_report(
                    &existing,
                    &journal,
                    "上次修复被中断，已回退到修复前状态".into(),
                ));
            }
            VerifyRecovery::Verify => {
                if records_match(&existing.directory, &existing.records) {
                    return Ok(recovered_report(&existing, &journal));
                }
                return Ok(rollback_report(
                    &existing,
                    &journal,
                    "上次修复未能通过完成校验，已回退到修复前状态".into(),
                ));
            }
            VerifyRecovery::CleanUp => return Ok(recovered_report(&existing, &journal)),
            VerifyRecovery::Resume => existing,
        },
        None => {
            let validated = validate_installation(directory)?;
            if files.is_empty() {
                let target = local_tag(&validated)?;
                return Ok(RepairReport::NothingToRepair { target });
            }
            let job = RepairJob::new(directory, files.to_vec());
            job.save(&journal)?;
            job
        }
    };

    let directory = validate_installation(&job.directory)?;
    let current = local_tag(&directory)?;
    let stage = job.stage()?;
    ensure_directory(&stage)?;
    ensure_directory(&stage.join("repaired"))?;
    ensure_directory(&stage.join("backups"))?;

    let mut owned = None;
    let (build, mut manifests) = runtime.block_on(async {
        let transfer = open_transfer(transfer, &mut owned)?;
        load_build(transfer, &stage).await
    })?;
    if build.tag != current {
        cleanup(&job, &journal);
        return Err(format!(
            "当前安装版本 {current} 与官方最新版本 {} 不一致，请先更新后再修复",
            build.tag
        ));
    }
    if job.target.is_empty() {
        job.target.clone_from(&build.tag);
        job.save(&journal)?;
    } else if job.target != build.tag {
        cleanup(&job, &journal);
        return Err("游戏版本已变化，请重新校验后再修复".into());
    }

    let expected = expected_files(&build, &mut manifests)?;
    let manifest_files: BTreeMap<String, &ExpectedFile> = expected
        .iter()
        .map(|file| (super::update::folded_path(&file.path), file))
        .collect();
    for selected in &job.selection {
        let valid = manifest_files
            .get(&super::update::folded_path(&selected.path))
            .is_some_and(|official| {
                official.category == selected.category
                    && official.path == selected.path
                    && official.size == selected.size
                    && official.md5.eq_ignore_ascii_case(&selected.md5)
            });
        if !valid {
            cleanup(&job, &journal);
            return Err("修复清单与官方最新清单不一致，请重新校验".into());
        }
    }
    let download_bytes = job
        .selection
        .iter()
        .try_fold(0_u64, |sum, file| sum.checked_add(file.size))
        .ok_or("修复文件总大小溢出")?;
    ensure_capacity(
        repair_needed_space(download_bytes),
        available_bytes(&directory)?,
        &directory,
    )?;

    let mut lookup = BTreeMap::<String, (usize, usize)>::new();
    for (category_index, manifest) in manifests.iter().enumerate() {
        for (asset_index, asset) in manifest.assets.iter().enumerate() {
            if !asset.directory {
                lookup.insert(
                    super::update::folded_path(&asset.path),
                    (category_index, asset_index),
                );
            }
        }
    }

    control.set_stage(VerifyStage::Downloading);
    let downloaded = runtime.block_on(download_repairs(
        transfer,
        &build,
        &manifests,
        &lookup,
        &job.selection,
        &stage,
        control,
    ))?;
    if !downloaded {
        return Ok(if control.is_cancelled() {
            RepairReport::Cancelled
        } else {
            RepairReport::Paused
        });
    }

    if game_running()? {
        job.phase = VerifyJournalPhase::WaitingForExit;
        job.save(&journal)?;
        control.set_stage(VerifyStage::WaitingForExit);
        while game_running()? {
            if control.is_paused() || control.is_cancelled() {
                return Ok(RepairReport::WaitingForExit);
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    let directory_lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(directory.join(DIRECTORY_LOCK))
        .map_err(io_error)?;
    directory_lock
        .try_lock()
        .map_err(|error| format!("游戏目录正在被其他任务使用：{error}"))?;
    if game_running()? {
        job.phase = VerifyJournalPhase::WaitingForExit;
        job.save(&journal)?;
        return Ok(RepairReport::WaitingForExit);
    }

    control.set_stage(VerifyStage::Applying);
    job.phase = VerifyJournalPhase::Applying;
    let backup_dir = stage.join("backups");
    let mut records = Vec::new();
    for (index, file) in job.selection.iter().enumerate() {
        let target = directory.join(&file.path);
        let parent = target.parent().ok_or("官方文件缺少父目录")?;
        create_subdirectories(&directory, parent)?;
        let backup = backup_existing(&target, &backup_dir.join(format!("file-{index}")))?;
        records.push(ApplyRecord {
            path: file.path.clone(),
            existed: backup.is_some(),
            backup,
            target_md5: file.md5.clone(),
        });
    }
    job.records.clone_from(&records);
    // The complete plan is on disk before the first game file changes.
    job.save(&journal)?;

    let mut apply_error: Option<String> = None;
    for (index, file) in job.selection.iter().enumerate() {
        let staged = stage.join("repaired").join(format!("file-{index}"));
        let target = directory.join(&file.path);
        if let Err(error) = fs::rename(&staged, &target).map_err(io_error) {
            apply_error = Some(format!("写入 {} 失败：{error}", file.path));
            break;
        }
        if control.is_cancelled() {
            apply_error = Some("修复已取消，已停止写入".into());
            break;
        }
        if control.is_paused() {
            apply_error = Some("修复已暂停，已停止写入".into());
            break;
        }
    }

    if let Some(error) = apply_error {
        if records.is_empty() {
            job.records.clone_from(&records);
        }
        return Ok(rollback_report(&job, &journal, error));
    }

    control.set_stage(VerifyStage::Verifying);
    job.phase = VerifyJournalPhase::Verifying;
    job.save(&journal)?;
    let recheck = match scan_files(
        &directory,
        &expected,
        &job.target,
        &VerifyControl::default(),
    )? {
        ScanOutcome::Done(report) => report,
        ScanOutcome::Paused | ScanOutcome::Cancelled => {
            return Ok(rollback_report(
                &job,
                &journal,
                "修复后重新校验被中断，已回退到修复前状态".into(),
            ));
        }
    };
    match repair_conclusion(&recheck) {
        super::verify::RepairConclusion::Passed => {
            job.phase = VerifyJournalPhase::Complete;
            job.save(&journal)?;
            cleanup(&job, &journal);
            Ok(RepairReport::Repaired {
                target: job.target.clone(),
                repaired: job.selection.len(),
                recheck,
            })
        }
        super::verify::RepairConclusion::StillFailing { .. } => Ok(rollback_report(
            &job,
            &journal,
            format!("修复后重新校验仍未通过：{}", recheck.summary()),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message as _;
    use reqwest::Url;
    use std::{
        collections::BTreeSet,
        future::Future,
        pin::Pin,
        sync::atomic::{AtomicUsize, Ordering},
    };

    const GOOD_EXE: &[u8] = b"good-exe-content";
    const GOOD_DATA: &[u8] = b"good-data-content!";
    const BAD_DATA: &[u8] = b"bad!-data-content?";
    const LONG: &[u8] = b"expected-long-content";
    const MISSING: &[u8] = b"missing-file-content";
    const VOICE: &[u8] = b"voice-content";
    const CONFIG: &str =
        "[General]\nchannel=1\nsub_channel=1\ngame_biz=hk4e_cn\ngame_version=7.2.0\n";

    fn md5_hex(bytes: &[u8]) -> String {
        format!("{:x}", md5::compute(bytes))
    }

    fn asset(
        path: &str,
        content: &[u8],
        chunk_id: &str,
    ) -> Result<(sophon::Asset, Vec<u8>), String> {
        let compressed = zstd::stream::encode_all(content, 1).map_err(|error| error.to_string())?;
        let size = content.len() as u64;
        Ok((
            sophon::Asset {
                path: path.into(),
                chunks: vec![sophon::Chunk {
                    id: chunk_id.into(),
                    md5: md5_hex(content),
                    offset: 0,
                    compressed_size: compressed.len() as u64,
                    size,
                }],
                directory: false,
                size,
                md5: md5_hex(content),
            },
            compressed,
        ))
    }

    #[derive(Clone)]
    struct FixtureTransfer {
        branches: Vec<u8>,
        build: Vec<u8>,
        manifests: BTreeMap<String, Vec<u8>>,
        chunks: BTreeMap<String, Vec<u8>>,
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
            } else if let Some(bytes) = self
                .manifests
                .iter()
                .find(|(id, _)| path.ends_with(id.as_str()))
                .map(|(_, bytes)| bytes.clone())
            {
                Ok(bytes)
            } else if let Some(bytes) = self
                .chunks
                .iter()
                .find(|(id, _)| path.ends_with(id.as_str()))
                .map(|(_, bytes)| bytes.clone())
            {
                Ok(bytes)
            } else {
                Err(format!("unexpected fixture URL: {path}"))
            };
            Box::pin(async move { result })
        }
    }

    struct Fixture {
        root: PathBuf,
        game: PathBuf,
        app_data: AppDataDir,
        runtime: tokio::runtime::Runtime,
        transfer: FixtureTransfer,
    }

    impl Fixture {
        fn clean(self) -> Result<(), String> {
            fs::remove_dir_all(&self.root).map_err(io_error)
        }

        fn scan(&self, control: &VerifyControl) -> Result<VerifyReport, String> {
            verify(
                &self.app_data,
                &self.game,
                control,
                self.runtime.handle(),
                Some(&self.transfer),
            )
        }

        fn run_repair(
            &self,
            files: &[ExpectedFile],
            control: &VerifyControl,
            running: &dyn Fn() -> Result<bool, String>,
        ) -> Result<RepairReport, String> {
            repair(
                &self.app_data,
                &self.game,
                files,
                control,
                self.runtime.handle(),
                Some(&self.transfer),
                running,
            )
        }

        fn scanned_issues(&self) -> Result<(ScanReport, Vec<ExpectedFile>), String> {
            match self.scan(&VerifyControl::default())? {
                VerifyReport::Scanned(report) => {
                    let plan = super::super::verify::repair_plan(
                        &report,
                        &super::super::verify::all_issue_paths(&report),
                    )?;
                    Ok((report, plan.files))
                }
                other => Err(format!("unexpected scan outcome: {other:?}")),
            }
        }
    }

    fn manifest_json(id: &str, manifest_bytes: &[u8], compressed: &[u8]) -> serde_json::Value {
        let source = serde_json::json!({
            "url_prefix": "https://autopatchcn.yuanshen.com/client_app/sophon/",
            "url_suffix": "",
            "compression": 1,
            "encryption": 0
        });
        let mut manifest_source = source.clone();
        manifest_source["url_prefix"] = serde_json::json!(
            "https://autopatchcn.yuanshen.com/client_app/sophon/manifests/fixture"
        );
        let mut chunk_source = source;
        chunk_source["url_prefix"] =
            serde_json::json!("https://autopatchcn.yuanshen.com/client_app/sophon/chunks/fixture");
        serde_json::json!({
            "matching_field": if id == "game_manifest" { "game" } else { "zh-cn" },
            "manifest": {
                "id": id,
                "checksum": md5_hex(manifest_bytes),
                "compressed_size": compressed.len().to_string(),
                "uncompressed_size": manifest_bytes.len().to_string()
            },
            "manifest_download": manifest_source,
            "chunk_download": chunk_source
        })
    }

    fn fixture() -> Result<Fixture, String> {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let root = std::env::temp_dir().join(format!("genshin-go-verify-test-{seed}"));
        fs::create_dir(&root).map_err(io_error)?;
        let game = root.join("Genshin Impact Game");
        fs::create_dir_all(game.join("YuanShen_Data/Chinese")).map_err(io_error)?;
        fs::write(game.join("config.ini"), CONFIG).map_err(io_error)?;
        fs::write(game.join("YuanShen.exe"), GOOD_EXE).map_err(io_error)?;
        fs::write(game.join("data.bin"), BAD_DATA).map_err(io_error)?;
        fs::write(game.join("short.bin"), b"short").map_err(io_error)?;
        fs::write(game.join("extra.txt"), b"user-file").map_err(io_error)?;
        fs::write(game.join("YuanShen_Data/Chinese/voice.bank"), VOICE).map_err(io_error)?;

        let (exe, c0) = asset("YuanShen.exe", GOOD_EXE, "chunk0")?;
        let (data, c1) = asset("data.bin", GOOD_DATA, "chunk1")?;
        let (short, c2) = asset("short.bin", LONG, "chunk2")?;
        let (missing, c3) = asset("missing.bin", MISSING, "chunk3")?;
        let (voice, c4) = asset("YuanShen_Data/Chinese/voice.bank", VOICE, "chunk4")?;
        let directory = sophon::Asset {
            path: "YuanShen_Data".into(),
            chunks: Vec::new(),
            directory: true,
            size: 0,
            md5: String::new(),
        };
        let game_manifest = sophon::Manifest {
            assets: vec![exe, data, short, missing, directory],
        }
        .encode_to_vec();
        let voice_manifest = sophon::Manifest {
            assets: vec![voice],
        }
        .encode_to_vec();
        let game_compressed =
            zstd::stream::encode_all(game_manifest.as_slice(), 1).map_err(io_error)?;
        let voice_compressed =
            zstd::stream::encode_all(voice_manifest.as_slice(), 1).map_err(io_error)?;

        let branches = serde_json::to_vec(&serde_json::json!({
            "retcode": 0, "message": "OK",
            "data": {"game_branches": [{
                "game": {"id": "1Z8W5NHUQb", "biz": "hk4e_cn"},
                "main": {"branch": "main", "package_id": "package", "password": "password", "tag": "7.2.0"}
            }]}
        }))
        .map_err(|error| error.to_string())?;
        let build = serde_json::to_vec(&serde_json::json!({
            "retcode": 0, "message": "OK",
            "data": {"tag": "7.2.0", "build_id": "build", "manifests": [
                manifest_json("game_manifest", &game_manifest, &game_compressed),
                manifest_json("voice_manifest", &voice_manifest, &voice_compressed)
            ]}
        }))
        .map_err(|error| error.to_string())?;
        let app_data = AppDataDir::new(root.join("profile"))?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Fixture {
            root,
            game,
            app_data,
            runtime,
            transfer: FixtureTransfer {
                branches,
                build,
                manifests: BTreeMap::from([
                    ("game_manifest".into(), game_compressed),
                    ("voice_manifest".into(), voice_compressed),
                ]),
                chunks: BTreeMap::from([
                    ("chunk0".into(), c0),
                    ("chunk1".into(), c1),
                    ("chunk2".into(), c2),
                    ("chunk3".into(), c3),
                    ("chunk4".into(), c4),
                ]),
            },
        })
    }

    #[test]
    fn scan_reports_missing_size_and_hash_issues_without_writing() -> Result<(), String> {
        let fixture = fixture()?;
        let VerifyReport::Scanned(report) = fixture.scan(&VerifyControl::default())? else {
            return Err("scan did not complete".into());
        };
        assert_eq!(report.total, 5);
        assert_eq!(report.missing_count(), 1);
        assert_eq!(report.size_mismatch_count(), 1);
        assert_eq!(report.hash_mismatch_count(), 1);
        assert_eq!(report.ok_count(), 2);
        let paths: BTreeSet<&str> = report.issues.iter().map(|i| i.file.path.as_str()).collect();
        assert_eq!(
            paths,
            BTreeSet::from(["data.bin", "missing.bin", "short.bin"])
        );
        // Scanning is read-only: the damaged files are untouched.
        assert_eq!(
            fs::read(fixture.game.join("data.bin")).map_err(io_error)?,
            BAD_DATA
        );
        assert!(!fixture.game.join("missing.bin").exists());
        fixture.clean()
    }

    #[test]
    fn scan_reports_a_version_mismatch_instead_of_mass_damage() -> Result<(), String> {
        let fixture = fixture()?;
        fs::write(
            fixture.game.join("config.ini"),
            CONFIG.replace("7.2.0", "7.1.0"),
        )
        .map_err(io_error)?;
        assert_eq!(
            fixture.scan(&VerifyControl::default())?,
            VerifyReport::VersionMismatch {
                current: "7.1.0".into(),
                target: "7.2.0".into()
            }
        );
        fixture.clean()
    }

    #[test]
    fn scan_stops_at_pause_and_cancel_boundaries() -> Result<(), String> {
        let fixture = fixture()?;
        let paused = VerifyControl::default();
        paused.pause();
        assert_eq!(fixture.scan(&paused)?, VerifyReport::Paused);
        let cancelled = VerifyControl::default();
        cancelled.cancel();
        assert_eq!(fixture.scan(&cancelled)?, VerifyReport::Cancelled);
        fixture.clean()
    }

    #[test]
    fn repair_restores_only_problem_files_and_rechecks_clean() -> Result<(), String> {
        let fixture = fixture()?;
        let (_, files) = fixture.scanned_issues()?;
        let report = fixture.run_repair(&files, &VerifyControl::default(), &|| Ok(false))?;
        let RepairReport::Repaired {
            target,
            repaired,
            recheck,
        } = report
        else {
            return Err(format!("repair did not complete: {report:?}"));
        };
        assert_eq!(target, "7.2.0");
        assert_eq!(repaired, 3);
        assert!(recheck.is_clean());
        assert_eq!(recheck.total, 5);
        assert_eq!(
            fs::read(fixture.game.join("data.bin")).map_err(io_error)?,
            GOOD_DATA
        );
        assert_eq!(
            fs::read(fixture.game.join("short.bin")).map_err(io_error)?,
            LONG
        );
        assert_eq!(
            fs::read(fixture.game.join("missing.bin")).map_err(io_error)?,
            MISSING
        );
        assert_eq!(
            fs::read(fixture.game.join("YuanShen.exe")).map_err(io_error)?,
            GOOD_EXE
        );
        assert_eq!(
            fs::read(fixture.game.join("extra.txt")).map_err(io_error)?,
            b"user-file"
        );
        assert_eq!(
            fs::read_to_string(fixture.game.join("config.ini")).map_err(io_error)?,
            CONFIG
        );
        assert_eq!(pending(&fixture.app_data)?, None);
        let leftovers: Vec<_> = fs::read_dir(&fixture.root)
            .map_err(io_error)?
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".genshin-go-verify-")
            })
            .collect();
        assert!(leftovers.is_empty(), "staging directories left behind");
        fixture.clean()
    }

    #[test]
    fn repair_waits_for_exit_without_writing_then_applies() -> Result<(), String> {
        let fixture = fixture()?;
        let (_, files) = fixture.scanned_issues()?;
        let control = VerifyControl::default();
        let checks = AtomicUsize::new(0);
        let waiting_control = control.clone();
        let running = move || {
            if checks.fetch_add(1, Ordering::SeqCst) >= 1 {
                waiting_control.pause();
            }
            Ok(true)
        };
        let report = fixture.run_repair(&files, &control, &running)?;
        assert_eq!(report, RepairReport::WaitingForExit);
        assert_eq!(
            fs::read(fixture.game.join("data.bin")).map_err(io_error)?,
            BAD_DATA
        );
        assert!(!fixture.game.join("missing.bin").exists());
        assert_eq!(pending(&fixture.app_data)?, Some(fixture.game.clone()));

        let report = fixture.run_repair(&files, &VerifyControl::default(), &|| Ok(false))?;
        assert!(
            matches!(report, RepairReport::Repaired { .. }),
            "{report:?}"
        );
        assert_eq!(
            fs::read(fixture.game.join("data.bin")).map_err(io_error)?,
            GOOD_DATA
        );
        fixture.clean()
    }

    #[test]
    fn a_corrupt_replacement_chunk_fails_before_any_game_file_changes() -> Result<(), String> {
        let mut fixture = fixture()?;
        let chunk = fixture
            .transfer
            .chunks
            .get_mut("chunk2")
            .ok_or("missing chunk2")?;
        if let Some(first) = chunk.first_mut() {
            *first ^= 0xff;
        }
        let (_, files) = fixture.scanned_issues()?;
        let outcome = fixture.run_repair(&files, &VerifyControl::default(), &|| Ok(false));
        let Err(error) = outcome else {
            return Err("corrupt chunk unexpectedly repaired".into());
        };
        assert!(error.contains("chunk2"), "{error}");
        assert_eq!(
            fs::read(fixture.game.join("data.bin")).map_err(io_error)?,
            BAD_DATA
        );
        assert!(!fixture.game.join("missing.bin").exists());
        assert_eq!(pending(&fixture.app_data)?, Some(fixture.game.clone()));
        fixture.clean()
    }

    #[test]
    fn an_interrupted_apply_rolls_back_on_the_next_run() -> Result<(), String> {
        let fixture = fixture()?;
        let stage = fixture.root.join(".genshin-go-verify-4242");
        let backups = stage.join("backups");
        fs::create_dir_all(&backups).map_err(io_error)?;
        let data_backup = backups.join("file-0");
        fs::write(&data_backup, BAD_DATA).map_err(io_error)?;
        // Simulate a half-applied repair: both targets already replaced.
        fs::write(fixture.game.join("data.bin"), GOOD_DATA).map_err(io_error)?;
        fs::write(fixture.game.join("missing.bin"), MISSING).map_err(io_error)?;
        let job = RepairJob {
            id: "4242".into(),
            directory: fixture.game.clone(),
            target: "7.2.0".into(),
            phase: VerifyJournalPhase::Applying,
            selection: vec![
                ExpectedFile {
                    category: "game".into(),
                    path: "data.bin".into(),
                    size: GOOD_DATA.len() as u64,
                    md5: md5_hex(GOOD_DATA),
                },
                ExpectedFile {
                    category: "game".into(),
                    path: "missing.bin".into(),
                    size: MISSING.len() as u64,
                    md5: md5_hex(MISSING),
                },
            ],
            records: vec![
                ApplyRecord {
                    path: "data.bin".into(),
                    existed: true,
                    backup: Some(data_backup.to_string_lossy().into_owned()),
                    target_md5: md5_hex(GOOD_DATA),
                },
                ApplyRecord {
                    path: "missing.bin".into(),
                    existed: false,
                    backup: None,
                    target_md5: md5_hex(MISSING),
                },
            ],
        };
        job.save(&journal_path(&fixture.app_data))?;
        let report = fixture.run_repair(&[], &VerifyControl::default(), &|| Ok(false))?;
        assert_eq!(
            report,
            RepairReport::Failed {
                error: "上次修复被中断，已回退到修复前状态".into(),
                rollback: RollbackReport::RolledBack,
            }
        );
        assert_eq!(
            fs::read(fixture.game.join("data.bin")).map_err(io_error)?,
            BAD_DATA
        );
        assert!(!fixture.game.join("missing.bin").exists());
        assert_eq!(pending(&fixture.app_data)?, None);
        fixture.clean()
    }

    #[test]
    fn launch_is_blocked_only_while_repair_writes_files() -> Result<(), String> {
        let fixture = fixture()?;
        assert!(!blocks_launch(&fixture.app_data, &fixture.game)?);
        let mut job = RepairJob::new(&fixture.game, Vec::new());
        job.phase = VerifyJournalPhase::Applying;
        job.save(&journal_path(&fixture.app_data))?;
        assert!(blocks_launch(&fixture.app_data, &fixture.game)?);
        let blocked = super::super::update_windows::launch_guard(&fixture.app_data, &fixture.game)
            .map(|_| "launched".to_owned());
        assert_eq!(
            blocked,
            Err(super::super::verify::REPAIR_BLOCKS_LAUNCH.to_owned())
        );
        job.phase = VerifyJournalPhase::Downloading;
        job.save(&journal_path(&fixture.app_data))?;
        assert!(!blocks_launch(&fixture.app_data, &fixture.game)?);
        assert!(
            super::super::update_windows::launch_guard(&fixture.app_data, &fixture.game)?.is_none()
        );
        fixture.clean()
    }

    #[test]
    fn repair_rejects_a_selection_that_disagrees_with_the_manifest() -> Result<(), String> {
        let fixture = fixture()?;
        let files = vec![ExpectedFile {
            category: "game".into(),
            path: "data.bin".into(),
            size: GOOD_DATA.len() as u64,
            md5: "0".repeat(32),
        }];
        let outcome = fixture.run_repair(&files, &VerifyControl::default(), &|| Ok(false));
        let Err(error) = outcome else {
            return Err("stale selection unexpectedly repaired".into());
        };
        assert!(error.contains("修复清单与官方最新清单不一致"), "{error}");
        assert_eq!(
            fs::read(fixture.game.join("data.bin")).map_err(io_error)?,
            BAD_DATA
        );
        assert_eq!(pending(&fixture.app_data)?, None);
        fixture.clean()
    }

    #[test]
    fn repair_with_no_selection_reports_nothing_to_repair() -> Result<(), String> {
        let fixture = fixture()?;
        assert_eq!(
            fixture.run_repair(&[], &VerifyControl::default(), &|| Ok(false))?,
            RepairReport::NothingToRepair {
                target: "7.2.0".into()
            }
        );
        assert_eq!(pending(&fixture.app_data)?, None);
        fixture.clean()
    }
}
