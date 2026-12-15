//! Version identification, incremental patch planning, and update state.
//!
//! This module is pure: it models the official patch manifest, decides between
//! "up to date", "incremental", and "full download only", verifies staged
//! bundles, and describes how an interrupted apply is recovered. File access
//! and the official service live in the Windows adapter.

use super::format_bytes;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

/// Rejects duplicate manifest paths after case folding, matching Windows.
pub(crate) fn folded_path(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Version {
    major: u32,
    minor: u32,
    patch: u32,
}

impl Version {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        let mut parts = value.split('.');
        let mut next = || parts.next()?.parse::<u32>().ok();
        let version = Self {
            major: next()?,
            minor: next()?,
            patch: next()?,
        };
        parts.next().is_none().then_some(version)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Why an installed game cannot be updated incrementally.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FullReason {
    UnknownCurrentVersion,
    NoDiffFromCurrent,
    UnsupportedPatchMode(i32),
    InvalidPatch(String),
}

impl FullReason {
    pub(crate) fn message(&self) -> String {
        match self {
            Self::UnknownCurrentVersion => "无法从游戏目录识别当前版本，只能全量下载".into(),
            Self::NoDiffFromCurrent => "官方没有当前版本到最新版本的增量包，只能全量下载".into(),
            Self::UnsupportedPatchMode(mode) => {
                format!("官方增量包使用了未知的补丁模式 {mode}，只能全量下载")
            }
            Self::InvalidPatch(reason) => format!("官方增量清单无效（{reason}），只能全量下载"),
        }
    }
}

/// One diff entry of a target file for a specific source version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiffInput {
    pub(crate) tag: String,
    pub(crate) bundle: String,
    pub(crate) bundle_size: u64,
    pub(crate) bundle_md5: String,
    pub(crate) offset: u64,
    pub(crate) length: u64,
    pub(crate) original: Option<OriginalInput>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OriginalInput {
    pub(crate) path: String,
    pub(crate) size: u64,
    pub(crate) md5: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PatchFileInput {
    pub(crate) category: String,
    pub(crate) path: String,
    pub(crate) size: u64,
    pub(crate) md5: String,
    pub(crate) diffs: Vec<DiffInput>,
}

/// Official patch data after leaving the protocol adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PatchInput {
    pub(crate) target: String,
    pub(crate) build_id: String,
    pub(crate) patch_mode: i32,
    pub(crate) files: Vec<PatchFileInput>,
    pub(crate) deletes: Vec<String>,
}

/// One target file to write during the apply phase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PatchEntry {
    pub(crate) category: String,
    pub(crate) path: String,
    pub(crate) size: u64,
    pub(crate) md5: String,
    pub(crate) bundle: String,
    pub(crate) offset: u64,
    pub(crate) length: u64,
    pub(crate) original: Option<OriginalInput>,
}

/// How one target file is produced from the staged diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ApplyKind {
    Copy,
    Hdiff,
}

/// One diff bundle shared by patch entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BundlePlan {
    pub(crate) category: String,
    pub(crate) size: u64,
    pub(crate) md5: String,
    pub(crate) slices: Vec<(u64, u64)>,
}

/// One target file that already matches in the installation and is not written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KeptEntry {
    pub(crate) category: String,
    pub(crate) path: String,
    pub(crate) size: u64,
    pub(crate) md5: String,
}

/// A complete incremental update plan derived from the official manifests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PatchPlan {
    pub(crate) target: String,
    pub(crate) build_id: String,
    pub(crate) patch_mode: i32,
    pub(crate) entries: Vec<PatchEntry>,
    pub(crate) kept: Vec<KeptEntry>,
    pub(crate) deletes: Vec<String>,
    pub(crate) bundles: BTreeMap<String, BundlePlan>,
    pub(crate) download_bytes: u64,
}

