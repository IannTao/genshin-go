//! Preload discovery, staging state, and install reporting.
//!
//! This module is pure: it decides whether the official patch build publishes
//! a version ahead of the release branch, tracks the user-visible staging
//! phase, and describes when staged bundles expire. Downloading bundles into
//! the independent staging area and installing them through the incremental
//! update flow live in the Windows adapter; a finished preload download is
//! never applied automatically.
//!
//! Whether the official service publishes an ahead-of-release patch build is
//! read from the `pre_download` branch by the Windows adapter; this module
//! compares the installed version, the release tag, and that patch target
//! without guessing one when the branch is absent or not ahead.

use super::update::{
    FullReason, PatchPlan, RollbackReport, UpdateControl, UpdateProgress, UpdateStage, Version,
};
use std::path::PathBuf;

/// The three-way relationship between the installed version, the released
/// version, and the patch build target, seen from preload's perspective.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PreloadDecision {
    /// The installed version already equals the released version.
    UpToDate { current: String, released: String },
    /// No patch build publishes a target worth preloading.
    NotAvailable { current: String, released: String },
    /// The patch build runs ahead of the release branch: preloadable now,
    /// installable only after the release switches to the same target.
    Available {
        current: String,
        released: String,
        target: String,
        download_bytes: u64,
    },
    /// The patch target has already been released, so staged bundles (if
    /// any) can be installed immediately through the update flow.
    Released {
        current: String,
        target: String,
        download_bytes: u64,
    },
    /// A target exists but no usable incremental plan builds from `current`.
    Unavailable {
        current: String,
        released: String,
        target: String,
        reason: FullReason,
    },
}

/// Selects the preload conclusion for one discovery round.
///
/// `patch_target` is the tag of the official patch build, when the service
/// returned one; `plan` is the incremental plan built from `current` to that
/// target, or the reason it cannot be built.
pub(crate) fn decide_preload(
    current: &str,
    released: &str,
    patch_target: Option<&str>,
    plan: Result<PatchPlan, FullReason>,
) -> PreloadDecision {
    let Some(current_version) = Version::parse(current) else {
        return PreloadDecision::Unavailable {
            current: current.to_owned(),
            released: released.to_owned(),
            target: patch_target.unwrap_or(released).to_owned(),
            reason: FullReason::UnknownCurrentVersion,
        };
    };
    let Some(released_version) = Version::parse(released) else {
        return PreloadDecision::Unavailable {
            current: current.to_owned(),
            released: released.to_owned(),
            target: patch_target.unwrap_or(released).to_owned(),
            reason: FullReason::InvalidPatch("官方发布版本无效".into()),
        };
    };
    let Some(patch_target) = patch_target else {
        return if current_version == released_version {
            PreloadDecision::UpToDate {
                current: current.to_owned(),
                released: released.to_owned(),
            }
        } else {
            PreloadDecision::NotAvailable {
                current: current.to_owned(),
                released: released.to_owned(),
            }
        };
    };
    let Some(patch_version) = Version::parse(patch_target) else {
        return PreloadDecision::Unavailable {
            current: current.to_owned(),
            released: released.to_owned(),
            target: patch_target.to_owned(),
            reason: FullReason::InvalidPatch("官方增量构建的目标版本无效".into()),
        };
    };
    if patch_version <= current_version {
        return if current_version == released_version {
            PreloadDecision::UpToDate {
                current: current.to_owned(),
                released: released.to_owned(),
            }
        } else {
            PreloadDecision::NotAvailable {
                current: current.to_owned(),
                released: released.to_owned(),
            }
        };
    }
    match plan {
        Ok(plan) if patch_version > released_version => PreloadDecision::Available {
            current: current.to_owned(),
            released: released.to_owned(),
            target: patch_target.to_owned(),
            download_bytes: plan.download_bytes,
        },
        Ok(plan) => PreloadDecision::Released {
            current: current.to_owned(),
            target: patch_target.to_owned(),
            download_bytes: plan.download_bytes,
        },
        Err(reason) => PreloadDecision::Unavailable {
            current: current.to_owned(),
            released: released.to_owned(),
            target: patch_target.to_owned(),
            reason,
        },
    }
}

