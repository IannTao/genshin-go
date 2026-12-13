//! Game file verification against a checksum-verified manifest, and repair planning.
//!
//! This module is pure: it classifies local files as missing, wrong-sized, or
//! hash-mismatched against the official Sophon manifest, builds the set of
//! files to repair, decides the post-repair recheck conclusion, and models
//! launch blocking while a repair rewrites files. Fetching manifests, hashing
//! files, pausing between files, and writing repairs live in the Windows
//! adapter; scanning is read-only and may run while the game is open.

use super::{InstallControl, update::RollbackReport};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

/// One non-directory file of the verified official manifest.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ExpectedFile {
    /// Manifest category (`game` or `zh-cn`).
    pub category: String,
    /// Path relative to the game directory, as published by the manifest.
    pub path: String,
    /// Size in bytes published by the manifest.
    pub size: u64,
    /// Whole-file MD5 published by the manifest.
    pub md5: String,
}

/// What the scanner observed for one manifest file.
///
/// `md5` is only meaningful when the actual size equals the manifest size:
/// the scanner hashes a file only after its size matches, so a size mismatch
/// never pays for hashing. An empty `md5` therefore reads as a hash mismatch
/// whenever the size happens to match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ObservedFile {
    pub(crate) size: u64,
    pub(crate) md5: String,
}

/// Why one manifest file does not match the local installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IssueKind {
    /// The manifest file does not exist locally.
    Missing,
    /// The local file exists with a different size.
    SizeMismatch {
        /// Size published by the manifest.
        expected: u64,
        /// Size observed locally.
        actual: u64,
    },
    /// The local file has the expected size but a different MD5.
    HashMismatch {
        /// MD5 published by the manifest.
        expected: String,
        /// MD5 computed locally.
        actual: String,
    },
}

impl IssueKind {
    /// Short user-facing label of this issue kind.
    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Missing => "缺失",
            Self::SizeMismatch { .. } => "大小不符",
            Self::HashMismatch { .. } => "内容不一致",
        }
    }
}

/// One manifest file that needs repair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    /// Manifest entry that does not match.
    pub file: ExpectedFile,
    /// How it differs from the local installation.
    pub kind: IssueKind,
}

/// Classifies one manifest file against the observed local file.
///
/// Returns `None` when the file is present with the expected size and MD5.
pub(crate) fn classify(file: &ExpectedFile, observed: Option<&ObservedFile>) -> Option<IssueKind> {
    let Some(observed) = observed else {
        return Some(IssueKind::Missing);
    };
    if observed.size != file.size {
        return Some(IssueKind::SizeMismatch {
            expected: file.size,
            actual: observed.size,
        });
    }
    if !observed.md5.eq_ignore_ascii_case(&file.md5) {
        return Some(IssueKind::HashMismatch {
            expected: file.md5.clone(),
            actual: observed.md5.clone(),
        });
    }
    None
}

/// Result of scanning one installation against one manifest version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanReport {
    /// Manifest version the scan was checked against.
    pub target: String,
    /// Number of non-directory manifest files that were checked.
    pub total: usize,
    /// Every mismatching file, sorted by folded path.
    pub issues: Vec<Issue>,
}

impl ScanReport {
    /// Builds a report, sorting issues by folded path for a stable display.
    pub(crate) fn build(target: &str, total: usize, mut issues: Vec<Issue>) -> Self {
        issues.sort_by(|left, right| {
            super::update::folded_path(&left.file.path)
                .cmp(&super::update::folded_path(&right.file.path))
        });
        Self {
            target: target.to_owned(),
            total,
            issues,
        }
    }

    /// Counts issues of one kind.
    #[must_use]
    pub(crate) fn count(&self, kind: &IssueKind) -> usize {
        self.issues
            .iter()
            .filter(|issue| std::mem::discriminant(&issue.kind) == std::mem::discriminant(kind))
            .count()
    }