impl PatchPlan {
    /// Combines the patch manifests into one plan for `current`.
    pub(crate) fn build(current: &str, input: &PatchInput) -> Result<Self, FullReason> {
        if Version::parse(current).is_none() {
            return Err(FullReason::UnknownCurrentVersion);
        }
        if Version::parse(&input.target).is_none() || input.build_id.is_empty() {
            return Err(FullReason::InvalidPatch("缺少有效的目标版本".into()));
        }
        if !(0..=2).contains(&input.patch_mode) {
            return Err(FullReason::UnsupportedPatchMode(input.patch_mode));
        }
        let mut entries = Vec::new();
        let mut kept = Vec::new();
        let mut bundles = BTreeMap::<String, BundlePlan>::new();
        let mut seen = BTreeSet::new();
        for file in &input.files {
            super::paths::validate(&file.path).map_err(FullReason::InvalidPatch)?;
            if !seen.insert(folded_path(&file.path)) {
                return Err(FullReason::InvalidPatch(format!(
                    "重复的文件路径：{}",
                    file.path
                )));
            }
            if file.size == 0 || !valid_md5(&file.md5) {
                return Err(FullReason::InvalidPatch(format!(
                    "文件大小或校验值无效：{}",
                    file.path
                )));
            }
            let Some(diff) = file.diffs.iter().find(|diff| diff.tag == current) else {
                // Official patch manifests list every target file, including
                // files that do not change from the installed version. Those
                // stay untouched, but the apply phase verifies they already
                // match the target before and after writing.
                kept.push(KeptEntry {
                    category: file.category.clone(),
                    path: file.path.clone(),
                    size: file.size,
                    md5: file.md5.clone(),
                });
                continue;
            };
            let entry = diff_entry(file, diff)?;
            let bundle = bundles
                .entry(entry.bundle.clone())
                .or_insert_with(|| BundlePlan {
                    category: entry.category.clone(),
                    size: diff.bundle_size,
                    md5: diff.bundle_md5.clone(),
                    slices: Vec::new(),
                });
            if bundle.size != diff.bundle_size || !bundle.md5.eq_ignore_ascii_case(&diff.bundle_md5)
            {
                return Err(FullReason::InvalidPatch(format!(
                    "同一差分块声明不一致：{}",
                    diff.bundle
                )));
            }
            bundle.slices.push((entry.offset, entry.length));
            entries.push(entry);
        }
        for bundle in bundles.values_mut() {
            bundle.slices.sort_unstable();
        }
        let download_bytes = bundles
            .values()
            .try_fold(0_u64, |total, bundle| total.checked_add(bundle.size));
        let download_bytes =
            download_bytes.ok_or_else(|| FullReason::InvalidPatch("增量包总大小溢出".into()))?;
        let mut deletes = BTreeSet::new();
        for path in &input.deletes {
            super::paths::validate(path).map_err(FullReason::InvalidPatch)?;
            if seen.contains(&folded_path(path)) {
                return Err(FullReason::InvalidPatch(format!(
                    "同一路径既更新又删除：{path}"
                )));
            }
            deletes.insert(path.clone());
        }
        Ok(Self {
            target: input.target.clone(),
            build_id: input.build_id.clone(),
            patch_mode: input.patch_mode,
            entries,
            kept,
            deletes: deletes.into_iter().collect(),
            bundles,
            download_bytes,
        })
    }

    pub(crate) fn needed_space(&self, largest_target: u64) -> u64 {
        self.download_bytes.saturating_add(largest_target)
    }
}

fn diff_entry(file: &PatchFileInput, diff: &DiffInput) -> Result<PatchEntry, FullReason> {
    let end = diff.offset.checked_add(diff.length);
    if diff.bundle.is_empty()
        || !diff
            .bundle
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        || diff.bundle_size == 0
        || !valid_md5(&diff.bundle_md5)
        || diff.length == 0
        || end.is_none_or(|end| end > diff.bundle_size)
    {
        return Err(FullReason::InvalidPatch(format!(
            "差分块范围无效：{}",
            file.path
        )));
    }
    if let Some(original) = &diff.original {
        super::paths::validate(&original.path).map_err(FullReason::InvalidPatch)?;
        if original.size == 0 || !valid_md5(&original.md5) {
            return Err(FullReason::InvalidPatch(format!(
                "原文件信息无效：{}",
                file.path
            )));
        }
    }
    Ok(PatchEntry {
        category: file.category.clone(),
        path: file.path.clone(),
        size: file.size,
        md5: file.md5.clone(),
        bundle: diff.bundle.clone(),
        offset: diff.offset,
        length: diff.length,
        original: diff.original.clone(),
    })
}