/// Whether bundles staged for `staged_target` can no longer be installed.
///
/// Staged resources expire when the patch build moves to a different target,
/// when the release jumps past the staged target, or when the staged version
/// is already installed.
pub(crate) fn is_staged_target_expired(
    staged_target: &str,
    current: &str,
    released: &str,
    patch_target: Option<&str>,
) -> bool {
    if current == staged_target || patch_target != Some(staged_target) {
        return true;
    }
    match (Version::parse(released), Version::parse(staged_target)) {
        (Some(released), Some(staged)) => released > staged,
        _ => released != staged_target,
    }
}

/// Bytes still to download after reusing already verified staged bundles.
pub(crate) fn remaining_to_download(total: u64, staged_verified: u64) -> u64 {
    total.saturating_sub(staged_verified)
}

/// Persisted point of a preload task, used to recover after a restart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PreloadJournalPhase {
    Downloading,
    Downloaded,
}

/// What the next run must do for a saved preload task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreloadRecovery {
    ResumeDownload,
    Downloaded,
}

/// A restart never auto-resumes a download and never applies staged bundles;
/// both journal phases only restore the manual-resume surface.
pub(crate) fn recovery(phase: PreloadJournalPhase) -> PreloadRecovery {
    match phase {
        PreloadJournalPhase::Downloading => PreloadRecovery::ResumeDownload,
        PreloadJournalPhase::Downloaded => PreloadRecovery::Downloaded,
    }
}

/// Reason a launch would be refused because a preload is writing files.
///
/// Preload downloads never rewrite game files, so no current journal phase
/// produces this refusal; applying staged bundles is owned by the update
/// journal, which blocks launching while it rewrites files.
pub(crate) const PRELOAD_BLOCKS_LAUNCH: &str =
    "游戏目录正在写入预下载文件，请等待预下载完成后再启动";

/// Preload only downloads into staging and never rewrites game files, so it
/// never blocks launching in any journal phase.
pub(crate) fn journal_blocks_launch(_phase: PreloadJournalPhase) -> bool {
    false
}

/// User-visible phase of one preload task.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum PreloadPhase {
    #[default]
    Idle,
    Checking,
    Downloading,
    Pausing,
    Paused,
    Downloaded,
    ReadyToInstall,
    Installing,
    WaitingForExit,
    Applied,
    Expired,
    Failed,
}

impl PreloadPhase {
    pub(crate) fn in_progress(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading | Self::Pausing | Self::Installing
        )
    }

    pub(crate) fn can_continue(&self) -> bool {
        matches!(self, Self::Paused | Self::WaitingForExit | Self::Failed)
    }

    pub(crate) fn has_task(&self) -> bool {
        self.in_progress()
            || self.can_continue()
            || matches!(
                self,
                Self::Downloaded | Self::ReadyToInstall | Self::Expired
            )
    }
}

/// The phase a saved journal restores to after a restart.
pub(crate) fn restored_phase(journal_phase: PreloadJournalPhase) -> PreloadPhase {
    match recovery(journal_phase) {
        PreloadRecovery::ResumeDownload => PreloadPhase::Paused,
        PreloadRecovery::Downloaded => PreloadPhase::Downloaded,
    }
}

/// A saved preload task read back at startup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingPreload {
    /// Game directory the staged bundles belong to.
    pub directory: PathBuf,
    /// Version recorded when staging started.
    pub current: String,
    /// Version the staged bundles would install.
    pub target: String,
    /// Whether every bundle was verified into staging.
    pub downloaded: bool,
    /// Total bytes of the preload bundle set; 0 when an older journal did not
    /// record it.
    pub download_bytes: u64,
}