    /// Number of missing files.
    #[must_use]
    pub fn missing_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|issue| matches!(issue.kind, IssueKind::Missing))
            .count()
    }

    /// Number of size-mismatched files.
    #[must_use]
    pub fn size_mismatch_count(&self) -> usize {
        self.count(&IssueKind::SizeMismatch {
            expected: 0,
            actual: 0,
        })
    }

    /// Number of hash-mismatched files.
    #[must_use]
    pub fn hash_mismatch_count(&self) -> usize {
        self.count(&IssueKind::HashMismatch {
            expected: String::new(),
            actual: String::new(),
        })
    }

    /// Number of files that need repair.
    #[must_use]
    pub fn issue_count(&self) -> usize {
        self.issues.len()
    }

    /// Number of checked files that matched the manifest.
    #[must_use]
    pub fn ok_count(&self) -> usize {
        self.total.saturating_sub(self.issues.len())
    }

    /// Whether every checked file matched the manifest.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.issues.is_empty()
    }

    /// One-line summary of totals and per-kind counts.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "共检查 {} 个文件：缺失 {}，大小不符 {}，内容不一致 {}",
            self.total,
            self.missing_count(),
            self.size_mismatch_count(),
            self.hash_mismatch_count()
        )
    }
}

/// The issue paths of a report, as a repair selection of every issue.
pub(crate) fn all_issue_paths(report: &ScanReport) -> BTreeSet<String> {
    report
        .issues
        .iter()
        .map(|issue| issue.file.path.clone())
        .collect()
}

/// Files selected for repair, with the bytes their re-download needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RepairPlan {
    pub(crate) target: String,
    pub(crate) files: Vec<ExpectedFile>,
    pub(crate) download_bytes: u64,
}

/// Builds a repair plan from a scan report and a selected subset of its issues.
///
/// Every selected path must name an issue of the report (compared after
/// Windows case folding); unknown selections are rejected so a stale UI
/// selection can never widen the repair set beyond what was verified.
/// The resulting files are sorted by folded path and de-duplicated.
pub(crate) fn repair_plan(
    report: &ScanReport,
    selected: &BTreeSet<String>,
) -> Result<RepairPlan, String> {
    if selected.is_empty() {
        return Err("没有选择要修复的文件".into());
    }
    let mut files: Vec<ExpectedFile> = Vec::new();
    let mut seen = BTreeSet::new();
    for path in selected {
        let folded = super::update::folded_path(path);
        let Some(issue) = report
            .issues
            .iter()
            .find(|issue| super::update::folded_path(&issue.file.path) == folded)
        else {
            return Err(format!("选择的文件不在问题清单中：{path}"));
        };
        if seen.insert(folded) {
            files.push(issue.file.clone());
        }
    }
    files.sort_by(|left, right| {
        super::update::folded_path(&left.path).cmp(&super::update::folded_path(&right.path))
    });
    let download_bytes = files
        .iter()
        .try_fold(0_u64, |total, file| total.checked_add(file.size))
        .ok_or("修复文件总大小溢出")?;
    Ok(RepairPlan {
        target: report.target.clone(),
        files,
        download_bytes,
    })
}

/// Free-space budget of a repair: staged downloads plus a worst-case backup
/// copy of every repaired file.
pub(crate) fn repair_needed_space(download_bytes: u64) -> u64 {
    download_bytes.saturating_mul(2)
}

/// Conclusion of the full recheck that follows a repair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RepairConclusion {
    Passed,
    StillFailing {
        missing: usize,
        size_mismatch: usize,
        hash_mismatch: usize,
    },
}

impl RepairConclusion {
    /// Whether this conclusion may be presented as a completed repair.
    #[must_use]
    pub(crate) fn is_complete(&self) -> bool {
        matches!(self, Self::Passed)
    }
}

/// Decides the repair conclusion from the post-repair recheck report.
pub(crate) fn repair_conclusion(recheck: &ScanReport) -> RepairConclusion {
    if recheck.is_clean() {
        RepairConclusion::Passed
    } else {
        RepairConclusion::StillFailing {
            missing: recheck.missing_count(),
            size_mismatch: recheck.size_mismatch_count(),
            hash_mismatch: recheck.hash_mismatch_count(),
        }
    }
}

/// Persisted point of a repair task, used to recover after a restart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum VerifyJournalPhase {
    Downloading,
    WaitingForExit,
    Applying,
    Verifying,
    Complete,
    /// Nothing was written: the installation needs administrator rights, so the
    /// saved task waits for an elevated restart of the launcher.
    NeedsElevation,
}

impl VerifyJournalPhase {
    /// Whether a saved task of this phase must name the manifest version it
    /// repairs. A repairing task written before its version was resolved is a
    /// stale record that must never surface as "continue repair".
    pub(crate) fn requires_target(self) -> bool {
        !matches!(self, Self::NeedsElevation)
    }
}

/// What the next run must do for a saved repair task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VerifyRecovery {
    Resume,
    RollBack,
    Verify,
    CleanUp,
}