pub(crate) fn valid_md5(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

impl PatchEntry {
    /// Decides how to produce this file from its diff slice.
    pub(crate) fn apply_kind(&self, patch_mode: i32) -> ApplyKind {
        if self.original.is_some() || patch_mode == 2 {
            ApplyKind::Hdiff
        } else {
            ApplyKind::Copy
        }
    }
}

/// The three outcomes of comparing an installed directory with the release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UpdateDecision {
    UpToDate {
        current: String,
        target: String,
    },
    Incremental {
        current: String,
        target: String,
        plan: Box<PatchPlan>,
    },
    FullOnly {
        current: String,
        target: String,
        reason: FullReason,
    },
}

impl UpdateDecision {
    pub(crate) fn summary(&self) -> String {
        match self {
            Self::UpToDate { current, .. } => format!("已是最新版本 {current}"),
            Self::Incremental {
                current, target, ..
            } => format!("可从 {current} 增量更新到 {target}"),
            Self::FullOnly { reason, .. } => reason.message(),
        }
    }
}

/// Selects one of the three update conclusions.
pub(crate) fn decide(
    current: &str,
    target: &str,
    plan: Result<PatchPlan, FullReason>,
) -> UpdateDecision {
    if Version::parse(current).is_none() {
        return UpdateDecision::FullOnly {
            current: current.to_owned(),
            target: target.to_owned(),
            reason: FullReason::UnknownCurrentVersion,
        };
    }
    if current == target {
        return UpdateDecision::UpToDate {
            current: current.to_owned(),
            target: target.to_owned(),
        };
    }
    match plan {
        Ok(plan) => UpdateDecision::Incremental {
            current: current.to_owned(),
            target: target.to_owned(),
            plan: Box::new(plan),
        },
        Err(reason) => UpdateDecision::FullOnly {
            current: current.to_owned(),
            target: target.to_owned(),
            reason,
        },
    }
}

/// Verifies a fully staged diff bundle before any slice is applied.
pub(crate) fn verify_bundle(bundle: &BundlePlan, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 != bundle.size {
        return Err(format!(
            "增量块 {} 大小不符：期望 {}，实际 {}",
            bundle.md5,
            format_bytes(bundle.size),
            format_bytes(u64::try_from(bytes.len()).unwrap_or(u64::MAX))
        ));
    }
    if !format!("{:x}", md5::compute(bytes)).eq_ignore_ascii_case(&bundle.md5) {
        return Err("增量块校验失败，已保存的差分包不可用".into());
    }
    Ok(())
}

/// One target file as recorded before the apply phase starts.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ApplyRecord {
    pub(crate) path: String,
    pub(crate) existed: bool,
    pub(crate) backup: Option<String>,
    pub(crate) target_md5: String,
}

/// Outcome of the rollback after a failed apply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RollbackReport {
    /// Every recorded file was restored to its pre-update content.
    RolledBack,
    /// At least one file could not be restored; the message lists them.
    ManualRepair(String),
}

/// Final outcome of one incremental update operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateReport {
    /// The installed version already equals the official release.
    UpToDate {
        /// Version read from the installation.
        current: String,
        /// Version published by the official service.
        target: String,
    },
    /// No usable incremental package exists; the caller may run a full install.
    FullOnly {
        /// Version read from the installation.
        current: String,
        /// Version published by the official service.
        target: String,
        /// Human-readable reason for the fallback.
        reason: String,
    },
    /// The download was paused at a recoverable boundary.
    Paused,
    /// The download finished but the game must exit before files are rewritten.
    WaitingForExit,
    /// The target version was applied and verified.
    Applied {
        /// Version now installed.
        target: String,
    },
    /// The game directory needs administrator rights before update may write
    /// staging or game files; nothing was downloaded or modified.
    NeedsElevation {
        /// Game directory that could not be written.
        directory: std::path::PathBuf,
    },
    /// The apply failed; `rollback` says whether the directory is consistent again.
    Failed {
        /// Displayable failure reason.
        error: String,
        /// Result of restoring the pre-update files.
        rollback: RollbackReport,
    },
}

/// Resolves to the final report of one incremental update task.
pub type UpdateOperation =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<UpdateReport, String>>>>;

/// One filesystem action that returns a directory to its pre-update state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RollbackAction {
    Restore { path: String, backup: String },
    RemoveIfMatches { path: String, md5: String },
}