/// Final outcome of one preload check, download, or install operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreloadReport {
    /// A preload target exists ahead of the release; nothing was downloaded.
    Available {
        /// Version read from the installation.
        current: String,
        /// Version published by the official release branch.
        released: String,
        /// Version the patch build publishes early.
        target: String,
        /// Bytes the full bundle set needs.
        download_bytes: u64,
        /// Verified bytes already staged by an earlier download.
        staged_bytes: u64,
    },
    /// The patch build publishes nothing ahead of the installed version.
    NotAvailable {
        /// Version read from the installation.
        current: String,
        /// Version published by the official release branch.
        released: String,
    },
    /// The patch target is already the released version.
    Released {
        /// Version read from the installation.
        current: String,
        /// Version now released.
        target: String,
        /// Bytes the full bundle set needs.
        download_bytes: u64,
        /// Verified bytes already staged by an earlier download.
        staged_bytes: u64,
    },
    /// A target exists but cannot be preloaded incrementally.
    Unavailable {
        /// Version read from the installation.
        current: String,
        /// Version published by the official release branch.
        released: String,
        /// Version that cannot be preloaded.
        target: String,
        /// Human-readable reason.
        reason: String,
    },
    /// The download paused at a recoverable boundary; staged bundles stay.
    Paused,
    /// Every bundle is staged and verified; nothing was applied yet.
    Downloaded {
        /// Version read from the installation.
        current: String,
        /// Version the staged bundles would install.
        target: String,
        /// Bytes the full bundle set needs.
        download_bytes: u64,
    },
    /// Every bundle is staged and the target has been released.
    ReadyToInstall {
        /// Version read from the installation.
        current: String,
        /// Version the staged bundles would install.
        target: String,
        /// Bytes the full bundle set needs.
        download_bytes: u64,
    },
    /// Bundles are staged but the release has not switched yet.
    NotReleased {
        /// Version the staged bundles would install.
        target: String,
        /// Version currently released.
        released: String,
    },
    /// Bundles are ready but the game must exit before files are rewritten.
    WaitingForExit,
    /// Staged bundles were applied through the update flow and verified.
    Applied {
        /// Version now installed.
        target: String,
    },
    /// Staged bundles no longer match the official target; clean them up.
    Expired {
        /// Version the staged bundles were downloaded for.
        target: String,
        /// Version currently released.
        released: String,
    },
    /// The operation failed and never counts as downloaded or applied.
    Failed {
        /// Displayable failure reason.
        error: String,
        /// Result of restoring the pre-install state after a failed apply.
        rollback: RollbackReport,
    },
}

/// Resolves to the final report of one preload operation.
pub type PreloadOperation =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<PreloadReport, String>>>>;

/// Resolves when staged preload resources were cleared.
pub type ClearPreloadOperation =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>>>>;

/// Shares pause requests, stage, and byte progress with a preload worker.
///
/// The worker reuses the incremental update control underneath, so bundle
/// downloads report through exactly the same pause and progress channels.
#[derive(Clone, Default)]
pub struct PreloadControl(UpdateControl);

impl PreloadControl {
    /// Requests the worker to stop at the next recoverable boundary.
    pub fn pause(&self) {
        self.0.pause();
    }