/// Downloading never rewrites game files, so it cannot strand a half-written
/// installation; applying and verifying can, so the next run first decides
/// between rollback and completion instead of resuming in place.
///
/// A task saved only because the directory needs administrator rights has not
/// touched the game files either: the elevated restart resumes it in place.
pub(crate) fn recovery(phase: VerifyJournalPhase) -> VerifyRecovery {
    match phase {
        VerifyJournalPhase::Downloading
        | VerifyJournalPhase::WaitingForExit
        | VerifyJournalPhase::NeedsElevation => VerifyRecovery::Resume,
        VerifyJournalPhase::Applying => VerifyRecovery::RollBack,
        VerifyJournalPhase::Verifying => VerifyRecovery::Verify,
        VerifyJournalPhase::Complete => VerifyRecovery::CleanUp,
    }
}

/// Reason a launch was refused because a repair holds the directory.
pub(crate) const REPAIR_BLOCKS_LAUNCH: &str =
    "游戏目录正在修复校验文件，请等待修复完成或回退后再启动";

/// Repairing rewrites the game directory, so launching must be refused until
/// the repair has verified, rolled back, or been cleaned up. Downloading the
/// replacements to staging does not touch the installation and never blocks.
pub(crate) fn journal_blocks_launch(phase: VerifyJournalPhase) -> bool {
    matches!(
        phase,
        VerifyJournalPhase::Applying | VerifyJournalPhase::Verifying
    )
}

/// Final outcome of one read-only verification scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyReport {
    /// The scan finished; the report may be clean or list issues.
    Scanned(ScanReport),
    /// The scan stopped at a pause request; no conclusion was reached.
    Paused,
    /// The scan stopped at a cancel request; no conclusion was reached.
    Cancelled,
    /// The installed version differs from the manifest version, so the
    /// manifest cannot judge this installation.
    VersionMismatch {
        /// Version read from the installation.
        current: String,
        /// Version published by the official service.
        target: String,
    },
}

/// Final outcome of one repair operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepairReport {
    /// Every selected file was rewritten and the full recheck passed.
    Repaired {
        /// Manifest version the files now match.
        target: String,
        /// Number of files rewritten.
        repaired: usize,
        /// Full recheck after the repair; always clean.
        recheck: ScanReport,
    },
    /// The download paused before any game file was written.
    Paused,
    /// Replacements are staged but the game must exit before files are rewritten.
    WaitingForExit,
    /// The repair was cancelled before any game file was written.
    Cancelled,
    /// Nothing was selected or every file already matched.
    NothingToRepair {
        /// Manifest version checked.
        target: String,
    },
    /// Refused before writing anything: the installation needs administrator
    /// rights, and the saved task waits for an elevated restart.
    NeedsElevation {
        /// Game directory that could not be written.
        directory: PathBuf,
        /// Manifest version the saved task is for, when already known.
        target: String,
    },
    /// The repair failed and never counts as complete; `rollback` says
    /// whether the installation is back to its pre-repair state.
    Failed {
        /// Displayable failure reason.
        error: String,
        /// Result of restoring the pre-repair files.
        rollback: RollbackReport,
    },
}

/// Resolves to the final report of one verification scan.
pub type VerifyOperation =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<VerifyReport, String>>>>;

/// Resolves to the final report of one repair operation.
pub type RepairOperation =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<RepairReport, String>>>>;

/// User-visible phase of one verify or repair task.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum VerifyPhase {
    #[default]
    Idle,
    Scanning,
    Pausing,
    Paused,
    Downloading,
    WaitingForExit,
    Applying,
    Verifying,
    Complete,
    Failed,
    Cancelled,
    /// The repair was refused because the game directory needs administrator
    /// rights; the saved task waits for an elevated restart.
    NeedsElevation,
}

impl VerifyPhase {
    pub(crate) fn in_progress(&self) -> bool {
        matches!(
            self,
            Self::Scanning | Self::Pausing | Self::Downloading | Self::Applying | Self::Verifying
        )
    }

    pub(crate) fn can_continue(&self) -> bool {
        matches!(self, Self::Paused | Self::WaitingForExit | Self::Failed)
    }

    pub(crate) fn has_task(&self) -> bool {
        self.in_progress() || self.can_continue() || matches!(self, Self::NeedsElevation)
    }
}

/// Stage reported by a verify or repair worker for the status line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VerifyStage {
    Scanning,
    Downloading,
    WaitingForExit,
    Applying,
    Verifying,
}