/// Builds the reverse-order rollback of every recorded target.
///
/// Existing files are always restored from their backup: whether the apply had
/// already replaced them or not, the backup is the pre-update content. New
/// files are removed only when their content still matches the written version.
pub(crate) fn rollback_actions(records: &[ApplyRecord]) -> Vec<RollbackAction> {
    records
        .iter()
        .rev()
        .filter_map(|record| {
            if record.existed {
                record
                    .backup
                    .as_ref()
                    .map(|backup| RollbackAction::Restore {
                        path: record.path.clone(),
                        backup: backup.clone(),
                    })
            } else {
                Some(RollbackAction::RemoveIfMatches {
                    path: record.path.clone(),
                    md5: record.target_md5.clone(),
                })
            }
        })
        .collect()
}

/// Persisted point of an update task, used to recover after a restart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum JournalPhase {
    Downloading,
    WaitingForExit,
    Applying,
    Verifying,
    Complete,
}

/// What the next run must do for a saved task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Recovery {
    ResumeDownload,
    WaitForExit,
    RollBack,
    Verify,
    CleanUp,
}

/// An apply is never resumed in place: files may be half written, so the next
/// run first restores every backup and then starts over from the download.
pub(crate) fn recovery(phase: JournalPhase) -> Recovery {
    match phase {
        JournalPhase::Downloading => Recovery::ResumeDownload,
        JournalPhase::WaitingForExit => Recovery::WaitForExit,
        JournalPhase::Applying => Recovery::RollBack,
        JournalPhase::Verifying => Recovery::Verify,
        JournalPhase::Complete => Recovery::CleanUp,
    }
}

/// User-visible phase of one update task.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum UpdatePhase {
    #[default]
    Idle,
    Checking,
    Downloading,
    Pausing,
    Paused,
    WaitingForExit,
    Applying,
    Verifying,
    Complete,
    Failed,
    NeedsElevation,
}

impl UpdatePhase {
    pub(crate) fn in_progress(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading | Self::Pausing | Self::Applying | Self::Verifying
        )
    }

    pub(crate) fn can_continue(&self) -> bool {
        matches!(self, Self::Paused | Self::WaitingForExit | Self::Failed)
    }

    pub(crate) fn has_task(&self) -> bool {
        self.in_progress() || self.can_continue() || matches!(self, Self::NeedsElevation)
    }
}

/// Reason a launch was refused because an update holds the directory.
pub(crate) const UPDATE_BLOCKS_LAUNCH: &str =
    "游戏目录正在应用增量更新，请等待更新完成或回退后再启动";

/// Applying rewrites the game directory, so launching must be refused until
/// the update has verified, rolled back, or been cleaned up.
pub(crate) fn journal_blocks_launch(phase: JournalPhase) -> bool {
    matches!(phase, JournalPhase::Applying | JournalPhase::Verifying)
}

/// Verified bytes reported by an update worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpdateProgress {
    pub(crate) written: u64,
    pub(crate) total: u64,
}

impl UpdateProgress {
    pub(crate) fn percent(self) -> u128 {
        (u128::from(self.written) * 100)
            .checked_div(u128::from(self.total))
            .unwrap_or(0)
    }
}

/// Stage reported by an update worker for the status line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UpdateStage {
    Checking,
    Downloading,
    WaitingForExit,
    Applying,
    Verifying,
}

/// Shares pause requests, stage, and byte progress with an update worker.
#[derive(Clone, Default)]
pub struct UpdateControl(Arc<UpdateControlInner>);

#[derive(Default)]
struct UpdateControlInner {
    paused: AtomicBool,
    progress: Mutex<Option<UpdateProgress>>,
    stage: Mutex<Option<UpdateStage>>,
}

impl UpdateControl {
    /// Requests the worker to stop at the next recoverable boundary.
    pub fn pause(&self) {
        self.0.paused.store(true, Ordering::Relaxed);
    }

    /// Indicates whether the worker should stop at a recoverable boundary.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.0.paused.load(Ordering::Relaxed)
    }

    /// Reports verified bytes written and total bytes required.
    pub fn report(&self, written: u64, total: u64) {
        if let Ok(mut progress) = self.0.progress.lock() {
            *progress = Some(UpdateProgress { written, total });
        }
    }

    pub(crate) fn progress(&self) -> Option<UpdateProgress> {
        self.0.progress.lock().ok().and_then(|progress| *progress)
    }

    pub(crate) fn set_stage(&self, stage: UpdateStage) {
        if let Ok(mut current) = self.0.stage.lock() {
            *current = Some(stage);
        }
    }

    pub(crate) fn stage(&self) -> Option<UpdateStage> {
        self.0.stage.lock().ok().and_then(|stage| *stage)
    }
}