    /// Indicates whether the worker should stop at a recoverable boundary.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.0.is_paused()
    }

    /// Reports verified staged bytes and total bytes required.
    pub fn report(&self, written: u64, total: u64) {
        self.0.report(written, total);
    }

    pub(crate) fn set_stage(&self, stage: UpdateStage) {
        self.0.set_stage(stage);
    }

    pub(crate) fn stage(&self) -> Option<UpdateStage> {
        self.0.stage()
    }

    pub(crate) fn progress(&self) -> Option<UpdateProgress> {
        self.0.progress()
    }

    pub(crate) fn update_control(&self) -> UpdateControl {
        self.0.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_install::update::{DiffInput, OriginalInput, PatchFileInput, PatchInput};

    fn plan(target: &str) -> Result<PatchPlan, FullReason> {
        let input = PatchInput {
            target: target.into(),
            build_id: "build".into(),
            patch_mode: 2,
            files: vec![PatchFileInput {
                category: "game".into(),
                path: "a.bin".into(),
                size: 24,
                md5: "900150983cd24fb0d6963f7d28e17f72".into(),
                diffs: vec![DiffInput {
                    tag: "7.2.0".into(),
                    bundle: "bundle".into(),
                    bundle_size: 64,
                    bundle_md5: "d41d8cd98f00b204e9800998ecf8427e".into(),
                    offset: 8,
                    length: 16,
                    original: Some(OriginalInput {
                        path: "YuanShen.exe".into(),
                        size: 10,
                        md5: "0cc175b9c0f1b6a831c399e269772661".into(),
                    }),
                }],
            }],
            deletes: Vec::new(),
        };
        PatchPlan::build("7.2.0", &input)
    }

    #[test]
    fn a_patch_target_ahead_of_release_is_preloadable() {
        assert_eq!(
            decide_preload("7.2.0", "7.2.0", Some("7.3.0"), plan("7.3.0")),
            PreloadDecision::Available {
                current: "7.2.0".into(),
                released: "7.2.0".into(),
                target: "7.3.0".into(),
                download_bytes: 64,
            }
        );
        // An installed version behind the release can still preload the
        // version after next while the release itself is outdated.
        assert!(matches!(
            decide_preload("7.2.0", "7.2.1", Some("7.3.0"), plan("7.3.0")),
            PreloadDecision::Available { .. }
        ));
    }

    #[test]
    fn a_patch_target_matching_release_is_released_not_preload() {
        assert_eq!(
            decide_preload("7.2.0", "7.3.0", Some("7.3.0"), plan("7.3.0")),
            PreloadDecision::Released {
                current: "7.2.0".into(),
                target: "7.3.0".into(),
                download_bytes: 64,
            }
        );
        // A patch build lagging the release tag still describes the released
        // update, never a preload target.
        assert!(matches!(
            decide_preload("7.2.0", "7.4.0", Some("7.3.0"), plan("7.3.0")),
            PreloadDecision::Released { .. }
        ));
    }

    #[test]
    fn up_to_date_and_missing_patch_targets_are_never_available() {
        assert_eq!(
            decide_preload("7.3.0", "7.3.0", Some("7.3.0"), plan("7.3.0")),
            PreloadDecision::UpToDate {
                current: "7.3.0".into(),
                released: "7.3.0".into(),
            }
        );
        assert_eq!(
            decide_preload("7.2.0", "7.3.0", Some("7.2.0"), plan("7.2.0")),
            PreloadDecision::NotAvailable {
                current: "7.2.0".into(),
                released: "7.3.0".into(),
            }
        );
        assert!(matches!(
            decide_preload("7.2.0", "7.3.0", None, plan("7.3.0")),
            PreloadDecision::NotAvailable { .. }
        ));
        assert!(matches!(
            decide_preload("7.2.0", "7.2.0", None, plan("7.2.0")),
            PreloadDecision::UpToDate { .. }
        ));
    }

    #[test]
    fn an_unbuildable_plan_is_unavailable_with_its_reason() {
        assert_eq!(
            decide_preload(
                "7.2.0",
                "7.2.0",
                Some("7.3.0"),
                Err(FullReason::NoDiffFromCurrent),
            ),
            PreloadDecision::Unavailable {
                current: "7.2.0".into(),
                released: "7.2.0".into(),
                target: "7.3.0".into(),
                reason: FullReason::NoDiffFromCurrent,
            }
        );
        assert!(matches!(
            decide_preload("unknown", "7.2.0", Some("7.3.0"), plan("7.3.0")),
            PreloadDecision::Unavailable {
                reason: FullReason::UnknownCurrentVersion,
                ..
            }
        ));
        assert!(matches!(
            decide_preload("7.2.0", "7.2.0", Some("next"), plan("7.3.0")),
            PreloadDecision::Unavailable {
                reason: FullReason::InvalidPatch(_),
                ..
            }
        ));
    }

    #[test]
    fn staged_targets_expire_when_the_official_target_moves() {
        // Still ahead of the release and matching the patch build: usable.
        assert!(!is_staged_target_expired(
            "7.3.0",
            "7.2.0",
            "7.2.0",
            Some("7.3.0")
        ));
        // Released exactly at the staged target: ready, not expired.
        assert!(!is_staged_target_expired(
            "7.3.0",
            "7.2.0",
            "7.3.0",
            Some("7.3.0")
        ));
        // The patch build moved on.
        assert!(is_staged_target_expired(
            "7.3.0",
            "7.2.0",
            "7.2.0",
            Some("7.4.0")
        ));
        // The release jumped past the staged target.
        assert!(is_staged_target_expired(
            "7.3.0",
            "7.2.0",
            "7.4.0",
            Some("7.3.0")
        ));
        // Already installed by another path.
        assert!(is_staged_target_expired(
            "7.3.0",
            "7.3.0",
            "7.3.0",
            Some("7.3.0")
        ));
        // No patch build anymore.
        assert!(is_staged_target_expired("7.3.0", "7.2.0", "7.2.0", None));
    }

    #[test]
    fn phases_distinguish_running_resumable_and_staged_states() {
        assert!(!PreloadPhase::Idle.has_task());
        assert!(!PreloadPhase::Applied.has_task());
        for phase in [
            PreloadPhase::Checking,
            PreloadPhase::Downloading,
            PreloadPhase::Pausing,
            PreloadPhase::Installing,
        ] {
            assert!(phase.in_progress(), "{phase:?}");
            assert!(phase.has_task(), "{phase:?}");
            assert!(!phase.can_continue(), "{phase:?}");
        }
        for phase in [
            PreloadPhase::Paused,
            PreloadPhase::WaitingForExit,
            PreloadPhase::Failed,
        ] {
            assert!(phase.can_continue(), "{phase:?}");
            assert!(!phase.in_progress(), "{phase:?}");
            assert!(phase.has_task(), "{phase:?}");
        }
        for phase in [
            PreloadPhase::Downloaded,
            PreloadPhase::ReadyToInstall,
            PreloadPhase::Expired,
        ] {
            assert!(phase.has_task(), "{phase:?}");
            assert!(!phase.in_progress(), "{phase:?}");
            assert!(!phase.can_continue(), "{phase:?}");
        }
    }

    #[test]
    fn a_restart_restores_manual_resume_without_blocking_launch() {
        assert_eq!(
            recovery(PreloadJournalPhase::Downloading),
            PreloadRecovery::ResumeDownload
        );
        assert_eq!(
            recovery(PreloadJournalPhase::Downloaded),
            PreloadRecovery::Downloaded
        );
        assert_eq!(
            restored_phase(PreloadJournalPhase::Downloading),
            PreloadPhase::Paused
        );
        assert_eq!(
            restored_phase(PreloadJournalPhase::Downloaded),
            PreloadPhase::Downloaded
        );
        for phase in [
            PreloadJournalPhase::Downloading,
            PreloadJournalPhase::Downloaded,
        ] {
            assert!(!journal_blocks_launch(phase), "{phase:?}");
        }
    }

    #[test]
    fn remaining_download_saturates_at_zero() {
        assert_eq!(remaining_to_download(100, 40), 60);
        assert_eq!(remaining_to_download(100, 100), 0);
        assert_eq!(remaining_to_download(100, 150), 0);
        assert_eq!(remaining_to_download(0, 0), 0);
    }

    #[test]
    fn control_delegates_pause_stage_and_progress() {
        let control = PreloadControl::default();
        assert!(!control.is_paused());
        assert_eq!(control.progress(), None);
        control.set_stage(UpdateStage::Downloading);
        control.update_control().report(40, 100);
        assert_eq!(control.stage(), Some(UpdateStage::Downloading));
        assert_eq!(control.progress().map(UpdateProgress::percent), Some(40));
        control.pause();
        assert!(control.is_paused());
        assert!(control.update_control().is_paused());
    }
}