/// Files checked so far in one scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VerifyProgress {
    pub(crate) checked: usize,
    pub(crate) total: usize,
}

impl VerifyProgress {
    pub(crate) fn percent(self) -> u128 {
        let checked = u128::try_from(self.checked).unwrap_or(0);
        let total = u128::try_from(self.total).unwrap_or(0);
        (checked * 100).checked_div(total).unwrap_or(0)
    }
}

/// Replacement bytes staged so far in one repair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RepairProgress {
    pub(crate) written: u64,
    pub(crate) total: u64,
}

impl RepairProgress {
    pub(crate) fn percent(self) -> u128 {
        (u128::from(self.written) * 100)
            .checked_div(u128::from(self.total))
            .unwrap_or(0)
    }
}

/// Shares pause and cancel requests, stage, and progress with a worker.
///
/// Pause delegates to the full-install control so the reused chunk transfer
/// stops at the same boundaries; cancel is verify-specific and always wins
/// over pause when the worker next checks.
#[derive(Clone, Default)]
pub struct VerifyControl(Arc<VerifyControlInner>);

#[derive(Default)]
struct VerifyControlInner {
    install: InstallControl,
    cancelled: AtomicBool,
    scan_progress: Mutex<Option<VerifyProgress>>,
    stage: Mutex<Option<VerifyStage>>,
}

impl VerifyControl {
    /// Requests the worker to stop at the next recoverable boundary.
    pub fn pause(&self) {
        self.0.install.pause();
    }