/// Rewrites `game_version` in the `[General]` section, preserving other keys.
pub(crate) fn set_game_version(config: &str, tag: &str) -> String {
    let newline = if config.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut lines: Vec<String> = config.lines().map(ToOwned::to_owned).collect();
    let mut in_general = false;
    let mut replaced = false;
    let mut general_end = None;
    for (index, line) in lines.iter_mut().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_general = trimmed[1..trimmed.len() - 1].eq_ignore_ascii_case("General");
            if in_general {
                general_end = Some(index + 1);
            }
            continue;
        }
        if in_general {
            general_end = Some(index + 1);
            if trimmed
                .split_once('=')
                .is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case("game_version"))
            {
                *line = format!("game_version={tag}");
                replaced = true;
            }
        }
    }
    if !replaced {
        let insert = format!("game_version={tag}");
        if let Some(index) = general_end {
            lines.insert(index, insert);
        } else {
            lines.push("[General]".into());
            lines.push(insert);
        }
    }
    let mut result = lines.join(newline);
    if config.ends_with(['\r', '\n']) {
        result.push_str(newline);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diff(tag: &str, bundle: &str, original: bool) -> DiffInput {
        DiffInput {
            tag: tag.into(),
            bundle: bundle.into(),
            bundle_size: 64,
            bundle_md5: "d41d8cd98f00b204e9800998ecf8427e".into(),
            offset: 8,
            length: 16,
            original: original.then(|| OriginalInput {
                path: "YuanShen.exe".into(),
                size: 10,
                md5: "0cc175b9c0f1b6a831c399e269772661".into(),
            }),
        }
    }

    fn file(path: &str, diffs: Vec<DiffInput>) -> PatchFileInput {
        PatchFileInput {
            category: "game".into(),
            path: path.into(),
            size: 24,
            md5: "900150983cd24fb0d6963f7d28e17f72".into(),
            diffs,
        }
    }

    fn input(files: Vec<PatchFileInput>) -> PatchInput {
        PatchInput {
            target: "7.3.0".into(),
            build_id: "build".into(),
            patch_mode: 2,
            files,
            deletes: vec!["old/file.bin".into()],
        }
    }

    #[test]
    fn versions_parse_strictly_and_order_numerically() {
        assert_eq!(Version::parse("7.2.0"), Version::parse("7.2.0"));
        assert!(Version::parse("7.2.0") < Version::parse("7.10.0"));
        assert!(Version::parse("6.9.9") < Version::parse("7.0.0"));
        for bad in ["", "7", "7.2", "7.2.0.1", "7.2.x", " 7.2.0"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        assert_eq!(
            Version::parse("7.2.0").map(|v| v.to_string()),
            Some("7.2.0".into())
        );
    }

    #[test]
    fn decision_distinguishes_up_to_date_incremental_and_full_only() {
        let plan = PatchPlan::build(
            "7.2.0",
            &input(vec![file("a.bin", vec![diff("7.2.0", "bundle", true)])]),
        );
        assert!(plan.is_ok());
        let plan = plan.unwrap_or_else(|_| unreachable!("fixture plan"));
        assert_eq!(
            decide(
                "7.3.0",
                "7.3.0",
                Err(FullReason::InvalidPatch("fixture".into())),
            ),
            UpdateDecision::UpToDate {
                current: "7.3.0".into(),
                target: "7.3.0".into()
            }
        );
        assert!(matches!(
            decide("7.2.0", "7.3.0", Ok(plan)),
            UpdateDecision::Incremental { .. }
        ));
        assert!(matches!(
            decide("7.2.0", "7.3.0", Err(FullReason::NoDiffFromCurrent)),
            UpdateDecision::FullOnly {
                reason: FullReason::NoDiffFromCurrent,
                ..
            }
        ));
        assert!(matches!(
            decide(
                "unknown",
                "7.3.0",
                Err(FullReason::InvalidPatch("fixture".into())),
            ),
            UpdateDecision::FullOnly {
                reason: FullReason::UnknownCurrentVersion,
                ..
            }
        ));
    }

    #[test]
    fn plan_keeps_target_files_without_a_diff_from_the_installed_version() {
        let patch = input(vec![
            file("a.bin", vec![diff("7.2.0", "bundle", true)]),
            file("b.bin", vec![diff("7.1.0", "old_bundle", true)]),
            file("c.bin", Vec::new()),
        ]);
        let plan = PatchPlan::build("7.2.0", &patch)
            .unwrap_or_else(|reason| unreachable!("fixture plan: {reason:?}"));
        assert_eq!(plan.entries.len(), 1);
        assert_eq!(plan.entries[0].path, "a.bin");
        assert_eq!(
            plan.kept
                .iter()
                .map(|entry| entry.path.as_str())
                .collect::<Vec<_>>(),
            ["b.bin", "c.bin"]
        );
        assert_eq!(plan.download_bytes, 64);
        assert_eq!(plan.bundles.len(), 1);
    }

    #[test]
    fn plan_rejects_unknown_modes_and_malformed_ranges() {
        let mut patch = input(vec![file("a.bin", vec![diff("7.2.0", "bundle", true)])]);
        patch.patch_mode = 7;
        assert_eq!(
            PatchPlan::build("7.2.0", &patch),
            Err(FullReason::UnsupportedPatchMode(7))
        );
        patch.patch_mode = 2;
        let mut bad = diff("7.2.0", "bundle", true);
        bad.offset = 60;
        bad.length = 8;
        patch.files = vec![file("a.bin", vec![bad])];
        assert!(matches!(
            PatchPlan::build("7.2.0", &patch),
            Err(FullReason::InvalidPatch(_))
        ));
        let mut bad = diff("7.2.0", "bundle", true);
        bad.bundle_md5 = "not-a-checksum".into();
        patch.files = vec![file("a.bin", vec![bad])];
        assert!(matches!(
            PatchPlan::build("7.2.0", &patch),
            Err(FullReason::InvalidPatch(_))
        ));
    }

    #[test]
    fn plan_rejects_duplicate_folded_paths_and_delete_collisions() {
        let patch = input(vec![
            file("Data/A.bin", vec![diff("7.2.0", "bundle", true)]),
            file("data/a.BIN", vec![diff("7.2.0", "bundle", true)]),
        ]);
        assert!(matches!(
            PatchPlan::build("7.2.0", &patch),
            Err(FullReason::InvalidPatch(_))
        ));
        let mut patch = input(vec![file("a.bin", vec![diff("7.2.0", "bundle", true)])]);
        patch.deletes = vec!["A.BIN".into()];
        assert!(matches!(
            PatchPlan::build("7.2.0", &patch),
            Err(FullReason::InvalidPatch(_))
        ));
    }

    #[test]
    fn plan_groups_bundle_slices_and_sums_unique_downloads() {
        let mut second = diff("7.2.0", "bundle", true);
        second.offset = 24;
        let patch = input(vec![
            file("a.bin", vec![diff("7.2.0", "bundle", true)]),
            file("b.bin", vec![second]),
        ]);
        let plan =
            PatchPlan::build("7.2.0", &patch).unwrap_or_else(|reason| unreachable!("{reason:?}"));
        assert_eq!(plan.bundles.len(), 1);
        let bundle = plan.bundles.get("bundle").unwrap_or_else(|| unreachable!());
        assert_eq!(bundle.slices, vec![(8, 16), (24, 16)]);
        assert_eq!(plan.download_bytes, 64);
        assert_eq!(plan.needed_space(100), 164);
        assert_eq!(plan.deletes, vec!["old/file.bin".to_owned()]);
    }

    #[test]
    fn apply_kind_follows_patch_mode_and_original_file() {
        let patch = input(vec![file("a.bin", vec![diff("7.2.0", "bundle", true)])]);
        let plan =
            PatchPlan::build("7.2.0", &patch).unwrap_or_else(|reason| unreachable!("{reason:?}"));
        assert_eq!(plan.entries[0].apply_kind(0), ApplyKind::Hdiff);
        let patch = input(vec![file("a.bin", vec![diff("7.2.0", "bundle", false)])]);
        let plan =
            PatchPlan::build("7.2.0", &patch).unwrap_or_else(|reason| unreachable!("{reason:?}"));
        assert_eq!(plan.entries[0].apply_kind(0), ApplyKind::Copy);
        assert_eq!(plan.entries[0].apply_kind(2), ApplyKind::Hdiff);
    }

    #[test]
    fn a_corrupt_bundle_is_rejected_before_any_slice_is_used() {
        let bundle = BundlePlan {
            category: "game".into(),
            size: 3,
            md5: format!("{:x}", md5::compute(b"abc")),
            slices: vec![(0, 3)],
        };
        assert_eq!(verify_bundle(&bundle, b"abc"), Ok(()));
        assert!(verify_bundle(&bundle, b"abd").is_err());
        assert!(verify_bundle(&bundle, b"ab").is_err());
    }

    #[test]
    fn rollback_restores_backups_and_removes_only_new_matching_files() {
        let records = vec![
            ApplyRecord {
                path: "modified.bin".into(),
                existed: true,
                backup: Some("backup/0".into()),
                target_md5: "a".repeat(32),
            },
            ApplyRecord {
                path: "new.bin".into(),
                existed: false,
                backup: None,
                target_md5: "b".repeat(32),
            },
            ApplyRecord {
                path: "missing-backup.bin".into(),
                existed: true,
                backup: None,
                target_md5: "c".repeat(32),
            },
        ];
        assert_eq!(
            rollback_actions(&records),
            vec![
                RollbackAction::RemoveIfMatches {
                    path: "new.bin".into(),
                    md5: "b".repeat(32)
                },
                RollbackAction::Restore {
                    path: "modified.bin".into(),
                    backup: "backup/0".into()
                },
            ]
        );
    }

    #[test]
    fn recovery_never_resumes_a_half_applied_update() {
        assert_eq!(
            recovery(JournalPhase::Downloading),
            Recovery::ResumeDownload
        );
        assert_eq!(
            recovery(JournalPhase::WaitingForExit),
            Recovery::WaitForExit
        );
        assert_eq!(recovery(JournalPhase::Applying), Recovery::RollBack);
        assert_eq!(recovery(JournalPhase::Verifying), Recovery::Verify);
        assert_eq!(recovery(JournalPhase::Complete), Recovery::CleanUp);
    }

    #[test]
    fn applying_blocks_launch_but_downloading_does_not() {
        for phase in [
            JournalPhase::Downloading,
            JournalPhase::WaitingForExit,
            JournalPhase::Complete,
        ] {
            assert!(!journal_blocks_launch(phase), "{phase:?}");
        }
        for phase in [JournalPhase::Applying, JournalPhase::Verifying] {
            assert!(journal_blocks_launch(phase), "{phase:?}");
        }
        assert!(UpdatePhase::WaitingForExit.can_continue());
        assert!(!UpdatePhase::WaitingForExit.in_progress());
    }

    #[test]
    fn game_version_rewrite_preserves_other_config_keys() {
        let config =
            "[General]\r\nchannel=1\r\nsub_channel=1\r\ngame_biz=hk4e_cn\r\ngame_version=7.2.0\r\n";
        assert_eq!(
            set_game_version(config, "7.3.0"),
            "[General]\r\nchannel=1\r\nsub_channel=1\r\ngame_biz=hk4e_cn\r\ngame_version=7.3.0\r\n"
        );
        let config = "[General]\nchannel=1\n[Other]\ngame_version=keep\n";
        assert_eq!(
            set_game_version(config, "7.3.0"),
            "[General]\nchannel=1\ngame_version=7.3.0\n[Other]\ngame_version=keep\n"
        );
        assert_eq!(
            set_game_version("[Other]\nkey=1\n", "7.3.0"),
            "[Other]\nkey=1\n[General]\ngame_version=7.3.0\n"
        );
    }

    #[test]
    fn control_reports_the_latest_stage_and_progress() {
        let control = UpdateControl::default();
        assert_eq!(control.progress(), None);
        assert_eq!(control.stage(), None);
        control.report(40, 100);
        control.set_stage(UpdateStage::Applying);
        assert_eq!(control.progress().map(UpdateProgress::percent), Some(40));
        assert_eq!(control.stage(), Some(UpdateStage::Applying));
        assert!(!control.is_paused());
        control.pause();
        assert!(control.is_paused());
    }
}
