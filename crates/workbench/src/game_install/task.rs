//! Unified directory-task seam shared by install, update, verify, and preload.
//!
//! The four tasks used to expose a flat method per journal, scan, and worker
//! action on `GameInstaller`. This module gives them one request/report seam
//! and one control object so the session can schedule a single active task and
//! poll progress through one loop.

use super::preload::PendingPreload;
use std::{
    path::PathBuf,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

/// Identifies one persistent game-directory task journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectoryTaskKind {
    /// Full official installation.
    Install,
    /// Incremental update.
    Update,
    /// Verification and file repair.
    Repair,
    /// Ahead-of-release preload staging.
    Preload,
}

/// A saved unfinished directory task restored from its journal at startup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingDirectoryTask {
    /// An unfinished full installation and its destination.
    Install(PathBuf),
    /// An unfinished incremental update and its game directory.
    Update(PathBuf),
    /// An unfinished repair and its game directory.
    Repair(PathBuf),
    /// An unfinished preload and its restore metadata.
    Preload(PendingPreload),
}

impl PendingDirectoryTask {
    /// Returns the task kind represented by this saved task.
    #[must_use]
    pub fn kind(&self) -> DirectoryTaskKind {
        match self {
            Self::Install(_) => DirectoryTaskKind::Install,
            Self::Update(_) => DirectoryTaskKind::Update,
            Self::Repair(_) => DirectoryTaskKind::Repair,
            Self::Preload(_) => DirectoryTaskKind::Preload,
        }
    }

    /// Returns the directory the saved task belongs to.
    #[must_use]
    pub fn directory(&self) -> &std::path::Path {
        match self {
            Self::Install(path) | Self::Update(path) | Self::Repair(path) => path,
            Self::Preload(pending) => &pending.directory,
        }
    }
}

/// One directory-task operation requested through the [`GameInstaller`] seam.
///
/// [`GameInstaller`]: crate::launcher::GameInstaller
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectoryTaskRequest {
    /// Starts a new installation under `parent` or resumes the saved task.
    Install {
        /// Parent directory that receives `Genshin Impact Game`.
        parent: Option<PathBuf>,
    },
    /// Checks, downloads, and applies an incremental update.
    Update {
        /// Installed game directory.
        directory: PathBuf,
    },
    /// Scans `directory` read-only against the official manifest.
    Verify {
        /// Installed game directory.
        directory: PathBuf,
    },
    /// Repairs exactly `files` in `directory` after the game exits.
    Repair {
        /// Installed game directory.
        directory: PathBuf,
        /// Files selected from a completed scan.
        files: Vec<super::verify::ExpectedFile>,
    },
    /// Discovers whether an ahead-of-release preload target exists.
    PreloadCheck {
        /// Installed game directory.
        directory: PathBuf,
    },
    /// Downloads preload bundles into staging without applying them.
    PreloadDownload {
        /// Installed game directory.
        directory: PathBuf,
    },
    /// Installs staged preload bundles once the target is released.
    PreloadInstall {
        /// Installed game directory.
        directory: PathBuf,
    },
    /// Clears staged preload bundles and their saved task.
    PreloadClear {
        /// Installed game directory.
        directory: PathBuf,
    },
}

/// Result of one directory-task operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectoryTaskReport {
    /// Full installation outcome, with the saved destination when complete.
    Install(Option<PathBuf>),
    /// Incremental update report.
    Update(super::update::UpdateReport),
    /// Read-only verification report.
    Verify(super::verify::VerifyReport),
    /// Repair report.
    Repair(super::verify::RepairReport),
    /// Preload check, download, or install report.
    Preload(super::preload::PreloadReport),
    /// Preload staging was cleared.
    Cleared,
}

/// Resolves to the final report of one directory-task operation.
pub type DirectoryTaskOperation =
    Pin<Box<dyn std::future::Future<Output = Result<DirectoryTaskReport, String>>>>;

/// Stage reported by a directory-task worker for its status line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DirectoryTaskStage {
    /// Update or preload discovery.
    Checking,
    /// Read-only verification scan.
    Scanning,
    /// Downloading bundles or replacement files.
    Downloading,
    /// Waiting for the game process to exit before writing.
    WaitingForExit,
    /// Rewriting game files.
    Applying,
    /// Rechecking written files.
    Verifying,
}

/// Verified bytes reported by an install, update, or repair worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectoryTaskProgress {
    pub(crate) written: u64,
    pub(crate) total: u64,
}

impl DirectoryTaskProgress {
    pub(crate) fn percent(self) -> u128 {
        (u128::from(self.written) * 100)
            .checked_div(u128::from(self.total))
            .unwrap_or(0)
    }

    pub(crate) fn ratio(self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        #[expect(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            reason = "进度轨只需要 0 到 1 的近似比例"
        )]
        {
            (self.written as f64 / self.total as f64).clamp(0.0, 1.0) as f32
        }
    }
}

/// Files checked so far in one verification scan.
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

    pub(crate) fn ratio(self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        #[expect(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            reason = "进度轨只需要 0 到 1 的近似比例"
        )]
        {
            (self.checked as f64 / self.total as f64).clamp(0.0, 1.0) as f32
        }
    }
}

/// Shares pause, cancel, stage, and progress requests with a directory worker.
///
/// Pause stops the worker at the next recoverable boundary; cancel wins over
/// pause and abandons the operation.
#[derive(Clone, Default)]
pub struct DirectoryTaskControl(Arc<DirectoryTaskControlInner>);

#[derive(Default)]
struct DirectoryTaskControlInner {
    paused: AtomicBool,
    cancelled: AtomicBool,
    progress: Mutex<Option<DirectoryTaskProgress>>,
    scan_progress: Mutex<Option<VerifyProgress>>,
    stage: Mutex<Option<DirectoryTaskStage>>,
}

impl DirectoryTaskControl {
    /// Requests the worker to stop at the next recoverable boundary.
    pub fn pause(&self) {
        self.0.paused.store(true, Ordering::Relaxed);
    }

    /// Indicates whether the worker should stop at a recoverable boundary.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.0.paused.load(Ordering::Relaxed)
    }

    /// Requests the worker to abandon the operation; cancel wins over pause.
    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::Relaxed);
        self.0.paused.store(true, Ordering::Relaxed);
    }

    /// Indicates whether the worker should abandon the operation.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Relaxed)
    }

    /// Reports verified bytes written and total bytes required.
    pub fn report(&self, written: u64, total: u64) {
        if let Ok(mut progress) = self.0.progress.lock() {
            *progress = Some(DirectoryTaskProgress { written, total });
        }
    }

    /// Reports how many manifest files have been checked so far.
    pub fn report_scan(&self, checked: usize, total: usize) {
        if let Ok(mut progress) = self.0.scan_progress.lock() {
            *progress = Some(VerifyProgress { checked, total });
        }
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.is_paused() || self.is_cancelled()
    }

    pub(crate) fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub(crate) fn progress(&self) -> Option<DirectoryTaskProgress> {
        self.0.progress.lock().ok().and_then(|progress| *progress)
    }

    pub(crate) fn scan_progress(&self) -> Option<VerifyProgress> {
        self.0
            .scan_progress
            .lock()
            .ok()
            .and_then(|progress| *progress)
    }

    pub(crate) fn set_stage(&self, stage: DirectoryTaskStage) {
        if let Ok(mut current) = self.0.stage.lock() {
            *current = Some(stage);
        }
    }

    pub(crate) fn stage(&self) -> Option<DirectoryTaskStage> {
        self.0.stage.lock().ok().and_then(|stage| *stage)
    }
}