    /// Indicates whether the worker should stop at a recoverable boundary.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.0.install.is_paused()
    }

    /// Requests the worker to abandon the operation; cancel wins over pause.
    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::Relaxed);
        self.0.install.pause();
    }

    /// Indicates whether the worker should abandon the operation.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Relaxed)
    }

    /// Returns the install control backing the reused chunk transfer.
    pub(crate) fn install_control(&self) -> InstallControl {
        self.0.install.clone()
    }

    /// Reports how many manifest files have been checked so far.
    pub fn report_scan(&self, checked: usize, total: usize) {
        if let Ok(mut progress) = self.0.scan_progress.lock() {
            *progress = Some(VerifyProgress { checked, total });
        }
    }

    pub(crate) fn scan_progress(&self) -> Option<VerifyProgress> {
        self.0
            .scan_progress
            .lock()
            .ok()
            .and_then(|progress| *progress)
    }

    /// Reports replacement download progress through the backing control.
    pub(crate) fn report_repair(&self, written: u64, total: u64) {
        self.0.install.report(written, total);
    }

    pub(crate) fn repair_progress(&self) -> Option<RepairProgress> {
        self.0
            .install
            .progress_tuple()
            .map(|(written, total)| RepairProgress { written, total })
    }

    pub(crate) fn set_stage(&self, stage: VerifyStage) {
        if let Ok(mut current) = self.0.stage.lock() {
            *current = Some(stage);
        }
    }

    pub(crate) fn stage(&self) -> Option<VerifyStage> {
        self.0.stage.lock().ok().and_then(|stage| *stage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expected(path: &str, size: u64, md5: &str) -> ExpectedFile {
        ExpectedFile {
            category: "game".into(),
            path: path.into(),
            size,
            md5: md5.into(),
        }
    }

    fn observed(size: u64, md5: &str) -> ObservedFile {
        ObservedFile {
            size,
            md5: md5.into(),
        }
    }

    const EXE_MD5: &str = "900150983cd24fb0d6963f7d28e17f72";

    #[test]
    fn classify_distinguishes_missing_size_and_hash_mismatches() {
        let file = expected("YuanShen.exe", 10, EXE_MD5);
        assert_eq!(classify(&file, None), Some(IssueKind::Missing));
        assert_eq!(
            classify(&file, Some(&observed(9, EXE_MD5))),
            Some(IssueKind::SizeMismatch {
                expected: 10,
                actual: 9
            })
        );
        assert_eq!(
            classify(
                &file,
                Some(&observed(10, "00000000000000000000000000000000"))
            ),
            Some(IssueKind::HashMismatch {
                expected: EXE_MD5.into(),
                actual: "00000000000000000000000000000000".into()
            })
        );
        assert_eq!(classify(&file, Some(&observed(10, EXE_MD5))), None);
        // Manifest hashes compare case-insensitively.
        assert_eq!(
            classify(&file, Some(&observed(10, &EXE_MD5.to_uppercase()))),
            None
        );
        assert_eq!(IssueKind::Missing.label(), "缺失");
        assert_eq!(
            IssueKind::SizeMismatch {
                expected: 1,
                actual: 2
            }
            .label(),
            "大小不符"
        );
        assert_eq!(
            IssueKind::HashMismatch {
                expected: "a".into(),
                actual: "b".into()
            }
            .label(),
            "内容不一致"
        );
    }

    fn report() -> ScanReport {
        ScanReport::build(
            "7.2.0",
            4,
            vec![
                Issue {
                    file: expected("b.bin", 10, EXE_MD5),
                    kind: IssueKind::HashMismatch {
                        expected: EXE_MD5.into(),
                        actual: "0".repeat(32),
                    },
                },
                Issue {
                    file: expected("A.bin", 10, EXE_MD5),
                    kind: IssueKind::Missing,
                },
                Issue {
                    file: expected("c.bin", 10, EXE_MD5),
                    kind: IssueKind::SizeMismatch {
                        expected: 10,
                        actual: 3,
                    },
                },
            ],
        )
    }

    #[test]
    fn report_counts_each_kind_and_sorts_issues_by_folded_path() {
        let report = report();
        assert_eq!(report.total, 4);
        assert_eq!(report.missing_count(), 1);
        assert_eq!(report.size_mismatch_count(), 1);
        assert_eq!(report.hash_mismatch_count(), 1);
        assert_eq!(report.issue_count(), 3);
        assert_eq!(report.ok_count(), 1);
        assert!(!report.is_clean());
        assert_eq!(
            report
                .issues
                .iter()
                .map(|issue| issue.file.path.as_str())
                .collect::<Vec<_>>(),
            ["A.bin", "b.bin", "c.bin"]
        );
        assert_eq!(
            report.summary(),
            "共检查 4 个文件：缺失 1，大小不符 1，内容不一致 1"
        );
    }

    #[test]
    fn a_clean_report_has_no_issues_to_repair() {
        let report = ScanReport::build("7.2.0", 3, Vec::new());
        assert!(report.is_clean());
        assert_eq!(report.ok_count(), 3);
        assert_eq!(report.issue_count(), 0);
        assert_eq!(
            report.summary(),
            "共检查 3 个文件：缺失 0，大小不符 0，内容不一致 0"
        );
    }

    #[test]
    fn repair_plan_selects_only_reported_issues_and_deduplicates_folded_paths() {
        let report = report();
        let selected: BTreeSet<String> = ["c.bin".into(), "a.BIN".into(), "A.bin".into()]
            .into_iter()
            .collect();
        let plan = repair_plan(&report, &selected).unwrap_or_else(|error| unreachable!("{error}"));
        assert_eq!(plan.target, "7.2.0");
        assert_eq!(
            plan.files
                .iter()
                .map(|file| file.path.as_str())
                .collect::<Vec<_>>(),
            ["A.bin", "c.bin"]
        );
        assert_eq!(plan.download_bytes, 20);

        let all = repair_plan(&report, &all_issue_paths(&report))
            .unwrap_or_else(|error| unreachable!("{error}"));
        assert_eq!(all.files.len(), 3);
        assert_eq!(all.download_bytes, 30);
    }

    #[test]
    fn repair_plan_rejects_empty_unknown_and_overflowing_selections() {
        let report = report();
        assert_eq!(
            repair_plan(&report, &BTreeSet::new()),
            Err("没有选择要修复的文件".into())
        );
        let unknown: BTreeSet<String> = ["good.bin".into()].into_iter().collect();
        assert_eq!(
            repair_plan(&report, &unknown),
            Err("选择的文件不在问题清单中：good.bin".into())
        );
        let huge = ScanReport::build(
            "7.2.0",
            2,
            vec![
                Issue {
                    file: expected("a.bin", u64::MAX, EXE_MD5),
                    kind: IssueKind::Missing,
                },
                Issue {
                    file: expected("b.bin", 1, EXE_MD5),
                    kind: IssueKind::Missing,
                },
            ],
        );
        assert_eq!(
            repair_plan(&huge, &all_issue_paths(&huge)),
            Err("修复文件总大小溢出".into())
        );
    }

    #[test]
    fn repair_space_budget_covers_staging_plus_a_backup_copy() {
        assert_eq!(repair_needed_space(0), 0);
        assert_eq!(repair_needed_space(40), 80);
        assert_eq!(repair_needed_space(u64::MAX), u64::MAX);
    }

    #[test]
    fn only_a_clean_recheck_concludes_as_complete() {
        let passed = repair_conclusion(&ScanReport::build("7.2.0", 4, Vec::new()));
        assert_eq!(passed, RepairConclusion::Passed);
        assert!(passed.is_complete());

        let failing = repair_conclusion(&report());
        assert_eq!(
            failing,
            RepairConclusion::StillFailing {
                missing: 1,
                size_mismatch: 1,
                hash_mismatch: 1
            }
        );
        assert!(!failing.is_complete());
    }

    #[test]
    fn applying_and_verifying_block_launch_but_downloading_does_not() {
        for phase in [
            VerifyJournalPhase::Downloading,
            VerifyJournalPhase::WaitingForExit,
            VerifyJournalPhase::Complete,
            VerifyJournalPhase::NeedsElevation,
        ] {
            assert!(!journal_blocks_launch(phase), "{phase:?}");
        }
        for phase in [VerifyJournalPhase::Applying, VerifyJournalPhase::Verifying] {
            assert!(journal_blocks_launch(phase), "{phase:?}");
        }
        assert_eq!(
            recovery(VerifyJournalPhase::Downloading),
            VerifyRecovery::Resume
        );
        assert_eq!(
            recovery(VerifyJournalPhase::WaitingForExit),
            VerifyRecovery::Resume
        );
        assert_eq!(
            recovery(VerifyJournalPhase::NeedsElevation),
            VerifyRecovery::Resume
        );
        assert_eq!(
            recovery(VerifyJournalPhase::Applying),
            VerifyRecovery::RollBack
        );
        assert_eq!(
            recovery(VerifyJournalPhase::Verifying),
            VerifyRecovery::Verify
        );
        assert_eq!(
            recovery(VerifyJournalPhase::Complete),
            VerifyRecovery::CleanUp
        );
        assert!(REPAIR_BLOCKS_LAUNCH.contains("修复"));
        assert!(!VerifyJournalPhase::NeedsElevation.requires_target());
        assert!(VerifyJournalPhase::Downloading.requires_target());
    }

    #[test]
    fn phases_distinguish_running_resumable_and_terminal_states() {
        assert!(!VerifyPhase::Idle.has_task());
        assert!(!VerifyPhase::Complete.has_task());
        assert!(!VerifyPhase::Cancelled.has_task());
        for phase in [
            VerifyPhase::Scanning,
            VerifyPhase::Pausing,
            VerifyPhase::Downloading,
            VerifyPhase::Applying,
            VerifyPhase::Verifying,
        ] {
            assert!(phase.in_progress(), "{phase:?}");
            assert!(phase.has_task(), "{phase:?}");
            assert!(!phase.can_continue(), "{phase:?}");
        }
        for phase in [
            VerifyPhase::Paused,
            VerifyPhase::WaitingForExit,
            VerifyPhase::Failed,
        ] {
            assert!(phase.can_continue(), "{phase:?}");
            assert!(!phase.in_progress(), "{phase:?}");
            assert!(phase.has_task(), "{phase:?}");
        }
        // The elevation prompt is its own pending task with dedicated actions.
        assert!(VerifyPhase::NeedsElevation.has_task());
        assert!(!VerifyPhase::NeedsElevation.in_progress());
        assert!(!VerifyPhase::NeedsElevation.can_continue());
    }

    #[test]
    fn control_reports_scan_and_repair_progress_and_honours_cancel_over_pause() {
        let control = VerifyControl::default();
        assert_eq!(control.scan_progress(), None);
        assert_eq!(control.repair_progress(), None);
        assert_eq!(control.stage(), None);
        assert!(!control.is_paused());
        assert!(!control.is_cancelled());

        control.report_scan(1, 4);
        assert_eq!(
            control.scan_progress().map(VerifyProgress::percent),
            Some(25)
        );
        control.report_scan(1, 0);
        assert_eq!(
            control.scan_progress().map(VerifyProgress::percent),
            Some(0)
        );

        control.report_repair(40, 100);
        assert_eq!(
            control.repair_progress().map(RepairProgress::percent),
            Some(40)
        );
        control.set_stage(VerifyStage::Applying);
        assert_eq!(control.stage(), Some(VerifyStage::Applying));

        control.pause();
        assert!(control.is_paused());
        assert!(!control.is_cancelled());

        let cancelled = VerifyControl::default();
        cancelled.cancel();
        assert!(cancelled.is_cancelled());
        assert!(cancelled.is_paused());
    }
}
