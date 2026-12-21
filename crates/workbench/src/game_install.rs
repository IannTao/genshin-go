//! Connects the launcher UI to resumable installation operations.

use crate::error_text::{Notice, NoticeSnapshot, danger, notice_banner};
use crate::launcher::{DesktopHost, DirectoryPurpose};
use crate::settings::Settings;
use genshin_go_ui::components::{
    ConfirmDialogProps, DisclosureProps, ProgressSize, ProgressTone, action_button, button,
    card_heading, card_surface, confirm_dialog, disclosure_section_with, focusable_button,
    hairline, primary_button, progress_bar, tone_badge,
};
use genshin_go_ui::keyboard::{FocusHandle, register_button};
use genshin_go_ui::tokens::{INK, Tone};
use genshin_go_ui::typography::{body_text, control_text, item_title, meta_text};
use nsh_core::prelude::*;
use std::{cell::RefCell, future::Future, path::PathBuf, pin::Pin, rc::Rc, time::Duration};

#[cfg(target_os = "windows")]
pub(crate) mod windows;

const DIRECTORY_NAME: &str = "Genshin Impact Game";
/// Marks the installation directory created by this launcher.
pub(super) const MARKER: &str = ".genshin-go-install-id";

pub(crate) mod paths;
pub(crate) mod preload;
mod task;
pub(crate) mod update;
pub(crate) mod verify;

#[cfg(target_os = "windows")]
pub(crate) mod preload_windows;
#[cfg(target_os = "windows")]
pub(crate) mod runtime;
#[cfg(target_os = "windows")]
pub(crate) mod verify_windows;

#[cfg(target_os = "windows")]
pub(crate) mod hdiff;
#[cfg(target_os = "windows")]
pub(crate) mod update_windows;

pub use preload::{ClearPreloadOperation, PendingPreload, PreloadOperation, PreloadReport};
pub(crate) use task::DirectoryTaskStage;
pub use task::{
    DirectoryTaskControl, DirectoryTaskKind, DirectoryTaskOperation, DirectoryTaskProgress,
    DirectoryTaskReport, DirectoryTaskRequest, PendingDirectoryTask,
};
pub use update::{RollbackReport, UpdateOperation, UpdateReport};
pub use verify::{
    ExpectedFile, Issue, IssueKind, RepairOperation, RepairReport, ScanReport, VerifyOperation,
    VerifyReport,
};

/// Alias kept for callers that name the shared install task control.
pub type InstallControl = DirectoryTaskControl;
/// Alias kept for callers that name the shared update task control.
pub type UpdateControl = DirectoryTaskControl;
/// Alias kept for callers that name the shared verify/repair task control.
pub type VerifyControl = DirectoryTaskControl;
/// Alias kept for callers that name the shared update progress snapshot.
pub type UpdateProgress = DirectoryTaskProgress;
/// Alias kept for callers that name the shared repair progress snapshot.
pub type RepairProgress = DirectoryTaskProgress;

/// Full-install section shown on Home and inside Game Management.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX card consumes independent install visibility and action flags together"
)]
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct FreshInstallSnapshot {
    /// Player-facing destination line (`安装目录：...`), or empty before picking.
    pub destination: String,
    /// Install phase badge label.
    pub phase_label: String,
    /// Progress ratio from 0 to 1.
    pub progress_ratio: f32,
    /// Progress detail line, or the restored-task hint.
    pub progress_label: String,
    /// Whether the progress detail line is shown.
    pub show_progress: bool,
    /// Phase message with failure reasons (Game Management).
    pub phase_message_game: String,
    /// Phase message without the detailed failure reason (Home).
    pub phase_message_home: String,
    /// Whether the install failed or was interrupted.
    pub phase_interrupted: bool,
    /// Whether a Pause button is shown.
    pub show_pause: bool,
    /// Whether a Continue button is shown.
    pub show_continue: bool,
    /// Fresh install or resume notice.
    pub notice: Option<NoticeSnapshot>,
    /// Whether choosing an install location is allowed now.
    pub can_pick: bool,
    /// Whether the Start Download button is shown.
    pub show_start: bool,
    /// Whether Home shows the install task status block.
    pub home_visible: bool,
}

/// Incremental update section of the Game Management task card.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX card consumes independent update visibility and action flags together"
)]
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct UpdateTaskSnapshot {
    /// Whether the update section is shown.
    pub show: bool,
    /// Update phase badge label.
    pub phase_label: String,
    /// Update notice banner.
    pub notice: Option<NoticeSnapshot>,
    /// Whether Check and Update is offered.
    pub show_check: bool,
    /// Whether continuing or reapplying the update is offered.
    pub show_continue: bool,
    /// Continue button label.
    pub continue_label: String,
    /// Whether administrator elevation is required.
    pub needs_elevation: bool,
    /// Whether the Pause Update button is shown.
    pub show_pause: bool,
    /// Whether the progress detail line is shown.
    pub show_progress: bool,
    /// Progress detail line.
    pub progress_label: String,
    /// Whether the full-download fallback hint is shown.
    pub offer_full: bool,
}

/// One issue row in the verification report.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct VerifyIssueSnapshot {
    /// Player-facing `kind：path` line.
    pub text: String,
}

/// Completed verification scan report projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct VerifyReportSnapshot {
    /// One-line totals and per-kind counts.
    pub summary: String,
    /// First 50 issue lines.
    pub issues: Vec<VerifyIssueSnapshot>,
    /// Remaining issue count beyond the shown lines.
    pub remainder: u32,
    /// Total issue count.
    pub count: u32,
    /// Whether no issue was found.
    pub clean: bool,
}

/// Verification and repair section of the Game Management task card.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX card consumes independent verify visibility and action flags together"
)]
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct VerifyTaskSnapshot {
    /// Whether the verification section is shown.
    pub show: bool,
    /// Verify phase badge label.
    pub phase_label: String,
    /// Whether the phase badge is shown.
    pub badge_visible: bool,
    /// Verification notice banner.
    pub notice: Option<NoticeSnapshot>,
    /// Whether scan progress is shown.
    pub scan_progress_visible: bool,
    /// Scan progress line.
    pub scan_progress_label: String,
    /// Whether repair progress is shown.
    pub repair_progress_visible: bool,
    /// Repair progress line.
    pub repair_progress_label: String,
    /// Report of the last completed scan.
    pub report: Option<VerifyReportSnapshot>,
    /// Whether the clean summary line is shown.
    pub clean_visible: bool,
    /// Clean summary line.
    pub clean_text: String,
    /// Whether administrator elevation is required.
    pub needs_elevation: bool,
    /// Whether Start Verify is offered.
    pub show_start: bool,
    /// Whether Pause Verify and Cancel Verify are shown.
    pub show_scanning_controls: bool,
    /// Whether repairing the found issues is offered.
    pub show_repair: bool,
    /// Repair action label (`修复 N 个问题文件`).
    pub repair_label: String,
    /// Whether resuming a paused or failed repair is offered.
    pub show_resume: bool,
    /// Repair resume label.
    pub resume_label: String,
    /// Whether repair download/wait controls are shown.
    pub show_repair_controls: bool,
    /// Whether Pause Repair is shown.
    pub show_pause_repair: bool,
}

/// Preload section of the Game Management task card.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX card consumes independent preload visibility and action flags together"
)]
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PreloadTaskSnapshot {
    /// Whether the preload section is shown.
    pub show: bool,
    /// Preload phase badge label.
    pub phase_label: String,
    /// Whether the phase badge is shown.
    pub badge_visible: bool,
    /// Current and preload version line.
    pub versions_label: String,
    /// Preload notice banner.
    pub notice: Option<NoticeSnapshot>,
    /// Whether preload progress is shown.
    pub show_progress: bool,
    /// Preload progress line.
    pub progress_label: String,
    /// Whether Check Preload is offered.
    pub can_check: bool,
    /// Whether Start Preload is offered.
    pub can_start_download: bool,
    /// Whether Install Update is offered.
    pub can_install: bool,
    /// Whether continuing preload is offered.
    pub can_continue: bool,
    /// Continue button label.
    pub continue_label: String,
    /// Whether administrator elevation is required.
    pub needs_elevation: bool,
    /// Whether Pause Preload is shown.
    pub show_pause: bool,
    /// Whether Clear Preload is offered.
    pub can_clear: bool,
}

/// Directory-task card projection shared by Home and Game Management.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TSX card consumes independent section visibility and clearing flags together"
)]
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct GameInstallSnapshot {
    /// Whether this desktop host supports installation and maintenance tasks.
    pub available: bool,
    /// The page-level primary action key, or empty when none is primary.
    pub primary_action: String,
    /// Fresh install controls and status.
    pub fresh: FreshInstallSnapshot,
    /// Whether the fresh install section renders inline at the top.
    pub fresh_inline: bool,
    /// Whether the fresh install section is in the collapsed disclosure.
    pub fresh_disclosure: bool,
    /// Incremental update section.
    pub update: UpdateTaskSnapshot,
    /// Verification and repair section.
    pub verify: VerifyTaskSnapshot,
    /// Preload section.
    pub preload: PreloadTaskSnapshot,
    /// Whether preload staging is being cleared.
    pub preload_clearing: bool,
}

const fn primary_action_key(action: PrimaryAction) -> &'static str {
    match action {
        PrimaryAction::Install => "install",
        PrimaryAction::PickInstall => "pickInstall",
        PrimaryAction::Update => "update",
        PrimaryAction::Preload => "preload",
        PrimaryAction::Verify => "verify",
    }
}

fn weighted_button(
    test_id: &'static str,
    label: impl Into<String>,
    action: impl Fn() + 'static,
    primary: bool,
) -> View {
    let label = label.into();
    let button = if primary {
        primary_button(label, action)
    } else {
        action_button(label, action)
    };
    button.test_id(&if primary {
        format!("{test_id}-primary")
    } else {
        format!("{test_id}-secondary")
    })
}

/// Resolves to the saved default installation, or to no path after pausing.
pub type InstallOperation = Pin<Box<dyn Future<Output = Result<Option<PathBuf>, String>>>>;

type Progress = DirectoryTaskProgress;

#[derive(Clone, Default, PartialEq)]
struct InstallView {
    parent: Option<PathBuf>,
    pending: Option<PathBuf>,
    picking: bool,
    phase: InstallPhase,
    progress: Option<Progress>,
    notice: Option<Notice>,
    update: UpdateView,
    verify: VerifyView,
    preload: PreloadView,
}

#[derive(Clone, Default, PartialEq)]
struct UpdateView {
    directory: Option<PathBuf>,
    phase: update::UpdatePhase,
    progress: Option<update::UpdateProgress>,
    notice: Option<Notice>,
    offer_full: bool,
}

#[derive(Clone, Default, PartialEq)]
struct VerifyView {
    directory: Option<PathBuf>,
    phase: verify::VerifyPhase,
    progress: Option<verify::VerifyProgress>,
    repair_progress: Option<verify::RepairProgress>,
    report: Option<verify::ScanReport>,
    notice: Option<Notice>,
    resumable: bool,
}

#[derive(Clone, Default, PartialEq)]
struct PreloadView {
    directory: Option<PathBuf>,
    phase: preload::PreloadPhase,
    progress: Option<update::UpdateProgress>,
    notice: Option<Notice>,
    current: Option<String>,
    released: Option<String>,
    target: Option<String>,
    download_bytes: u64,
    downloaded: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
enum InstallPhase {
    #[default]
    Setup,
    Downloading,
    Pausing,
    Paused,
    Interrupted(String),
    Restored,
    Complete,
}

/// Which preload operation a start action runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PreloadOpKind {
    Check,
    Download,
    Install,
}

/// The single page-level primary action shared by install, update, verify, and preload cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PrimaryAction {
    Install,
    PickInstall,
    Update,
    Preload,
    Verify,
}

impl InstallPhase {
    fn in_progress(&self) -> bool {
        matches!(self, Self::Downloading | Self::Pausing)
    }

    fn can_continue(&self) -> bool {
        matches!(self, Self::Paused | Self::Interrupted(_) | Self::Restored)
    }

    fn has_task(&self) -> bool {
        self.in_progress() || self.can_continue()
    }

    fn message(&self, show_reason: bool) -> &str {
        match self {
            Self::Setup => "",
            Self::Downloading => "正在下载并安装…",
            Self::Pausing => "正在暂停…",
            Self::Paused => "下载已暂停",
            Self::Interrupted(error) if show_reason => error,
            Self::Interrupted(_) => "下载中断，请前往游戏管理查看原因",
            Self::Restored => "有未完成的安装，等待手动继续",
            Self::Complete => "游戏下载并安装完成",
        }
    }
}

impl InstallView {
    fn primary_action(&self) -> Option<PrimaryAction> {
        if self.verify.phase == verify::VerifyPhase::NeedsElevation
            || self.can_offer_repair()
            || self.can_resume_repair()
        {
            Some(PrimaryAction::Verify)
        } else if self.can_continue_update()
            || self.update.phase == update::UpdatePhase::NeedsElevation
        {
            Some(PrimaryAction::Update)
        } else if self.can_install_preload()
            || self.can_continue_preload()
            || self.preload.phase == preload::PreloadPhase::NeedsElevation
        {
            Some(PrimaryAction::Preload)
        } else if self.parent.is_some() && !self.phase.has_task() && self.can_pick() {
            Some(PrimaryAction::Install)
        } else if self.pending.is_none()
            && self.phase == InstallPhase::Setup
            && self.can_pick()
            && self.update.directory.is_none()
            && self.verify.directory.is_none()
            && self.preload.directory.is_none()
        {
            Some(PrimaryAction::PickInstall)
        } else if self.can_offer_update() {
            Some(PrimaryAction::Update)
        } else if self.can_start_verify() {
            Some(PrimaryAction::Verify)
        } else if self.can_check_preload() {
            Some(PrimaryAction::Preload)
        } else {
            None
        }
    }

    fn has_sidebar_task(&self) -> bool {
        self.phase.has_task()
            || self.update.phase.has_task()
            || self.verify.phase.has_task()
            || self.preload.phase.has_task()
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one sidebar status resolves priority across install, update, verify, and preload phases"
    )]
    fn sidebar_label(&self) -> String {
        if !self.phase.has_task() && self.update.phase.has_task() {
            let status = match self.update.phase {
                update::UpdatePhase::Checking => "正在检查更新…",
                update::UpdatePhase::Downloading => "更新下载中",
                update::UpdatePhase::Pausing => "正在暂停更新…",
                update::UpdatePhase::Paused => "更新已暂停",
                update::UpdatePhase::WaitingForExit => "等待退出游戏",
                update::UpdatePhase::Applying => "正在应用更新…",
                update::UpdatePhase::Verifying => "正在校验更新…",
                update::UpdatePhase::Failed => return "更新失败 · 查看原因".into(),
                update::UpdatePhase::NeedsElevation => {
                    return "更新需要管理员权限 · 查看原因".into();
                }
                update::UpdatePhase::Idle | update::UpdatePhase::Complete => return String::new(),
            };
            return self.update.progress.map_or_else(
                || status.into(),
                |progress| format!("{status} · {}%", progress.percent()),
            );
        }
        if !self.phase.has_task()
            && !self.update.phase.has_task()
            && !self.verify.phase.has_task()
            && self.preload.phase.has_task()
        {
            let status = match self.preload.phase {
                preload::PreloadPhase::Checking => "正在检查预下载…",
                preload::PreloadPhase::Downloading => "预下载中",
                preload::PreloadPhase::Pausing => "正在暂停预下载…",
                preload::PreloadPhase::Paused => "预下载已暂停",
                preload::PreloadPhase::Downloaded => "预下载已下载，等待发布",
                preload::PreloadPhase::ReadyToInstall => "预下载完成，可安装更新",
                preload::PreloadPhase::Installing => "正在安装预下载…",
                preload::PreloadPhase::WaitingForExit => "等待退出游戏后安装预下载",
                preload::PreloadPhase::Expired => return "预下载已过期 · 查看原因".into(),
                preload::PreloadPhase::Failed => return "预下载失败 · 查看原因".into(),
                preload::PreloadPhase::NeedsElevation => {
                    return "预下载需要管理员权限 · 查看原因".into();
                }
                preload::PreloadPhase::Idle | preload::PreloadPhase::Applied => {
                    return String::new();
                }
            };
            let percent = if matches!(
                self.preload.phase,
                preload::PreloadPhase::Downloading
                    | preload::PreloadPhase::Installing
                    | preload::PreloadPhase::Paused
            ) {
                self.preload.progress.map(update::UpdateProgress::percent)
            } else {
                None
            };
            return percent
                .map_or_else(|| status.into(), |percent| format!("{status} · {percent}%"));
        }
        if !self.phase.has_task() && !self.update.phase.has_task() && self.verify.phase.has_task() {
            let status = match self.verify.phase {
                verify::VerifyPhase::Scanning => "校验中",
                verify::VerifyPhase::Pausing => "正在暂停校验…",
                verify::VerifyPhase::Paused => {
                    if self.verify.resumable {
                        "修复已暂停"
                    } else {
                        "校验已暂停"
                    }
                }
                verify::VerifyPhase::Downloading => "修复下载中",
                verify::VerifyPhase::WaitingForExit => "等待退出游戏后修复",
                verify::VerifyPhase::Applying => "正在修复游戏文件…",
                verify::VerifyPhase::Verifying => "正在重新校验…",
                verify::VerifyPhase::Failed => return "校验或修复失败 · 查看原因".into(),
                verify::VerifyPhase::NeedsElevation => {
                    return "修复需要管理员权限 · 查看原因".into();
                }
                verify::VerifyPhase::Idle
                | verify::VerifyPhase::Complete
                | verify::VerifyPhase::Cancelled => return String::new(),
            };
            let percent = if self.verify.resumable
                || matches!(
                    self.verify.phase,
                    verify::VerifyPhase::Downloading
                        | verify::VerifyPhase::Applying
                        | verify::VerifyPhase::Verifying
                ) {
                self.verify
                    .repair_progress
                    .map(verify::RepairProgress::percent)
            } else {
                self.verify.progress.map(verify::VerifyProgress::percent)
            };
            return percent
                .map_or_else(|| status.into(), |percent| format!("{status} · {percent}%"));
        }
        let status = match self.phase {
            InstallPhase::Downloading => "下载中",
            InstallPhase::Pausing => "正在暂停…",
            InstallPhase::Paused => "下载已暂停",
            InstallPhase::Interrupted(_) => return "下载中断 · 查看原因".into(),
            InstallPhase::Restored => "下载待继续",
            _ => return String::new(),
        };
        self.progress.map_or_else(
            || status.into(),
            |progress| format!("{status} · {}%", progress.percent()),
        )
    }

    fn destination(&self) -> String {
        self.pending
            .clone()
            .or_else(|| {
                self.parent
                    .as_ref()
                    .map(|parent| parent.join(DIRECTORY_NAME))
            })
            .map_or_else(String::new, |path| format!("安装目录：{}", path.display()))
    }

    fn progress_label(&self) -> String {
        if self.phase == InstallPhase::Restored {
            return "继续下载后将校验已下载的进度".into();
        }
        self.progress.map_or_else(String::new, |progress| {
            format!(
                "已写入 {}%（{} / {}）",
                progress.percent(),
                format_bytes(progress.written),
                format_bytes(progress.total)
            )
        })
    }

    fn can_pick(&self) -> bool {
        !self.picking && !self.phase.in_progress() && self.pending.is_none()
    }

    fn phase_label(&self) -> &'static str {
        match self.phase {
            InstallPhase::Setup => "尚未开始",
            InstallPhase::Downloading => "下载中",
            InstallPhase::Pausing => "正在暂停",
            InstallPhase::Paused => "已暂停",
            InstallPhase::Interrupted(_) => "已中断",
            InstallPhase::Restored => "待继续",
            InstallPhase::Complete => "已完成",
        }
    }

    fn progress_ratio(&self) -> f32 {
        self.progress.map_or(0.0, |progress| {
            #[expect(
                clippy::cast_precision_loss,
                clippy::cast_possible_truncation,
                reason = "进度轨只需要 0 到 1 的近似比例"
            )]
            {
                (progress.written as f64 / progress.total.max(1) as f64).clamp(0.0, 1.0) as f32
            }
        })
    }

    #[cfg(test)]
    fn notice_for(&self, kind: DirectoryTaskKind) -> String {
        let notice = match kind {
            DirectoryTaskKind::Install => &self.notice,
            DirectoryTaskKind::Update => &self.update.notice,
            DirectoryTaskKind::Repair => &self.verify.notice,
            DirectoryTaskKind::Preload => &self.preload.notice,
        };
        notice
            .as_ref()
            .map_or_else(String::new, |notice| notice.message().to_owned())
    }

    #[cfg(test)]
    fn notice_or_boundary(&self) -> String {
        self.notice.as_ref().map_or_else(
            || {
                if self.phase == InstallPhase::Setup {
                    "尚未开始下载".into()
                } else {
                    self.phase.message(true).to_owned()
                }
            },
            |notice| notice.message().to_owned(),
        )
    }

    fn can_continue(&self) -> bool {
        self.phase.can_continue() && !self.picking && self.has_destination()
    }

    fn has_destination(&self) -> bool {
        self.pending.is_some() || self.parent.is_some()
    }

    fn can_offer_update(&self) -> bool {
        self.update.directory.is_some()
            && !self.update.phase.in_progress()
            && !self.update.phase.can_continue()
            && self.update.phase != update::UpdatePhase::NeedsElevation
            && !self.phase.in_progress()
            && !self.verify.phase.in_progress()
            && !self.preload.phase.in_progress()
    }

    fn can_continue_update(&self) -> bool {
        self.update.phase.can_continue()
            && !self.phase.in_progress()
            && !self.verify.phase.in_progress()
            && !self.preload.phase.in_progress()
    }

    fn update_phase_label(&self) -> &'static str {
        match self.update.phase {
            update::UpdatePhase::Idle => "尚未检查",
            update::UpdatePhase::Checking => "检查中",
            update::UpdatePhase::Downloading => "下载中",
            update::UpdatePhase::Pausing => "正在暂停",
            update::UpdatePhase::Paused => "已暂停",
            update::UpdatePhase::WaitingForExit => "等待退出游戏",
            update::UpdatePhase::Applying => "应用中",
            update::UpdatePhase::Verifying => "校验中",
            update::UpdatePhase::Complete => "已完成",
            update::UpdatePhase::Failed => "已失败",
            update::UpdatePhase::NeedsElevation => "需要管理员权限",
        }
    }

    fn update_notice(&self) -> Option<Notice> {
        self.update.notice.clone()
    }

    #[cfg(test)]
    fn update_notice_or_default(&self) -> String {
        self.update_notice()
            .map_or_else(String::new, |notice| notice.message().to_owned())
    }

    fn update_progress_label(&self) -> String {
        self.update.progress.map_or_else(String::new, |progress| {
            format!(
                "已下载 {}%（{} / {}）",
                progress.percent(),
                format_bytes(progress.written),
                format_bytes(progress.total)
            )
        })
    }

    fn update_continue_label(&self) -> &'static str {
        match self.update.phase {
            update::UpdatePhase::WaitingForExit => "继续应用更新",
            update::UpdatePhase::Failed => "重新更新",
            _ => "继续下载更新",
        }
    }

    fn verify_phase_label(&self) -> &'static str {
        match self.verify.phase {
            verify::VerifyPhase::Idle => "尚未校验",
            verify::VerifyPhase::Scanning => "校验中",
            verify::VerifyPhase::Pausing => "正在暂停",
            verify::VerifyPhase::Paused => "已暂停",
            verify::VerifyPhase::Downloading => "下载修复文件",
            verify::VerifyPhase::WaitingForExit => "等待退出游戏",
            verify::VerifyPhase::Applying => "修复中",
            verify::VerifyPhase::Verifying => "重新校验中",
            verify::VerifyPhase::Complete => "已完成",
            verify::VerifyPhase::Failed => "已失败",
            verify::VerifyPhase::Cancelled => "已取消",
            verify::VerifyPhase::NeedsElevation => "需要管理员权限",
        }
    }

    fn verify_notice(&self) -> Option<Notice> {
        if let Some(notice) = &self.verify.notice {
            return Some(notice.clone());
        }
        match &self.verify.report {
            Some(report) if report.is_clean() => {
                Some(Notice::success("校验通过，全部文件完整，无需修复"))
            }
            Some(report) => Some(Notice::warning(format!(
                "发现 {} 个问题文件，可以修复",
                report.issue_count()
            ))),
            None => None,
        }
    }

    #[cfg(test)]
    fn verify_notice_or_default(&self) -> String {
        self.verify_notice()
            .map_or_else(String::new, |notice| notice.message().to_owned())
    }

    fn can_start_verify(&self) -> bool {
        self.verify.directory.is_some()
            && self.verify.phase != verify::VerifyPhase::NeedsElevation
            && !self.verify.phase.in_progress()
            && !self.phase.in_progress()
            && !self.update.phase.in_progress()
            && !self.preload.phase.in_progress()
            && (!self.can_resume_repair() || self.verify.phase == verify::VerifyPhase::Failed)
    }

    fn can_offer_repair(&self) -> bool {
        self.verify
            .report
            .as_ref()
            .is_some_and(|report| !report.is_clean())
            && self.verify.phase != verify::VerifyPhase::NeedsElevation
            && !self.verify.phase.in_progress()
            && !self.phase.in_progress()
            && !self.update.phase.in_progress()
            && !self.preload.phase.in_progress()
            && !self.verify.resumable
    }

    fn can_resume_repair(&self) -> bool {
        self.verify.resumable
            && !self.verify.phase.in_progress()
            && (self.verify.phase.can_continue()
                || self.verify.phase == verify::VerifyPhase::Cancelled)
    }

    fn repair_issue_count(&self) -> usize {
        self.verify
            .report
            .as_ref()
            .map_or(0, verify::ScanReport::issue_count)
    }

    fn repair_continue_label(&self) -> &'static str {
        match self.verify.phase {
            verify::VerifyPhase::Failed => "重新修复",
            _ => "继续修复",
        }
    }

    fn scan_progress_label(&self) -> String {
        self.verify.progress.map_or_else(String::new, |progress| {
            format!(
                "已校验 {}%（{} / {} 个文件）",
                progress.percent(),
                progress.checked,
                progress.total
            )
        })
    }

    fn repair_progress_label(&self) -> String {
        self.verify
            .repair_progress
            .map_or_else(String::new, |progress| {
                format!(
                    "已下载 {}%（{} / {}）",
                    progress.percent(),
                    format_bytes(progress.written),
                    format_bytes(progress.total)
                )
            })
    }

    /// Applies one finished verification scan to the view.
    ///
    /// Only a completed scan stores a report; pauses, cancels, version
    /// mismatches, and errors stay visible without a conclusion.
    fn verify_settle(
        &mut self,
        result: &Result<verify::VerifyReport, String>,
        progress: Option<verify::VerifyProgress>,
    ) {
        self.verify.progress = progress.or(self.verify.progress);
        match result {
            Ok(verify::VerifyReport::Scanned(report)) => {
                self.verify.phase = verify::VerifyPhase::Complete;
                self.verify.resumable = false;
                self.verify.report = Some(report.clone());
                self.verify.notice = Some(if report.is_clean() {
                    Notice::success("校验通过，全部文件完整，无需修复")
                } else {
                    Notice::warning(format!(
                        "发现 {} 个问题文件，可以修复",
                        report.issue_count()
                    ))
                });
            }
            Ok(verify::VerifyReport::Paused) => {
                self.verify.phase = verify::VerifyPhase::Paused;
                self.verify.resumable = false;
                self.verify.notice = Some(Notice::info("校验已暂停，可重新开始校验"));
            }
            Ok(verify::VerifyReport::Cancelled) => {
                self.verify.phase = verify::VerifyPhase::Cancelled;
                self.verify.resumable = false;
                self.verify.notice = Some(Notice::info("校验已取消，未修改任何游戏文件"));
            }
            Ok(verify::VerifyReport::VersionMismatch { current, target }) => {
                self.verify.phase = verify::VerifyPhase::Failed;
                self.verify.resumable = false;
                self.verify.notice = Some(danger(format!(
                    "无法校验：当前安装版本 {current} 与官方最新版本 {target} 不一致，请先更新后再校验"
                )));
            }
            Err(error) => {
                self.verify.phase = verify::VerifyPhase::Failed;
                self.verify.resumable = false;
                self.verify.notice = Some(danger(format!("校验失败：{error}，未完成校验")));
            }
        }
    }

    /// Applies one finished repair operation to the view.
    ///
    /// Only a `Repaired` report whose recheck is clean completes; anything
    /// else keeps the failure visible and the pre-repair report (or the
    /// rolled-back state) available for another attempt.
    fn repair_settle(
        &mut self,
        result: &Result<verify::RepairReport, String>,
        progress: Option<verify::RepairProgress>,
    ) {
        self.verify.repair_progress = progress.or(self.verify.repair_progress);
        match result {
            Ok(verify::RepairReport::Repaired {
                repaired, recheck, ..
            }) if recheck.is_clean() && verify::repair_conclusion(recheck).is_complete() => {
                self.verify.phase = verify::VerifyPhase::Complete;
                self.verify.resumable = false;
                self.verify.report = Some(recheck.clone());
                self.verify.notice = Some(Notice::success(format!(
                    "修复完成：已修复 {repaired} 个文件，重新校验全部通过"
                )));
            }
            Ok(verify::RepairReport::Repaired { recheck, .. }) => {
                self.verify.phase = verify::VerifyPhase::Failed;
                self.verify.resumable = true;
                self.verify.report = Some(recheck.clone());
                self.verify.notice =
                    Some(Notice::danger("修复未完成：重新校验仍发现问题，请再次校验"));
            }
            Ok(verify::RepairReport::Paused) => {
                self.verify.phase = verify::VerifyPhase::Paused;
                self.verify.resumable = true;
                self.verify.notice = Some(Notice::info(
                    "修复已暂停，已下载的文件保留，可继续修复（尚未写入游戏文件）",
                ));
            }
            Ok(verify::RepairReport::WaitingForExit) => {
                self.verify.phase = verify::VerifyPhase::WaitingForExit;
                self.verify.resumable = true;
                self.verify.notice = Some(Notice::info("修复文件已准备好，退出游戏后点击继续修复"));
            }
            Ok(verify::RepairReport::Cancelled) => {
                self.verify.phase = verify::VerifyPhase::Cancelled;
                self.verify.resumable = true;
                self.verify.notice = Some(Notice::info(
                    "修复已取消，尚未写入游戏文件，已下载的临时文件保留",
                ));
            }
            Ok(verify::RepairReport::NothingToRepair { target }) => {
                self.verify.phase = verify::VerifyPhase::Complete;
                self.verify.resumable = false;
                self.verify.notice = Some(Notice::success(format!(
                    "版本 {target} 的游戏文件完整，无需修复"
                )));
            }
            Ok(verify::RepairReport::NeedsElevation { .. }) => {
                self.verify.phase = verify::VerifyPhase::NeedsElevation;
                self.verify.resumable = false;
                self.verify.notice = Some(elevation_notice("修复"));
            }
            Ok(verify::RepairReport::Failed { error, rollback }) => {
                self.verify.phase = verify::VerifyPhase::Failed;
                self.verify.resumable = matches!(rollback, update::RollbackReport::ManualRepair(_));
                self.verify.notice = Some(match rollback {
                    update::RollbackReport::RolledBack => danger(format!(
                        "修复失败：{error}。已回退到修复前状态，可重新校验或重试修复"
                    )),
                    update::RollbackReport::ManualRepair(message) => {
                        danger(format!("修复失败：{error}。{message}"))
                    }
                });
            }
            Err(error) => {
                // A repair that stopped before writing anything leaves nothing to
                // resume; the card must offer verification again instead of a
                // pinned "repair" button.
                self.verify.phase = verify::VerifyPhase::Failed;
                self.verify.resumable = false;
                self.verify.notice = Some(danger(format!(
                    "修复失败：{error}，未修改游戏文件，可重新校验"
                )));
            }
        }
    }

    /// Applies one finished incremental update operation to the view.
    ///
    /// Only a verified `Applied` report marks the update complete; failures
    /// keep the reason (and rollback outcome) visible and stay resumable.
    fn update_settle(
        &mut self,
        result: &Result<update::UpdateReport, String>,
        progress: Option<update::UpdateProgress>,
    ) {
        self.update.progress = progress.or(self.update.progress);
        self.update.offer_full = false;
        match result {
            Ok(update::UpdateReport::UpToDate { current, .. }) => {
                self.update.phase = update::UpdatePhase::Complete;
                self.update.notice = Some(Notice::success(format!("已是最新版本 {current}")));
            }
            Ok(update::UpdateReport::FullOnly { reason, .. }) => {
                self.update.phase = update::UpdatePhase::Idle;
                self.update.notice = Some(Notice::warning(reason.clone()));
                self.update.offer_full = true;
            }
            Ok(update::UpdateReport::Paused) => {
                self.update.phase = update::UpdatePhase::Paused;
                self.update.notice = Some(Notice::info("更新已暂停，可继续下载"));
            }
            Ok(update::UpdateReport::WaitingForExit) => {
                self.update.phase = update::UpdatePhase::WaitingForExit;
                self.update.notice =
                    Some(Notice::info("增量包已下载完成，退出游戏后点击继续应用更新"));
            }
            Ok(update::UpdateReport::Applied { target }) => {
                self.update.phase = update::UpdatePhase::Complete;
                self.update.notice = Some(Notice::success(format!("已更新到 {target}")));
            }
            Ok(update::UpdateReport::NeedsElevation { .. }) => {
                self.update.phase = update::UpdatePhase::NeedsElevation;
                self.update.notice = Some(elevation_notice("更新"));
            }
            Ok(update::UpdateReport::Failed { error, rollback }) => {
                self.update.phase = update::UpdatePhase::Failed;
                self.update.notice = Some(match rollback {
                    update::RollbackReport::RolledBack => danger(format!(
                        "更新失败：{error}。已回退到更新前状态，可重新尝试或全量下载"
                    )),
                    update::RollbackReport::ManualRepair(message) => {
                        danger(format!("更新失败：{error}。{message}"))
                    }
                });
            }
            Err(error) => {
                self.update.phase = update::UpdatePhase::Failed;
                self.update.notice = Some(danger(format!("更新失败：{error}，未完成更新")));
            }
        }
    }

    fn preload_phase_label(&self) -> &'static str {
        match self.preload.phase {
            preload::PreloadPhase::Idle => "尚未检查",
            preload::PreloadPhase::Checking => "检查中",
            preload::PreloadPhase::Downloading => "下载中",
            preload::PreloadPhase::Pausing => "正在暂停",
            preload::PreloadPhase::Paused => "已暂停",
            preload::PreloadPhase::Downloaded => "已下载",
            preload::PreloadPhase::ReadyToInstall => "可安装",
            preload::PreloadPhase::Installing => "安装中",
            preload::PreloadPhase::WaitingForExit => "等待退出游戏",
            preload::PreloadPhase::Applied => "已安装",
            preload::PreloadPhase::Expired => "已过期",
            preload::PreloadPhase::Failed => "已失败",
            preload::PreloadPhase::NeedsElevation => "需要管理员权限",
        }
    }

    fn preload_notice(&self) -> Option<Notice> {
        self.preload.notice.clone()
    }

    #[cfg(test)]
    fn preload_notice_or_default(&self) -> String {
        self.preload_notice()
            .map_or_else(String::new, |notice| notice.message().to_owned())
    }

    fn preload_versions_label(&self) -> String {
        let Some(current) = &self.preload.current else {
            return String::new();
        };
        let mut label = match &self.preload.target {
            Some(target) if self.preload.download_bytes > 0 => format!(
                "当前版本 {current} → 预下载版本 {target}（约 {}）",
                format_bytes(self.preload.download_bytes)
            ),
            Some(target) => format!("当前版本 {current} → 预下载版本 {target}"),
            None => format!("当前版本 {current}"),
        };
        if let Some(released) = &self.preload.released
            && self.preload.target.as_deref() != Some(released.as_str())
        {
            use std::fmt::Write as _;
            let _ = write!(label, "，官方当前版本 {released}");
        }
        label
    }

    fn preload_progress_label(&self) -> String {
        self.preload.progress.map_or_else(String::new, |progress| {
            format!(
                "已下载 {}%（{} / {}）",
                progress.percent(),
                format_bytes(progress.written),
                format_bytes(progress.total)
            )
        })
    }

    fn preload_others_block(&self) -> bool {
        self.phase.in_progress()
            || self.update.phase.in_progress()
            || self.verify.phase.in_progress()
    }

    fn can_check_preload(&self) -> bool {
        self.preload.directory.is_some()
            && !self.preload.phase.in_progress()
            && !self.preload_others_block()
            && self.preload.phase != preload::PreloadPhase::Paused
            && self.preload.phase != preload::PreloadPhase::NeedsElevation
    }

    fn can_start_preload_download(&self) -> bool {
        self.preload.directory.is_some()
            && self.preload.phase == preload::PreloadPhase::Idle
            && self.preload.target.is_some()
            && !self.preload.downloaded
            && !self.preload_others_block()
    }

    fn can_install_preload(&self) -> bool {
        self.preload.directory.is_some()
            && self.preload.phase == preload::PreloadPhase::ReadyToInstall
            && !self.preload_others_block()
    }

    fn can_continue_preload(&self) -> bool {
        self.preload.directory.is_some()
            && self.preload.phase.can_continue()
            && !self.preload_others_block()
    }

    fn preload_continue_label(&self) -> &'static str {
        match self.preload.phase {
            preload::PreloadPhase::WaitingForExit => "继续安装",
            preload::PreloadPhase::Failed if self.preload.downloaded => "重试安装",
            preload::PreloadPhase::Failed => "重新预下载",
            _ => "继续预下载",
        }
    }

    fn can_clear_preload(&self) -> bool {
        self.preload.directory.is_some()
            && !self.preload.phase.in_progress()
            && !self.preload_others_block()
            && matches!(
                self.preload.phase,
                preload::PreloadPhase::Paused
                    | preload::PreloadPhase::Downloaded
                    | preload::PreloadPhase::ReadyToInstall
                    | preload::PreloadPhase::Expired
                    | preload::PreloadPhase::Failed
            )
    }

    /// Restores a saved preload task read back from the journal at startup.
    fn restore_preload(&mut self, saved: preload::PendingPreload) {
        self.preload.directory = Some(saved.directory);
        if !saved.current.is_empty() {
            self.preload.current = Some(saved.current);
        }
        if !saved.target.is_empty() {
            self.preload.target = Some(saved.target);
        }
        self.preload.downloaded = saved.downloaded;
        self.preload.download_bytes = saved.download_bytes;
        self.preload.phase = preload::restored_phase(if saved.downloaded {
            preload::PreloadJournalPhase::Downloaded
        } else {
            preload::PreloadJournalPhase::Downloading
        });
        self.preload.notice = Some(if saved.downloaded {
            Notice::warning("有已下载的预下载资源，尚未安装，等待手动继续")
        } else {
            Notice::warning("有未完成的预下载，等待手动继续")
        });
    }

    /// Applies one finished preload operation to the view.
    ///
    /// Only an `Applied` report completes an install and only a `Downloaded`
    /// or `ReadyToInstall` report marks bundles staged; pauses, expiry, and
    /// failures keep their reason visible and never claim progress was made.
    #[expect(
        clippy::too_many_lines,
        reason = "one settlement spans check, download, install, expiry, and failure reports"
    )]
    fn preload_settle(
        &mut self,
        result: &Result<preload::PreloadReport, String>,
        progress: Option<update::UpdateProgress>,
    ) {
        self.preload.progress = progress.or(self.preload.progress);
        match result {
            Ok(preload::PreloadReport::Available {
                current,
                released,
                target,
                download_bytes,
                staged_bytes,
            }) => {
                self.preload.current = Some(current.clone());
                self.preload.released = Some(released.clone());
                self.preload.target = Some(target.clone());
                self.preload.download_bytes = *download_bytes;
                self.preload.downloaded = *download_bytes > 0 && *staged_bytes >= *download_bytes;
                if self.preload.phase == preload::PreloadPhase::Paused {
                    self.preload.notice =
                        Some(Notice::info("预下载已暂停，可继续下载（尚未写入游戏文件）"));
                } else if self.preload.downloaded {
                    self.preload.phase = preload::PreloadPhase::Downloaded;
                    self.preload.notice = Some(Notice::info("预下载资源已在暂存区，尚未安装"));
                } else {
                    self.preload.phase = preload::PreloadPhase::Idle;
                    self.preload.notice = Some(Notice::info(format!(
                        "可预下载 {target}，下载完成后不会立即安装"
                    )));
                }
            }
            Ok(preload::PreloadReport::NotAvailable { current, released }) => {
                self.preload.phase = preload::PreloadPhase::Idle;
                self.preload.current = Some(current.clone());
                self.preload.released = Some(released.clone());
                self.preload.target = None;
                self.preload.download_bytes = 0;
                self.preload.downloaded = false;
                self.preload.notice = Some(Notice::info(format!(
                    "当前没有可预下载的版本，官方最新版本 {released}"
                )));
            }
            Ok(preload::PreloadReport::Released {
                current,
                target,
                download_bytes,
                staged_bytes,
            }) => {
                self.preload.current = Some(current.clone());
                self.preload.released = Some(target.clone());
                self.preload.target = Some(target.clone());
                self.preload.download_bytes = *download_bytes;
                self.preload.downloaded = *download_bytes > 0 && *staged_bytes >= *download_bytes;
                if self.preload.downloaded {
                    self.preload.phase = preload::PreloadPhase::ReadyToInstall;
                    self.preload.notice = Some(Notice::info(format!(
                        "{target} 已正式发布，预下载资源可直接安装（不会重复下载）"
                    )));
                } else {
                    if self.preload.phase != preload::PreloadPhase::Paused {
                        self.preload.phase = preload::PreloadPhase::Idle;
                    }
                    self.preload.notice = Some(Notice::info(format!(
                        "{target} 已正式发布，可使用增量更新安装，或先预下载到暂存区"
                    )));
                }
            }
            Ok(preload::PreloadReport::Unavailable {
                current,
                released,
                target,
                reason,
            }) => {
                self.preload.phase = preload::PreloadPhase::Idle;
                self.preload.current = Some(current.clone());
                self.preload.released = Some(released.clone());
                self.preload.target = Some(target.clone());
                self.preload.download_bytes = 0;
                self.preload.downloaded = false;
                self.preload.notice = Some(danger(format!("无法预下载 {target}：{reason}")));
            }
            Ok(preload::PreloadReport::Paused) => {
                self.preload.phase = preload::PreloadPhase::Paused;
                self.preload.notice = Some(Notice::info(
                    "预下载已暂停，已下载部分保留在暂存区，可继续下载（尚未写入游戏文件）",
                ));
            }
            Ok(preload::PreloadReport::Downloaded {
                current,
                target,
                download_bytes,
            }) => {
                self.preload.phase = preload::PreloadPhase::Downloaded;
                self.preload.current = Some(current.clone());
                self.preload.released = Some(current.clone());
                self.preload.target = Some(target.clone());
                self.preload.download_bytes = *download_bytes;
                self.preload.downloaded = true;
                self.preload.notice = Some(Notice::success(format!(
                    "预下载完成：{target} 已下载到暂存区，尚未安装，等待正式发布"
                )));
            }
            Ok(preload::PreloadReport::ReadyToInstall {
                current,
                target,
                download_bytes,
            }) => {
                self.preload.phase = preload::PreloadPhase::ReadyToInstall;
                self.preload.current = Some(current.clone());
                self.preload.released = Some(target.clone());
                self.preload.target = Some(target.clone());
                self.preload.download_bytes = *download_bytes;
                self.preload.downloaded = true;
                self.preload.notice = Some(Notice::success(format!(
                    "预下载完成：{target} 已正式发布，可安装更新（将复用已下载资源）"
                )));
            }
            Ok(preload::PreloadReport::NotReleased { target, released }) => {
                self.preload.phase = preload::PreloadPhase::Downloaded;
                self.preload.released = Some(released.clone());
                self.preload.target = Some(target.clone());
                self.preload.downloaded = true;
                self.preload.notice = Some(Notice::success(format!(
                    "预下载已完成，尚未安装：等待 {target} 正式发布（官方当前 {released}）"
                )));
            }
            Ok(preload::PreloadReport::WaitingForExit) => {
                self.preload.phase = preload::PreloadPhase::WaitingForExit;
                self.preload.notice =
                    Some(Notice::info("预下载资源已准备好，退出游戏后点击继续安装"));
            }
            Ok(preload::PreloadReport::Applied { target }) => {
                self.preload.phase = preload::PreloadPhase::Applied;
                self.preload.current = Some(target.clone());
                self.preload.released = Some(target.clone());
                self.preload.target = Some(target.clone());
                self.preload.downloaded = false;
                self.preload.notice = Some(Notice::success(format!("已安装到 {target}")));
            }
            Ok(preload::PreloadReport::Expired { target, released }) => {
                self.preload.phase = preload::PreloadPhase::Expired;
                self.preload.released = Some(released.clone());
                self.preload.target = Some(target.clone());
                self.preload.downloaded = false;
                self.preload.notice = Some(Notice::warning(format!(
                    "预下载资源已过期：官方已不再提供 {target}（官方当前版本 {released}），可清理暂存后重新检查"
                )));
            }
            Ok(preload::PreloadReport::Failed { error, rollback }) => {
                self.preload.phase = preload::PreloadPhase::Failed;
                self.preload.notice = Some(match rollback {
                    update::RollbackReport::RolledBack => danger(format!(
                        "预下载失败：{error}。未标记完成，已回退到操作前状态"
                    )),
                    update::RollbackReport::ManualRepair(message) => {
                        danger(format!("预下载失败：{error}。{message}"))
                    }
                });
            }
            Ok(preload::PreloadReport::NeedsElevation { .. }) => {
                self.preload.phase = preload::PreloadPhase::NeedsElevation;
                self.preload.notice = Some(elevation_notice("预下载"));
            }
            Err(error) => {
                self.preload.phase = preload::PreloadPhase::Failed;
                self.preload.notice = Some(danger(format!("预下载失败：{error}，未标记完成")));
            }
        }
    }

    fn set_elevation_notice(&mut self, notice: Notice) {
        if self.verify.phase == verify::VerifyPhase::NeedsElevation {
            self.verify.notice = Some(notice);
        } else if self.update.phase == update::UpdatePhase::NeedsElevation {
            self.update.notice = Some(notice);
        } else if self.preload.phase == preload::PreloadPhase::NeedsElevation {
            self.preload.notice = Some(notice);
        }
    }

    /// Applies one finished install operation and the journal read back afterwards.
    ///
    /// A completed install clears the task; a pause or failure keeps the pending
    /// destination so the same task can be continued manually.
    fn settle(
        &mut self,
        pending: Result<Option<PathBuf>, String>,
        result: &Result<Option<PathBuf>, String>,
        progress: Option<Progress>,
    ) {
        if let Ok(pending) = pending {
            self.pending = pending;
        }
        self.progress = progress.or(self.progress);
        self.phase = match result {
            Ok(Some(_)) => {
                self.parent = None;
                self.pending = None;
                self.progress = None;
                InstallPhase::Complete
            }
            Ok(None) => InstallPhase::Paused,
            Err(error) => InstallPhase::Interrupted(format!("下载或安装失败：{error}")),
        };
    }
}

fn elevation_notice(action: &str) -> Notice {
    Notice::warning(format!(
        "当前游戏目录需要管理员权限才能{action}：请以管理员身份重启启动器，重启后继续{action}即可；取消不会修改任何游戏文件"
    ))
}

fn verify_phase_from_stage(stage: DirectoryTaskStage) -> Option<verify::VerifyPhase> {
    match stage {
        DirectoryTaskStage::Scanning => Some(verify::VerifyPhase::Scanning),
        DirectoryTaskStage::Downloading => Some(verify::VerifyPhase::Downloading),
        DirectoryTaskStage::WaitingForExit => Some(verify::VerifyPhase::WaitingForExit),
        DirectoryTaskStage::Applying => Some(verify::VerifyPhase::Applying),
        DirectoryTaskStage::Verifying => Some(verify::VerifyPhase::Verifying),
        DirectoryTaskStage::Checking => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActiveTaskKind {
    Install,
    Update,
    Verify,
    Repair,
    Preload(PreloadOpKind),
    ClearPreload,
}

struct ActiveTask {
    kind: ActiveTaskKind,
    control: DirectoryTaskControl,
}

pub(crate) struct InstallSession {
    owner: Owner,
    state: Signal<InstallView>,
    active: RefCell<Option<ActiveTask>>,
    confirming_clear_preload: Signal<bool>,
    clearing_preload: Signal<bool>,
    clear_preload_handle: Signal<Option<FocusHandle>>,
    desktop: Rc<dyn DesktopHost>,
    on_installed: Box<dyn Fn(PathBuf)>,
}

impl InstallSession {
    pub(crate) fn new(
        desktop: Rc<dyn DesktopHost>,
        settings: &Settings,
        on_installed: impl Fn(PathBuf) + 'static,
    ) -> Rc<Self> {
        let mut initial = InstallView::default();
        if let Some(installer) = desktop.installer() {
            match installer.pending(DirectoryTaskKind::Install) {
                Ok(Some(PendingDirectoryTask::Install(path))) => {
                    initial.pending = Some(path);
                    initial.phase = InstallPhase::Restored;
                }
                Ok(Some(_) | None) => {}
                Err(error) => {
                    initial.notice = Some(danger(format!("读取安装任务失败：{error}")));
                }
            }
            match installer.pending(DirectoryTaskKind::Update) {
                Ok(Some(PendingDirectoryTask::Update(path))) => {
                    initial.update.directory = Some(path);
                    initial.update.phase = update::UpdatePhase::Paused;
                    initial.update.notice =
                        Some(Notice::warning("有未完成的增量更新，等待手动继续"));
                }
                Ok(Some(_) | None) => {}
                Err(error) => {
                    initial.update.notice = Some(danger(format!("读取更新任务失败：{error}")));
                }
            }
            match installer.pending(DirectoryTaskKind::Repair) {
                Ok(Some(PendingDirectoryTask::Repair(path))) => {
                    initial.verify.directory = Some(path);
                    initial.verify.phase = verify::VerifyPhase::Paused;
                    initial.verify.resumable = true;
                    initial.verify.notice = Some(Notice::warning("有未完成的修复，等待手动继续"));
                }
                Ok(Some(_) | None) => {}
                Err(error) => {
                    if initial.verify.notice.is_none() {
                        initial.verify.notice = Some(danger(format!("读取修复任务失败：{error}")));
                    }
                }
            }
            match installer.pending(DirectoryTaskKind::Preload) {
                Ok(Some(PendingDirectoryTask::Preload(saved))) => initial.restore_preload(saved),
                Ok(Some(_) | None) => {}
                Err(error) => {
                    initial.preload.notice = Some(danger(format!("读取预下载任务失败：{error}")));
                }
            }
        }
        if initial.update.directory.is_none() {
            initial.update.directory = settings.default_directory().ok().flatten();
        }
        if initial.verify.directory.is_none() {
            initial
                .verify
                .directory
                .clone_from(&initial.update.directory);
        }
        if initial.preload.directory.is_none() {
            initial
                .preload
                .directory
                .clone_from(&initial.update.directory);
        }
        let session = Rc::new(Self {
            owner: Owner::current(),
            state: signal(initial),
            active: RefCell::default(),
            confirming_clear_preload: signal(false),
            clearing_preload: signal(false),
            clear_preload_handle: signal(None),
            desktop,
            on_installed: Box::new(on_installed),
        });
        let cleanup_session = session.clone();
        cleanup(move || {
            if let Some(task) = cleanup_session.active.borrow_mut().take() {
                task.control.pause();
            }
        });
        session
    }

    pub(crate) fn sidebar_status(&self, open_task: impl Fn() + 'static) -> View {
        let state = self.state;
        let enabled_state = self.state;
        let base = view()
            .mt(auto())
            .px_1()
            .py_2()
            .rounded(px(6.0))
            .role(AccessibilityRole::Button)
            .style_when(
                move || !state.with(InstallView::has_sidebar_task),
                Styled::hidden,
            )
            .child(meta_text(move || state.with(InstallView::sidebar_label)).tabular_nums());
        register_button(
            base,
            Rc::new(open_task),
            Some(Rc::new(move || {
                enabled_state.with(InstallView::has_sidebar_task)
            })),
        )
        .0
    }

    pub(crate) fn home_status(self: &Rc<Self>) -> If {
        let state = self.state;
        let session = self.clone();
        when(
            move || {
                state.with(|view| view.phase.has_task() || view.phase == InstallPhase::Complete)
            },
            move || session.task_status(false),
        )
    }

    fn is_primary(&self, action: PrimaryAction) -> bool {
        self.state.with(InstallView::primary_action) == Some(action)
    }

    pub(crate) fn can_offer_install(&self) -> bool {
        self.desktop.installer().is_some()
            && self
                .state
                .with(|view| view.can_pick() && !view.phase.has_task())
    }

    /// Projects the install, update, verify and preload state for TSX rendering.
    #[expect(
        clippy::too_many_lines,
        reason = "one projection maps the shared install session state to its typed TSX snapshot"
    )]
    pub(crate) fn bridge_snapshot(&self) -> GameInstallSnapshot {
        let view = self.state.get();
        if self.desktop.installer().is_none() {
            return GameInstallSnapshot::default();
        }
        let action = view.primary_action();
        let primary_action = action.map_or("", primary_action_key).to_owned();
        let fresh = FreshInstallSnapshot {
            destination: view.destination(),
            phase_label: view.phase_label().to_owned(),
            progress_ratio: view.progress_ratio(),
            progress_label: view.progress_label(),
            show_progress: view.progress.is_some() || view.phase == InstallPhase::Restored,
            phase_message_game: view.phase.message(true).to_owned(),
            phase_message_home: view.phase.message(false).to_owned(),
            phase_interrupted: matches!(view.phase, InstallPhase::Interrupted(_)),
            show_pause: view.phase == InstallPhase::Downloading,
            show_continue: view.can_continue(),
            notice: view.notice.as_ref().map(Notice::snapshot),
            can_pick: view.can_pick(),
            show_start: view.parent.is_some() && !view.phase.has_task() && view.can_pick(),
            home_visible: view.phase.has_task() || view.phase == InstallPhase::Complete,
        };
        let fresh_inline = view.update.directory.is_none()
            || view.phase.has_task()
            || view.phase == InstallPhase::Restored;
        let fresh_disclosure = view.update.directory.is_some()
            && !view.phase.has_task()
            && view.phase != InstallPhase::Restored;
        let update = UpdateTaskSnapshot {
            show: view.update.directory.is_some(),
            phase_label: view.update_phase_label().to_owned(),
            notice: view.update_notice().as_ref().map(Notice::snapshot),
            show_check: view.can_offer_update(),
            show_continue: view.can_continue_update(),
            continue_label: view.update_continue_label().to_owned(),
            needs_elevation: view.update.phase == update::UpdatePhase::NeedsElevation,
            show_pause: matches!(
                view.update.phase,
                update::UpdatePhase::Checking | update::UpdatePhase::Downloading
            ),
            show_progress: view.update.progress.is_some()
                && matches!(
                    view.update.phase,
                    update::UpdatePhase::Downloading
                        | update::UpdatePhase::Paused
                        | update::UpdatePhase::WaitingForExit
                ),
            progress_label: view.update_progress_label(),
            offer_full: view.update.offer_full,
        };
        let report = view.verify.report.as_ref().map(|report| {
            let issues = report
                .issues
                .iter()
                .take(50)
                .map(|issue| VerifyIssueSnapshot {
                    text: format!("{}：{}", issue.kind.label(), issue.file.path),
                })
                .collect();
            VerifyReportSnapshot {
                summary: report.summary(),
                issues,
                remainder: u32::try_from(report.issue_count().saturating_sub(50))
                    .unwrap_or(u32::MAX),
                count: u32::try_from(report.issue_count()).unwrap_or(u32::MAX),
                clean: report.is_clean(),
            }
        });
        let clean_text = view
            .verify
            .report
            .as_ref()
            .map_or_else(String::new, |report| {
                if report.is_clean() {
                    format!("{}，全部完整，无需修复", report.summary())
                } else {
                    String::new()
                }
            });
        let verify = VerifyTaskSnapshot {
            show: view.verify.directory.is_some(),
            phase_label: view.verify_phase_label().to_owned(),
            badge_visible: view.verify.phase != verify::VerifyPhase::Idle,
            notice: view.verify_notice().as_ref().map(Notice::snapshot),
            scan_progress_visible: view.verify.progress.is_some()
                && matches!(
                    view.verify.phase,
                    verify::VerifyPhase::Scanning | verify::VerifyPhase::Pausing
                ),
            scan_progress_label: view.scan_progress_label(),
            repair_progress_visible: view.verify.repair_progress.is_some()
                && matches!(
                    view.verify.phase,
                    verify::VerifyPhase::Downloading
                        | verify::VerifyPhase::Applying
                        | verify::VerifyPhase::Verifying
                ),
            repair_progress_label: view.repair_progress_label(),
            report,
            clean_visible: view
                .verify
                .report
                .as_ref()
                .is_some_and(verify::ScanReport::is_clean),
            clean_text,
            needs_elevation: view.verify.phase == verify::VerifyPhase::NeedsElevation,
            show_start: view.can_start_verify(),
            show_scanning_controls: view.verify.phase == verify::VerifyPhase::Scanning,
            show_repair: view.can_offer_repair(),
            repair_label: format!("修复 {} 个问题文件", view.repair_issue_count()),
            show_resume: view.can_resume_repair(),
            resume_label: view.repair_continue_label().to_owned(),
            show_repair_controls: matches!(
                view.verify.phase,
                verify::VerifyPhase::Downloading | verify::VerifyPhase::WaitingForExit
            ),
            show_pause_repair: view.verify.phase == verify::VerifyPhase::Downloading,
        };
        let preload = PreloadTaskSnapshot {
            show: view.preload.directory.is_some(),
            phase_label: view.preload_phase_label().to_owned(),
            badge_visible: view.preload.phase != preload::PreloadPhase::Idle,
            versions_label: view.preload_versions_label(),
            notice: view.preload_notice().as_ref().map(Notice::snapshot),
            show_progress: view.preload.progress.is_some()
                && matches!(
                    view.preload.phase,
                    preload::PreloadPhase::Downloading
                        | preload::PreloadPhase::Paused
                        | preload::PreloadPhase::Installing
                        | preload::PreloadPhase::Downloaded
                        | preload::PreloadPhase::ReadyToInstall
                ),
            progress_label: view.preload_progress_label(),
            can_check: view.can_check_preload(),
            can_start_download: view.can_start_preload_download(),
            can_install: view.can_install_preload(),
            can_continue: view.can_continue_preload(),
            continue_label: view.preload_continue_label().to_owned(),
            needs_elevation: view.preload.phase == preload::PreloadPhase::NeedsElevation,
            show_pause: matches!(
                view.preload.phase,
                preload::PreloadPhase::Checking | preload::PreloadPhase::Downloading
            ),
            can_clear: view.can_clear_preload(),
        };
        GameInstallSnapshot {
            available: true,
            primary_action,
            fresh,
            fresh_inline,
            fresh_disclosure,
            update,
            verify,
            preload,
            preload_clearing: self.clearing_preload.get(),
        }
    }

    /// Renders the install task card with progress, destination, and actions.
    pub(crate) fn task_card(self: &Rc<Self>) -> If {
        let enabled = self.desktop.installer().is_some();
        let session = self.clone();
        when(enabled, move || session.game_controls())
    }

    #[expect(
        clippy::too_many_lines,
        reason = "coordinates installed maintenance controls with optional fresh install disclosure"
    )]
    fn game_controls(self: &Rc<Self>) -> View {
        let state = self.state;
        let fresh_open = signal(false);
        let fresh_session = self.clone();
        let update_state = state;
        let verify_state = state;
        let preload_state = state;
        let updater = self.clone();
        let verifier = self.clone();
        let preloader = self.clone();

        let render_fresh_install = move || {
            let picker = fresh_session.clone();
            let starter = fresh_session.clone();
            let pick_weight = fresh_session.clone();
            let install_weight = fresh_session.clone();
            let progress_state = state;
            view()
                .w_full()
                .min_w(px(0.0))
                .gap_2()
                .items_start()
                .child(
                    view()
                        .w_full()
                        .min_w(px(0.0))
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(card_heading("下载国服官服"))
                        .child(tone_badge(
                            move || progress_state.with(InstallView::phase_label),
                            Tone::Neutral,
                        )),
                )
                .child(
                    body_text(move || {
                        let destination = state.with(InstallView::destination);
                        if destination.is_empty() {
                            "尚未选择安装位置".to_owned()
                        } else {
                            destination
                        }
                    })
                    .tabular_nums()
                    .w_full()
                    .min_w(px(0.0))
                    .text_color(INK),
                )
                .child(progress_bar(
                    move || progress_state.with(InstallView::progress_ratio),
                    ProgressTone::Accent,
                    ProgressSize::Regular,
                ))
                .child(meta_text("仅国服官服 · 退出游戏后才应用更新"))
                .child(fresh_session.task_status(true))
                .child(dynamic(move || {
                    state
                        .with(|view| view.notice.clone())
                        .as_ref()
                        .map(notice_banner)
                }))
                .child(
                    view()
                        .w_full()
                        .min_w(px(0.0))
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(when(
                            move || state.with(InstallView::can_pick),
                            move || {
                                let picker = picker.clone();
                                weighted_button(
                                    "game-install-pick",
                                    "选择安装位置",
                                    move || picker.pick(),
                                    pick_weight.is_primary(PrimaryAction::PickInstall),
                                )
                            },
                        ))
                        .child(when(
                            move || {
                                state.with(|view| {
                                    view.parent.is_some()
                                        && !view.phase.has_task()
                                        && view.can_pick()
                                })
                            },
                            move || {
                                let starter = starter.clone();
                                weighted_button(
                                    "game-install-primary",
                                    "开始下载",
                                    move || starter.start(),
                                    install_weight.is_primary(PrimaryAction::Install),
                                )
                            },
                        )),
                )
        };

        card_surface()
            .test_id("game-install-task-card")
            .items_start()
            .child(when(
                move || {
                    state.with(|view| {
                        view.update.directory.is_none()
                            || view.phase.has_task()
                            || view.phase == InstallPhase::Restored
                    })
                },
                render_fresh_install.clone(),
            ))
            .child(when(
                move || update_state.with(|view| view.update.directory.is_some()),
                move || updater.update_controls(),
            ))
            .child(when(
                move || {
                    update_state.with(|view| {
                        view.verify.directory.is_some() || view.preload.directory.is_some()
                    })
                },
                move || {
                    let verifier = verifier.clone();
                    let preloader = preloader.clone();
                    view()
                        .test_id("game-maintenance-secondary")
                        .w_full()
                        .min_w(px(0.0))
                        .gap_3()
                        .items_start()
                        .child(hairline())
                        .child(
                            view()
                                .w_full()
                                .min_w(px(0.0))
                                .flex_row()
                                .flex_wrap()
                                .items_start()
                                .gap_3()
                                .child(view().flex_1().min_w(px(220.0)).child(when(
                                    move || {
                                        verify_state.with(|view| view.verify.directory.is_some())
                                    },
                                    move || verifier.verify_controls(),
                                )))
                                .child(view().flex_1().min_w(px(220.0)).child(when(
                                    move || {
                                        preload_state.with(|view| view.preload.directory.is_some())
                                    },
                                    move || preloader.preload_controls(),
                                ))),
                        )
                },
            ))
            .child(when(
                move || {
                    state.with(|view| {
                        view.update.directory.is_some()
                            && !view.phase.has_task()
                            && view.phase != InstallPhase::Restored
                    })
                },
                move || {
                    let render_fresh = render_fresh_install.clone();
                    disclosure_section_with(
                        DisclosureProps {
                            toggle_test_id: "game-install-fresh-toggle",
                            content_test_id: "game-install-fresh-content",
                            title: "全新下载安装".into(),
                            summary: Some("选择新目录下载国服官服".into()),
                            default_open: false,
                        },
                        fresh_open,
                        render_fresh,
                    )
                },
            ))
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one card spans scan state, issue list, and repair actions"
    )]
    fn verify_controls(self: &Rc<Self>) -> View {
        let state = self.state;
        let scanner = self.clone();
        let scan_pauser = self.clone();
        let scan_canceller = self.clone();
        let repairer = self.clone();
        let repair_resumer = self.clone();
        let repair_pauser = self.clone();
        let repair_canceller = self.clone();
        let elevation = self.clone();
        let scan_weight = self.clone();
        let repair_weight = self.clone();
        let resume_weight = self.clone();
        let badge_state = state;
        let notice_state = state;
        let scan_progress_state = state;
        let repair_progress_state = state;
        let report_state = state;
        let clean_state = state;
        let issues_open = signal(false);
        view()
            .test_id("game-verify-task-card")
            .w_full()
            .min_w(px(0.0))
            .gap_2()
            .items_start()
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(item_title("校验并修复游戏文件"))
                    .child(when(
                        move || {
                            badge_state.with(|view| view.verify.phase != verify::VerifyPhase::Idle)
                        },
                        move || {
                            tone_badge(
                                move || badge_state.with(InstallView::verify_phase_label),
                                Tone::Neutral,
                            )
                            .test_id("game-verify-badge")
                        },
                    )),
            )
            .child(dynamic(move || {
                notice_state
                    .with(InstallView::verify_notice)
                    .as_ref()
                    .map(notice_banner)
            }))
            .child(when(
                move || {
                    scan_progress_state.with(|view| {
                        view.verify.progress.is_some()
                            && matches!(
                                view.verify.phase,
                                verify::VerifyPhase::Scanning | verify::VerifyPhase::Pausing
                            )
                    })
                },
                move || {
                    control_text(move || scan_progress_state.with(InstallView::scan_progress_label))
                        .tabular_nums()
                },
            ))
            .child(when(
                move || {
                    repair_progress_state.with(|view| {
                        view.verify.repair_progress.is_some()
                            && matches!(
                                view.verify.phase,
                                verify::VerifyPhase::Downloading
                                    | verify::VerifyPhase::Applying
                                    | verify::VerifyPhase::Verifying
                            )
                    })
                },
                move || {
                    control_text(move || {
                        repair_progress_state.with(InstallView::repair_progress_label)
                    })
                    .tabular_nums()
                },
            ))
            .child(when(
                move || {
                    report_state.with(|view| {
                        view.verify
                            .report
                            .as_ref()
                            .is_some_and(|report| !report.is_clean())
                    })
                },
                move || {
                    let report = report_state
                        .with_untracked(|view| view.verify.report.clone())
                        .unwrap_or_else(|| verify::ScanReport::build("", 0, Vec::new()));
                    let summary: SharedString = report.summary().into();
                    disclosure_section_with(
                        DisclosureProps {
                            toggle_test_id: "game-verify-issues-toggle",
                            content_test_id: "game-verify-issues-content",
                            title: summary,
                            summary: Some("查看问题文件明细".into()),
                            default_open: false,
                        },
                        issues_open,
                        move || {
                            let list = report.issues.iter().take(50).fold(
                                view().w_full().min_w(px(0.0)).gap_1().items_start(),
                                |list, issue| {
                                    list.child(
                                        meta_text(format!(
                                            "{}：{}",
                                            issue.kind.label(),
                                            issue.file.path
                                        ))
                                        .tabular_nums(),
                                    )
                                },
                            );
                            let remainder = report.issue_count().saturating_sub(50);
                            view()
                                .w_full()
                                .min_w(px(0.0))
                                .gap_1()
                                .items_start()
                                .child(list)
                                .child(when(
                                    move || remainder > 0,
                                    move || {
                                        meta_text(format!(
                                            "其余 {remainder} 个问题文件未显示，可直接修复"
                                        ))
                                        .tabular_nums()
                                    },
                                ))
                        },
                    )
                },
            ))
            .child(when(
                move || {
                    clean_state.with(|view| {
                        view.verify
                            .report
                            .as_ref()
                            .is_some_and(verify::ScanReport::is_clean)
                    })
                },
                move || {
                    body_text(move || {
                        clean_state.with(|view| {
                            view.verify
                                .report
                                .as_ref()
                                .map_or_else(String::new, |report| {
                                    format!("{}，全部完整，无需修复", report.summary())
                                })
                        })
                    })
                    .tabular_nums()
                    .text_color(INK)
                },
            ))
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(when(
                        move || {
                            state.with(|view| {
                                view.verify.phase == verify::VerifyPhase::NeedsElevation
                            })
                        },
                        move || {
                            elevation.elevation_controls(
                                "game-verify-primary",
                                PrimaryAction::Verify,
                                DirectoryTaskKind::Repair,
                            )
                        },
                    ))
                    .child(when(
                        move || state.with(InstallView::can_start_verify),
                        move || {
                            let scanner = scanner.clone();
                            weighted_button(
                                "game-verify-primary",
                                "开始校验",
                                move || scanner.start_verify(),
                                scan_weight.is_primary(PrimaryAction::Verify),
                            )
                        },
                    ))
                    .child(when(
                        move || {
                            state.with(|view| view.verify.phase == verify::VerifyPhase::Scanning)
                        },
                        move || {
                            let scan_pauser = scan_pauser.clone();
                            let scan_canceller = scan_canceller.clone();
                            view()
                                .flex_row()
                                .flex_wrap()
                                .gap_2()
                                .child(button("暂停校验", move || scan_pauser.pause_verify()))
                                .child(button("取消校验", move || {
                                    scan_canceller.cancel_verify();
                                }))
                        },
                    ))
                    .child(when(
                        move || state.with(InstallView::can_offer_repair),
                        move || {
                            let repairer = repairer.clone();
                            let count = state.with(InstallView::repair_issue_count);
                            weighted_button(
                                "game-verify-primary",
                                format!("修复 {count} 个问题文件"),
                                move || {
                                    repairer.start_repair();
                                },
                                repair_weight.is_primary(PrimaryAction::Verify),
                            )
                        },
                    ))
                    .child(when(
                        move || state.with(InstallView::can_resume_repair),
                        move || {
                            let repair_resumer = repair_resumer.clone();
                            weighted_button(
                                "game-verify-primary",
                                state.with(InstallView::repair_continue_label),
                                move || repair_resumer.start_repair(),
                                resume_weight.is_primary(PrimaryAction::Verify),
                            )
                        },
                    ))
                    .child(when(
                        move || {
                            state.with(|view| {
                                matches!(
                                    view.verify.phase,
                                    verify::VerifyPhase::Downloading
                                        | verify::VerifyPhase::WaitingForExit
                                )
                            })
                        },
                        move || {
                            let repair_pauser = repair_pauser.clone();
                            let repair_canceller = repair_canceller.clone();
                            view()
                                .flex_row()
                                .flex_wrap()
                                .gap_2()
                                .child(when(
                                    move || {
                                        state.with(|view| {
                                            view.verify.phase == verify::VerifyPhase::Downloading
                                        })
                                    },
                                    move || {
                                        let repair_pauser = repair_pauser.clone();
                                        button("暂停修复", move || repair_pauser.pause_repair())
                                    },
                                ))
                                .child(button("取消修复", move || {
                                    repair_canceller.cancel_repair();
                                }))
                        },
                    )),
            )
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one card keeps the update badge, notice, progress, hint, and actions together"
    )]
    fn update_controls(self: &Rc<Self>) -> View {
        let state = self.state;
        let starter = self.clone();
        let continuer = self.clone();
        let pauser = self.clone();
        let elevation = self.clone();
        let start_weight = self.clone();
        let continue_weight = self.clone();
        let badge_state = state;
        let notice_state = state;
        let progress_state = state;
        let hint_state = state;
        let actions = view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(when(
                move || state.with(InstallView::can_offer_update),
                move || {
                    let starter = starter.clone();
                    weighted_button(
                        "game-update-primary",
                        "检查并更新",
                        move || starter.start_update(),
                        start_weight.is_primary(PrimaryAction::Update),
                    )
                },
            ))
            .child(when(
                move || state.with(InstallView::can_continue_update),
                move || {
                    let continuer = continuer.clone();
                    weighted_button(
                        "game-update-primary",
                        state.with(InstallView::update_continue_label),
                        move || continuer.start_update(),
                        continue_weight.is_primary(PrimaryAction::Update),
                    )
                },
            ))
            .child(when(
                move || state.with(|view| view.update.phase == update::UpdatePhase::NeedsElevation),
                move || {
                    elevation.elevation_controls(
                        "game-update-elevation",
                        PrimaryAction::Update,
                        DirectoryTaskKind::Update,
                    )
                },
            ))
            .child(when(
                move || {
                    state.with(|view| {
                        matches!(
                            view.update.phase,
                            update::UpdatePhase::Checking | update::UpdatePhase::Downloading
                        )
                    })
                },
                move || {
                    let pauser = pauser.clone();
                    button("暂停更新", move || pauser.pause_update())
                },
            ));
        view()
            .test_id("game-update-task-card")
            .w_full()
            .min_w(px(0.0))
            .gap_2()
            .items_start()
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(200.0))
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(card_heading("增量更新"))
                            .child(
                                tone_badge(
                                    move || badge_state.with(InstallView::update_phase_label),
                                    Tone::Neutral,
                                )
                                .test_id("game-update-badge"),
                            ),
                    )
                    .child(actions),
            )
            .child(dynamic(move || {
                notice_state
                    .with(InstallView::update_notice)
                    .as_ref()
                    .map(notice_banner)
            }))
            .child(when(
                move || {
                    progress_state.with(|view| {
                        view.update.progress.is_some()
                            && matches!(
                                view.update.phase,
                                update::UpdatePhase::Downloading
                                    | update::UpdatePhase::Paused
                                    | update::UpdatePhase::WaitingForExit
                            )
                    })
                },
                move || {
                    control_text(move || progress_state.with(InstallView::update_progress_label))
                        .tabular_nums()
                },
            ))
            .child(when(
                move || hint_state.with(|view| view.update.offer_full),
                move || {
                    control_text(
                        "增量更新不可用，可使用上方全量下载重新安装最新版本（需选择新的安装位置）",
                    )
                },
            ))
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one card spans discovery versions, staging progress, and actions"
    )]
    fn preload_controls(self: &Rc<Self>) -> View {
        let state = self.state;
        let checker = self.clone();
        let downloader = self.clone();
        let installer = self.clone();
        let continuer = self.clone();
        let pauser = self.clone();
        let clearer = self.clone();
        let elevation = self.clone();
        let clear_state = self.clearing_preload;
        let check_weight = self.clone();
        let download_weight = self.clone();
        let install_weight = self.clone();
        let continue_weight = self.clone();
        let badge_state = state;
        let notice_state = state;
        let versions_state = state;
        let progress_state = state;
        view()
            .test_id("game-preload-task-card")
            .w_full()
            .min_w(px(0.0))
            .gap_2()
            .items_start()
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(item_title("预下载更新"))
                    .child(when(
                        move || {
                            badge_state
                                .with(|view| view.preload.phase != preload::PreloadPhase::Idle)
                        },
                        move || {
                            tone_badge(
                                move || badge_state.with(InstallView::preload_phase_label),
                                Tone::Neutral,
                            )
                            .test_id("game-preload-badge")
                        },
                    )),
            )
            .child(when(
                move || versions_state.with(|view| !view.preload_versions_label().is_empty()),
                move || {
                    body_text(move || versions_state.with(InstallView::preload_versions_label))
                        .tabular_nums()
                        .text_color(INK)
                },
            ))
            .child(dynamic(move || {
                notice_state
                    .with(InstallView::preload_notice)
                    .as_ref()
                    .map(notice_banner)
            }))
            .child(when(
                move || {
                    progress_state.with(|view| {
                        view.preload.progress.is_some()
                            && matches!(
                                view.preload.phase,
                                preload::PreloadPhase::Downloading
                                    | preload::PreloadPhase::Paused
                                    | preload::PreloadPhase::Installing
                                    | preload::PreloadPhase::Downloaded
                                    | preload::PreloadPhase::ReadyToInstall
                            )
                    })
                },
                move || {
                    control_text(move || progress_state.with(InstallView::preload_progress_label))
                        .tabular_nums()
                },
            ))
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(when(
                        move || state.with(InstallView::can_check_preload),
                        move || {
                            let checker = checker.clone();
                            weighted_button(
                                "game-preload-primary",
                                "检查预下载",
                                move || checker.start_preload_check(),
                                check_weight.is_primary(PrimaryAction::Preload),
                            )
                        },
                    ))
                    .child(when(
                        move || state.with(InstallView::can_start_preload_download),
                        move || {
                            let downloader = downloader.clone();
                            weighted_button(
                                "game-preload-primary",
                                "开始预下载",
                                move || {
                                    downloader.start_preload_download();
                                },
                                download_weight.is_primary(PrimaryAction::Preload),
                            )
                        },
                    ))
                    .child(when(
                        move || state.with(InstallView::can_install_preload),
                        move || {
                            let installer = installer.clone();
                            weighted_button(
                                "game-preload-primary",
                                "安装更新",
                                move || {
                                    installer.start_preload_install();
                                },
                                install_weight.is_primary(PrimaryAction::Preload),
                            )
                        },
                    ))
                    .child(when(
                        move || state.with(InstallView::can_continue_preload),
                        move || {
                            let continuer = continuer.clone();
                            weighted_button(
                                "game-preload-primary",
                                state.with(InstallView::preload_continue_label),
                                move || continuer.start_preload_continue(),
                                continue_weight.is_primary(PrimaryAction::Preload),
                            )
                        },
                    ))
                    .child(when(
                        move || {
                            state.with(|view| {
                                view.preload.phase == preload::PreloadPhase::NeedsElevation
                            })
                        },
                        move || {
                            elevation.elevation_controls(
                                "game-preload-elevation",
                                PrimaryAction::Preload,
                                DirectoryTaskKind::Preload,
                            )
                        },
                    ))
                    .child(when(
                        move || {
                            state.with(|view| {
                                matches!(
                                    view.preload.phase,
                                    preload::PreloadPhase::Checking
                                        | preload::PreloadPhase::Downloading
                                )
                            })
                        },
                        move || {
                            let pauser = pauser.clone();
                            button("暂停预下载", move || pauser.pause_preload())
                        },
                    ))
                    .child(when(
                        move || state.with(InstallView::can_clear_preload),
                        move || {
                            let clearer = clearer.clone();
                            let confirming = clearer.confirming_clear_preload;
                            let clearing = clearer.clearing_preload;
                            let handle = clearer.clear_preload_handle;
                            let (clear_button, button_handle) =
                                focusable_button("清理预下载", move |_| {
                                    if !clearing.get_untracked() {
                                        confirming.set(true);
                                    }
                                });
                            handle.set(button_handle);
                            clear_button
                                .test_id("game-preload-clear")
                                .disabled(move || clearing.get())
                                .disabled_style(|style| style.opacity(0.5))
                        },
                    ))
                    .child(when(
                        move || clear_state.get(),
                        move || control_text("正在清理预下载…"),
                    )),
            )
            .child(when(
                {
                    let session = self.clone();
                    move || session.confirming_clear_preload.get()
                },
                {
                    let session = self.clone();
                    move || session.clear_preload_dialog()
                },
            ))
    }

    fn task_status(self: &Rc<Self>, show_reason: bool) -> View {
        let state = self.state;
        let pauser = self.clone();
        let starter = self.clone();
        view()
            .gap_2()
            .items_start()
            .style_when(
                move || state.with(|view| view.phase == InstallPhase::Setup),
                Styled::hidden,
            )
            .child(dynamic(move || {
                let text = state.with(|view| view.phase.message(show_reason).to_owned());
                if text.trim().is_empty() {
                    None
                } else if state.with(|view| matches!(view.phase, InstallPhase::Interrupted(_))) {
                    Some(notice_banner(&danger(text)).into_element())
                } else {
                    Some(control_text(text).tabular_nums().into_element())
                }
            }))
            .child(when(
                move || {
                    state.with(|view| {
                        view.progress.is_some() || view.phase == InstallPhase::Restored
                    })
                },
                move || {
                    control_text(move || state.with(InstallView::progress_label)).tabular_nums()
                },
            ))
            .child(when(
                move || state.with(|view| view.phase == InstallPhase::Downloading),
                move || {
                    let pauser = pauser.clone();
                    button("暂停下载", move || pauser.pause())
                },
            ))
            .child(when(
                move || state.with(InstallView::can_continue),
                move || {
                    let starter = starter.clone();
                    button("继续下载", move || starter.start())
                },
            ))
    }

    fn begin_task(&self, kind: ActiveTaskKind) -> Option<DirectoryTaskControl> {
        let mut active = self.active.borrow_mut();
        if active.is_some() {
            return None;
        }
        let control = DirectoryTaskControl::default();
        *active = Some(ActiveTask {
            kind,
            control: control.clone(),
        });
        Some(control)
    }

    fn is_active(&self, control: &DirectoryTaskControl) -> bool {
        self.active
            .borrow()
            .as_ref()
            .is_some_and(|task| task.control.same(control))
    }

    fn spawn_task(
        self: &Rc<Self>,
        kind: ActiveTaskKind,
        control: DirectoryTaskControl,
        operation: DirectoryTaskOperation,
    ) {
        let poll_session = self.clone();
        let finish_session = self.clone();
        self.owner.run(|| {
            let poll_control = control.clone();
            spawn(async move {
                while !poll_control.is_stopped() {
                    poll_session.sync_task_progress(kind, &poll_control);
                    timer(Duration::from_millis(200)).await;
                }
            });
            spawn(async move {
                let result = operation.await;
                control.pause();
                finish_session.finish_task(kind, &control, result);
            });
        });
    }

    fn sync_task_progress(&self, kind: ActiveTaskKind, control: &DirectoryTaskControl) {
        let stage = control.stage();
        let progress = control.progress();
        let scan = control.scan_progress();
        if stage.is_none() && progress.is_none() && scan.is_none() {
            return;
        }
        self.state.update(|view| match kind {
            ActiveTaskKind::Install => {
                if let Some(progress) = progress {
                    view.progress = Some(progress);
                }
            }
            ActiveTaskKind::Update => {
                if let Some(stage) = stage {
                    view.update.phase = match stage {
                        DirectoryTaskStage::Checking => update::UpdatePhase::Checking,
                        DirectoryTaskStage::Downloading => update::UpdatePhase::Downloading,
                        DirectoryTaskStage::WaitingForExit => update::UpdatePhase::WaitingForExit,
                        DirectoryTaskStage::Applying => update::UpdatePhase::Applying,
                        DirectoryTaskStage::Verifying => update::UpdatePhase::Verifying,
                        DirectoryTaskStage::Scanning => view.update.phase.clone(),
                    };
                }
                if let Some(progress) = progress {
                    view.update.progress = Some(progress);
                }
            }
            ActiveTaskKind::Verify => {
                if let Some(progress) = scan {
                    view.verify.progress = Some(progress);
                }
                if let Some(stage) = stage {
                    view.verify.phase =
                        verify_phase_from_stage(stage).unwrap_or_else(|| view.verify.phase.clone());
                }
            }
            ActiveTaskKind::Repair => {
                if let Some(stage) = stage {
                    view.verify.phase =
                        verify_phase_from_stage(stage).unwrap_or_else(|| view.verify.phase.clone());
                }
                if let Some(progress) = progress {
                    view.verify.repair_progress = Some(progress);
                }
            }
            ActiveTaskKind::Preload(op) => {
                if let Some(stage) = stage {
                    let mapped = if op == PreloadOpKind::Install {
                        Some(match stage {
                            DirectoryTaskStage::WaitingForExit => {
                                preload::PreloadPhase::WaitingForExit
                            }
                            DirectoryTaskStage::Checking
                            | DirectoryTaskStage::Scanning
                            | DirectoryTaskStage::Downloading
                            | DirectoryTaskStage::Applying
                            | DirectoryTaskStage::Verifying => preload::PreloadPhase::Installing,
                        })
                    } else {
                        match stage {
                            DirectoryTaskStage::Checking => Some(preload::PreloadPhase::Checking),
                            DirectoryTaskStage::Downloading => {
                                Some(preload::PreloadPhase::Downloading)
                            }
                            DirectoryTaskStage::Scanning
                            | DirectoryTaskStage::WaitingForExit
                            | DirectoryTaskStage::Applying
                            | DirectoryTaskStage::Verifying => None,
                        }
                    };
                    if let Some(mapped) = mapped {
                        view.preload.phase = mapped;
                    }
                }
                if let Some(progress) = progress {
                    view.preload.progress = Some(progress);
                }
            }
            ActiveTaskKind::ClearPreload => {}
        });
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one settlement dispatches every unified directory-task report"
    )]
    fn finish_task(
        self: &Rc<Self>,
        kind: ActiveTaskKind,
        control: &DirectoryTaskControl,
        result: Result<DirectoryTaskReport, String>,
    ) {
        if self.is_active(control) {
            self.active.replace(None);
        }
        let progress = control.progress();
        let scan = control.scan_progress();
        match kind {
            ActiveTaskKind::Install => {
                let pending =
                    self.desktop.installer().map_or(Ok(None), |installer| {
                        match installer.pending(DirectoryTaskKind::Install) {
                            Ok(Some(PendingDirectoryTask::Install(path))) => Ok(Some(path)),
                            Ok(Some(_) | None) => Ok(None),
                            Err(error) => Err(error),
                        }
                    });
                let outcome: Result<Option<PathBuf>, String> = match result {
                    Ok(DirectoryTaskReport::Install(outcome)) => Ok(outcome),
                    Ok(_) => Err("安装任务返回了意外结果".to_owned()),
                    Err(error) => Err(error),
                };
                let installed = match &outcome {
                    Ok(Some(path)) => Some(path.clone()),
                    _ => None,
                };
                self.state.update(|view| {
                    view.settle(pending, &outcome, progress);
                    if let Some(path) = &installed {
                        view.update.directory = Some(path.clone());
                        view.verify.directory = Some(path.clone());
                        view.preload.directory = Some(path.clone());
                    }
                });
                if let Some(path) = installed {
                    (self.on_installed)(path);
                }
            }
            ActiveTaskKind::Update => {
                let directory = self
                    .state
                    .with_untracked(|view| view.update.directory.clone());
                let result = match result {
                    Ok(DirectoryTaskReport::Update(report)) => Ok(report),
                    Ok(_) => Err("增量更新任务返回了意外结果".into()),
                    Err(error) => Err(error),
                };
                let applied = matches!(result, Ok(update::UpdateReport::Applied { .. }));
                self.state
                    .update(|view| view.update_settle(&result, progress));
                if applied && let Some(directory) = directory {
                    (self.on_installed)(directory);
                }
            }
            ActiveTaskKind::Verify => {
                let result = match result {
                    Ok(DirectoryTaskReport::Verify(report)) => Ok(report),
                    Ok(_) => Err("校验任务返回了意外结果".into()),
                    Err(error) => Err(error),
                };
                self.state.update(|view| view.verify_settle(&result, scan));
            }
            ActiveTaskKind::Repair => {
                let result = match result {
                    Ok(DirectoryTaskReport::Repair(report)) => Ok(report),
                    Ok(_) => Err("修复任务返回了意外结果".into()),
                    Err(error) => Err(error),
                };
                let cancelled_wait = matches!(&result, Ok(verify::RepairReport::WaitingForExit))
                    && control.is_cancelled();
                let mapped;
                let effective = if cancelled_wait {
                    mapped = Ok(verify::RepairReport::Cancelled);
                    &mapped
                } else {
                    &result
                };
                let applied = matches!(
                    effective,
                    Ok(verify::RepairReport::Repaired { recheck, .. }) if recheck.is_clean()
                );
                let directory = self
                    .state
                    .with_untracked(|view| view.verify.directory.clone());
                self.state
                    .update(|view| view.repair_settle(effective, progress));
                if applied && let Some(directory) = directory {
                    (self.on_installed)(directory);
                }
            }
            ActiveTaskKind::Preload(_) => {
                let result = match result {
                    Ok(DirectoryTaskReport::Preload(report)) => Ok(report),
                    Ok(_) => Err("预下载任务返回了意外结果".into()),
                    Err(error) => Err(error),
                };
                let applied = matches!(result, Ok(preload::PreloadReport::Applied { .. }));
                let directory = self
                    .state
                    .with_untracked(|view| view.preload.directory.clone());
                self.state
                    .update(|view| view.preload_settle(&result, progress));
                if applied && let Some(directory) = directory {
                    (self.on_installed)(directory);
                }
            }
            ActiveTaskKind::ClearPreload => {
                self.clearing_preload.set(false);
                self.state.update(|view| match result {
                    Ok(DirectoryTaskReport::Cleared) => {
                        view.preload.phase = preload::PreloadPhase::Idle;
                        view.preload.downloaded = false;
                        view.preload.target = None;
                        view.preload.download_bytes = 0;
                        view.preload.progress = None;
                        view.preload.notice = Some(Notice::success("预下载暂存已清理"));
                    }
                    Ok(_) => {
                        view.preload.notice = Some(danger("清理预下载返回了意外结果"));
                    }
                    Err(error) => {
                        view.preload.notice =
                            Some(danger(format!("清理预下载失败：{error}，暂存仍保留")));
                    }
                });
            }
        }
    }

    fn pause_kind(&self, expected: ActiveTaskKind, make_pausing: impl FnOnce(&mut InstallView)) {
        let active = self.active.borrow();
        let Some(task) = active.as_ref() else {
            return;
        };
        if task.kind != expected {
            return;
        }
        task.control.pause();
        self.state.update(make_pausing);
    }

    fn cancel_kind(&self, expected: ActiveTaskKind) {
        if let Some(task) = self.active.borrow().as_ref()
            && task.kind == expected
        {
            task.control.cancel();
        }
    }

    pub(crate) fn pause(&self) {
        self.pause_kind(ActiveTaskKind::Install, |view| {
            view.phase = InstallPhase::Pausing;
        });
    }

    pub(crate) fn start(self: &Rc<Self>) {
        let Some(installer) = self.desktop.installer() else {
            return;
        };
        let state = self.state;
        let current = state.get_untracked();
        if current.picking {
            return;
        }
        let parent = if current.pending.is_some() {
            None
        } else if let Some(parent) = current.parent {
            Some(parent)
        } else {
            return;
        };
        let Some(control) = self.begin_task(ActiveTaskKind::Install) else {
            return;
        };
        state.update(|view| {
            view.phase = InstallPhase::Downloading;
            view.notice = None;
        });
        let operation = installer.run(DirectoryTaskRequest::Install { parent }, control.clone());
        self.spawn_task(ActiveTaskKind::Install, control, operation);
    }

    pub(crate) fn pause_update(&self) {
        self.pause_kind(ActiveTaskKind::Update, |view| {
            view.update.phase = update::UpdatePhase::Pausing;
        });
    }

    pub(crate) fn start_update(self: &Rc<Self>) {
        let Some(installer) = self.desktop.installer() else {
            return;
        };
        let state = self.state;
        let current = state.get_untracked();
        let Some(directory) = current.update.directory.clone() else {
            return;
        };
        let Some(control) = self.begin_task(ActiveTaskKind::Update) else {
            return;
        };
        state.update(|view| {
            view.update.phase = update::UpdatePhase::Checking;
            view.update.progress = None;
            view.update.notice = None;
            view.update.offer_full = false;
        });
        let operation = installer.run(DirectoryTaskRequest::Update { directory }, control.clone());
        self.spawn_task(ActiveTaskKind::Update, control, operation);
    }

    pub(crate) fn pause_verify(&self) {
        self.pause_kind(ActiveTaskKind::Verify, |view| {
            view.verify.phase = verify::VerifyPhase::Pausing;
        });
    }

    pub(crate) fn cancel_verify(&self) {
        self.cancel_kind(ActiveTaskKind::Verify);
    }

    pub(crate) fn start_verify(self: &Rc<Self>) {
        let Some(installer) = self.desktop.installer() else {
            return;
        };
        let state = self.state;
        let current = state.get_untracked();
        let Some(directory) = current.verify.directory.clone() else {
            return;
        };
        let Some(control) = self.begin_task(ActiveTaskKind::Verify) else {
            return;
        };
        state.update(|view| {
            view.verify.phase = verify::VerifyPhase::Scanning;
            view.verify.progress = None;
            view.verify.notice = None;
            view.verify.resumable = false;
        });
        let operation = installer.run(DirectoryTaskRequest::Verify { directory }, control.clone());
        self.spawn_task(ActiveTaskKind::Verify, control, operation);
    }

    pub(crate) fn pause_repair(&self) {
        self.pause_kind(ActiveTaskKind::Repair, |view| {
            view.verify.phase = verify::VerifyPhase::Pausing;
        });
    }

    pub(crate) fn cancel_repair(&self) {
        self.cancel_kind(ActiveTaskKind::Repair);
    }

    /// Shows the shared elevated-restart actions for one pending task prompt.
    fn elevation_controls(
        self: &Rc<Self>,
        test_id: &'static str,
        action: PrimaryAction,
        kind: DirectoryTaskKind,
    ) -> View {
        let restarter = self.clone();
        let canceller = self.clone();
        let primary = self.is_primary(action);
        view()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .child(weighted_button(
                test_id,
                "以管理员身份重启启动器",
                move || restarter.restart_elevated(),
                primary,
            ))
            .child(button("取消", move || {
                canceller.cancel_pending_elevation(kind);
            }))
    }

    /// Restarts this launcher with administrator rights after saving the task.
    pub(crate) fn restart_elevated(self: &Rc<Self>) {
        let state = self.state;
        match self.desktop.restart_elevated() {
            Ok(()) => state.update(|view| {
                view.set_elevation_notice(Notice::info("正在以管理员身份重启启动器…"));
            }),
            Err(error) => state.update(|view| {
                view.set_elevation_notice(danger(format!(
                    "无法以管理员身份重启启动器：{}",
                    error.message()
                )));
            }),
        }
    }

    /// Drops the saved task after the player declines the elevated restart.
    ///
    /// The task never touched the game files, so clearing it returns the card
    /// to a plain resume state instead of a dead end.
    pub(crate) fn cancel_pending_elevation(self: &Rc<Self>, kind: DirectoryTaskKind) {
        let Some(installer) = self.desktop.installer() else {
            return;
        };
        let state = self.state;
        match installer.discard_pending(kind) {
            Ok(()) => state.update(|view| match kind {
                DirectoryTaskKind::Update => {
                    if view.update.phase == update::UpdatePhase::NeedsElevation {
                        view.update.phase = update::UpdatePhase::Idle;
                        view.update.notice = Some(Notice::info(
                            "已取消管理员权限更新，未修改任何游戏文件，可重新检查并更新",
                        ));
                    }
                }
                DirectoryTaskKind::Repair => {
                    view.verify.phase = verify::VerifyPhase::Cancelled;
                    view.verify.resumable = false;
                    view.verify.notice = Some(Notice::info(
                        "已取消管理员权限修复，未修改任何游戏文件，可重新校验",
                    ));
                }
                DirectoryTaskKind::Preload => {
                    if view.preload.phase == preload::PreloadPhase::NeedsElevation {
                        view.preload.phase = preload::PreloadPhase::Idle;
                        view.preload.notice = Some(Notice::info(
                            "已取消管理员权限预下载，未修改任何游戏文件，可重新检查预下载",
                        ));
                    }
                }
                DirectoryTaskKind::Install => {}
            }),
            Err(error) => state.update(|view| {
                let notice = Some(danger(format!("无法取消待处理任务：{error}")));
                match kind {
                    DirectoryTaskKind::Update => view.update.notice = notice,
                    DirectoryTaskKind::Repair => view.verify.notice = notice,
                    DirectoryTaskKind::Preload => view.preload.notice = notice,
                    DirectoryTaskKind::Install => {}
                }
            }),
        }
    }

    pub(crate) fn start_repair(self: &Rc<Self>) {
        let Some(installer) = self.desktop.installer() else {
            return;
        };
        let state = self.state;
        let current = state.get_untracked();
        let Some(directory) = current.verify.directory.clone() else {
            return;
        };
        let files = match &current.verify.report {
            Some(report) => {
                if report.is_clean() {
                    return;
                }
                match verify::repair_plan(report, &verify::all_issue_paths(report)) {
                    Ok(plan) => plan.files,
                    Err(error) => {
                        state.update(|view| view.verify.notice = Some(danger(error)));
                        return;
                    }
                }
            }
            None => Vec::new(),
        };
        let Some(control) = self.begin_task(ActiveTaskKind::Repair) else {
            return;
        };
        state.update(|view| {
            view.verify.phase = verify::VerifyPhase::Downloading;
            view.verify.repair_progress = None;
            view.verify.notice = None;
        });
        let operation = installer.run(
            DirectoryTaskRequest::Repair { directory, files },
            control.clone(),
        );
        self.spawn_task(ActiveTaskKind::Repair, control, operation);
    }

    pub(crate) fn pause_preload(&self) {
        let active = self.active.borrow();
        let Some(task) = active.as_ref() else {
            return;
        };
        if !matches!(task.kind, ActiveTaskKind::Preload(_)) {
            return;
        }
        task.control.pause();
        self.state
            .update(|view| view.preload.phase = preload::PreloadPhase::Pausing);
    }

    pub(crate) fn start_preload_check(self: &Rc<Self>) {
        self.run_preload(PreloadOpKind::Check, preload::PreloadPhase::Checking);
    }

    pub(crate) fn start_preload_download(self: &Rc<Self>) {
        self.run_preload(PreloadOpKind::Download, preload::PreloadPhase::Downloading);
    }

    pub(crate) fn start_preload_install(self: &Rc<Self>) {
        self.run_preload(PreloadOpKind::Install, preload::PreloadPhase::Installing);
    }

    pub(crate) fn start_preload_continue(self: &Rc<Self>) {
        let current = self.state.get_untracked();
        if current.preload.phase == preload::PreloadPhase::Paused
            || (current.preload.phase == preload::PreloadPhase::Failed
                && !current.preload.downloaded)
        {
            self.start_preload_download();
        } else if current.preload.phase == preload::PreloadPhase::WaitingForExit
            || (current.preload.phase == preload::PreloadPhase::Failed
                && current.preload.downloaded)
        {
            self.start_preload_install();
        }
    }

    fn run_preload(self: &Rc<Self>, kind: PreloadOpKind, initial: preload::PreloadPhase) {
        let Some(installer) = self.desktop.installer() else {
            return;
        };
        let state = self.state;
        let current = state.get_untracked();
        if current.preload_others_block() || current.preload.phase.in_progress() {
            return;
        }
        let Some(directory) = current.preload.directory.clone() else {
            return;
        };
        let active_kind = ActiveTaskKind::Preload(kind);
        let Some(control) = self.begin_task(active_kind) else {
            return;
        };
        state.update(|view| {
            view.preload.phase = initial;
            view.preload.progress = None;
            view.preload.notice = None;
        });
        let request = match kind {
            PreloadOpKind::Check => DirectoryTaskRequest::PreloadCheck { directory },
            PreloadOpKind::Download => DirectoryTaskRequest::PreloadDownload { directory },
            PreloadOpKind::Install => DirectoryTaskRequest::PreloadInstall { directory },
        };
        let operation = installer.run(request, control.clone());
        self.spawn_task(active_kind, control, operation);
    }

    fn cancel_clear_preload(&self) {
        if self.confirming_clear_preload.get_untracked() {
            self.confirming_clear_preload.set(false);
        }
    }

    pub(crate) fn perform_clear_preload(self: &Rc<Self>) {
        self.confirming_clear_preload.set(false);
        self.clear_preload();
    }

    fn clear_preload_dialog(self: &Rc<Self>) -> nsh_core::element::Dialog {
        let cancel = self.clone();
        let accept = self.clone();
        confirm_dialog(
            ConfirmDialogProps {
                dialog_test_id: "game-preload-clear-dialog",
                card_test_id: "game-preload-clear-card",
                body_test_id: "game-preload-clear-body",
                cancel_test_id: "game-preload-clear-cancel",
                accept_test_id: "game-preload-clear-confirm",
                title: "清理预下载暂存？".into(),
                body: "会删除已下载或暂停中的预下载资源，之后需要重新检查并下载；不会删除已安装的游戏文件。".into(),
                cancel_label: "取消".into(),
                accept_label: "清理预下载".into(),
                destructive: true,
                restore_to: self.clear_preload_handle.get_untracked(),
            },
            move || cancel.cancel_clear_preload(),
            move || accept.perform_clear_preload(),
        )
    }

    fn clear_preload(self: &Rc<Self>) {
        let Some(installer) = self.desktop.installer() else {
            return;
        };
        let state = self.state;
        let current = state.get_untracked();
        if !current.can_clear_preload() || self.clearing_preload.get_untracked() {
            return;
        }
        let Some(directory) = current.preload.directory.clone() else {
            return;
        };
        let Some(control) = self.begin_task(ActiveTaskKind::ClearPreload) else {
            return;
        };
        self.clearing_preload.set(true);
        let operation = installer.run(
            DirectoryTaskRequest::PreloadClear { directory },
            control.clone(),
        );
        self.spawn_task(ActiveTaskKind::ClearPreload, control, operation);
    }

    pub(crate) fn pick(&self) {
        let state = self.state;
        if !state.with_untracked(InstallView::can_pick) {
            return;
        }
        state.update(|view| view.picking = true);
        let choice = self.desktop.pick_directory(DirectoryPurpose::InstallParent);
        self.owner.run(|| {
            spawn(async move {
                let result = choice.await;
                state.update(|view| {
                    view.picking = false;
                    match result {
                        Ok(Some(path)) => {
                            view.parent = Some(path);
                            view.phase = InstallPhase::Setup;
                            view.progress = None;
                            view.notice = None;
                        }
                        Ok(None) => {}
                        Err(error) => {
                            view.notice = Some(danger(format!("无法选择安装位置：{error}")));
                        }
                    }
                });
            })
        });
    }
}

/// Formats a byte count with the largest readable unit for player-facing labels.
fn format_bytes(bytes: u64) -> String {
    const KILOBYTE: u64 = 1024;
    const MEGABYTE: u64 = 1024 * 1024;
    const GIGABYTE: u64 = 1024 * 1024 * 1024;
    #[expect(
        clippy::cast_precision_loss,
        reason = "文件大小仅用于展示一位小数的 MB/GB 文本"
    )]
    let scaled = |unit: u64| bytes as f64 / unit as f64;
    if bytes >= GIGABYTE {
        format!("{:.1} GB", scaled(GIGABYTE))
    } else if bytes >= MEGABYTE {
        format!("{:.1} MB", scaled(MEGABYTE))
    } else if bytes >= KILOBYTE {
        format!("{:.0} KB", scaled(KILOBYTE))
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn progress(written: u64, total: u64) -> Progress {
        Progress { written, total }
    }

    #[test]
    fn install_phases_distinguish_running_from_resumable_tasks() {
        assert!(!InstallPhase::Setup.in_progress());
        assert!(!InstallPhase::Setup.has_task());
        for phase in [InstallPhase::Downloading, InstallPhase::Pausing] {
            assert!(phase.in_progress());
            assert!(phase.has_task());
            assert!(!phase.can_continue());
        }
        for phase in [
            InstallPhase::Paused,
            InstallPhase::Interrupted("网络断开".into()),
            InstallPhase::Restored,
        ] {
            assert!(!phase.in_progress());
            assert!(phase.can_continue());
            assert!(phase.has_task());
        }
        assert!(!InstallPhase::Complete.has_task());
        assert!(!InstallPhase::Complete.can_continue());
    }

    #[test]
    fn a_paused_download_keeps_progress_and_waits_for_manual_continue() {
        let mut view = InstallView {
            parent: Some(PathBuf::from(r"D:\games")),
            phase: InstallPhase::Downloading,
            progress: Some(progress(40, 100)),
            ..InstallView::default()
        };
        assert!(!view.can_pick());
        view.settle(Ok(None), &Ok(None), Some(progress(40, 100)));
        assert_eq!(view.phase, InstallPhase::Paused);
        assert_eq!(view.phase_label(), "已暂停");
        assert_eq!(view.progress_label(), "已写入 40%（40 B / 100 B）");
        assert!(view.can_continue());
    }

    #[test]
    fn a_restored_task_shows_the_pending_destination_without_progress() {
        let view = InstallView {
            pending: Some(PathBuf::from(r"D:\games\Genshin Impact Game")),
            phase: InstallPhase::Restored,
            ..InstallView::default()
        };
        assert!(view.can_continue());
        assert!(!view.can_pick());
        assert_eq!(view.sidebar_label(), "下载待继续");
        assert_eq!(view.progress_label(), "继续下载后将校验已下载的进度");
        assert_eq!(
            view.destination(),
            r"安装目录：D:\games\Genshin Impact Game"
        );
        assert_eq!(view.notice_or_boundary(), "有未完成的安装，等待手动继续");
    }

    #[test]
    fn an_interrupted_download_keeps_the_reason_for_the_task_page() {
        let mut view = InstallView {
            parent: Some(PathBuf::from(r"D:\games")),
            phase: InstallPhase::Downloading,
            ..InstallView::default()
        };
        view.settle(Ok(None), &Err("下载连接断开".into()), None);
        assert_eq!(
            view.phase,
            InstallPhase::Interrupted("下载或安装失败：下载连接断开".into())
        );
        assert!(view.can_continue());
        assert_eq!(view.sidebar_label(), "下载中断 · 查看原因");
        assert_eq!(
            view.phase.message(false),
            "下载中断，请前往游戏管理查看原因"
        );
        assert_eq!(view.notice_or_boundary(), "下载或安装失败：下载连接断开");
    }

    #[test]
    fn a_completed_install_clears_the_task_and_pending_destination() {
        let directory = PathBuf::from(r"D:\games\Genshin Impact Game");
        let mut view = InstallView {
            parent: Some(PathBuf::from(r"D:\games")),
            pending: Some(directory.clone()),
            phase: InstallPhase::Downloading,
            progress: Some(progress(100, 100)),
            ..InstallView::default()
        };
        view.settle(Ok(None), &Ok(Some(directory)), Some(progress(100, 100)));
        assert_eq!(view.phase, InstallPhase::Complete);
        assert_eq!(view.phase_label(), "已完成");
        assert_eq!(view.parent, None);
        assert_eq!(view.pending, None);
        assert_eq!(view.progress, None);
        assert!(!view.phase.has_task());
    }

    #[test]
    fn a_journal_read_error_keeps_the_previous_pending_destination() {
        let pending = PathBuf::from(r"D:\games\Genshin Impact Game");
        let mut view = InstallView {
            pending: Some(pending.clone()),
            phase: InstallPhase::Downloading,
            ..InstallView::default()
        };
        view.settle(Err("损坏的任务记录".into()), &Ok(None), None);
        assert_eq!(view.pending, Some(pending));
        assert_eq!(view.phase, InstallPhase::Paused);
    }

    #[test]
    fn progress_percent_never_divides_by_zero() {
        assert_eq!(progress(40, 100).percent(), 40);
        assert_eq!(progress(1, 0).percent(), 0);
        assert_eq!(progress(0, 0).percent(), 0);
    }

    fn update_view() -> InstallView {
        InstallView {
            update: UpdateView {
                directory: Some(PathBuf::from(r"D:\games\Genshin Impact Game")),
                ..UpdateView::default()
            },
            ..InstallView::default()
        }
    }

    #[test]
    fn a_full_only_result_explains_the_fallback_and_keeps_full_install_available() {
        let mut view = update_view();
        assert!(view.can_offer_update());
        view.update_settle(
            &Ok(update::UpdateReport::FullOnly {
                current: "7.2.0".into(),
                target: "7.3.0".into(),
                reason: "官方没有当前版本到最新版本的增量包，只能全量下载".into(),
            }),
            None,
        );
        assert_eq!(view.update.phase, update::UpdatePhase::Idle);
        assert!(view.update.offer_full);
        assert!(view.can_offer_update());
        assert!(view.update_notice_or_default().contains("只能全量下载"));
        assert_eq!(view.update_phase_label(), "尚未检查");
    }

    #[test]
    fn waiting_for_exit_and_paused_updates_stay_resumable_but_never_complete() {
        let mut view = update_view();
        view.update_settle(
            &Ok(update::UpdateReport::Paused),
            Some(update::UpdateProgress {
                written: 40,
                total: 100,
            }),
        );
        assert_eq!(view.update.phase, update::UpdatePhase::Paused);
        assert!(view.can_continue_update());
        assert!(!view.can_offer_update());
        assert_eq!(view.update_progress_label(), "已下载 40%（40 B / 100 B）");
        assert_eq!(view.update_continue_label(), "继续下载更新");

        view.update_settle(&Ok(update::UpdateReport::WaitingForExit), None);
        assert_eq!(view.update.phase, update::UpdatePhase::WaitingForExit);
        assert!(view.can_continue_update());
        assert_eq!(view.update_continue_label(), "继续应用更新");
        assert!(view.update_notice_or_default().contains("退出游戏后"));
        assert_eq!(view.sidebar_label(), "等待退出游戏 · 40%");
    }

    #[test]
    fn only_a_verified_apply_marks_the_update_complete() {
        let mut view = update_view();
        view.update_settle(
            &Ok(update::UpdateReport::Applied {
                target: "7.3.0".into(),
            }),
            None,
        );
        assert_eq!(view.update.phase, update::UpdatePhase::Complete);
        assert_eq!(view.update_notice_or_default(), "已更新到 7.3.0");

        let mut view = update_view();
        view.update_settle(
            &Ok(update::UpdateReport::Failed {
                error: "写入后的文件校验失败：a.bin".into(),
                rollback: update::RollbackReport::RolledBack,
            }),
            None,
        );
        assert_eq!(view.update.phase, update::UpdatePhase::Failed);
        assert_ne!(view.update.phase, update::UpdatePhase::Complete);
        assert!(
            view.update_notice_or_default()
                .contains("已回退到更新前状态")
        );
        assert!(view.can_continue_update());

        let mut view = update_view();
        view.update_settle(
            &Ok(update::UpdateReport::Failed {
                error: "中断".into(),
                rollback: update::RollbackReport::ManualRepair("备份在 D:\\stage".into()),
            }),
            None,
        );
        assert_eq!(view.update_phase_label(), "已失败");
        assert!(view.update_notice_or_default().contains("备份在 D:\\stage"));

        let mut view = update_view();
        view.update_settle(&Err("无法下载官方资源".into()), None);
        assert_eq!(view.update.phase, update::UpdatePhase::Failed);
        assert!(view.update_notice_or_default().contains("未完成更新"));
    }

    #[test]
    fn an_update_needing_elevation_shows_the_restart_prompt_instead_of_actions() {
        let mut view = update_view();
        view.update_settle(
            &Ok(update::UpdateReport::NeedsElevation {
                directory: PathBuf::from(r"D:\games\Genshin Impact Game"),
            }),
            None,
        );
        assert_eq!(view.update.phase, update::UpdatePhase::NeedsElevation);
        assert_eq!(view.update_phase_label(), "需要管理员权限");
        assert!(!view.can_offer_update());
        assert!(!view.can_continue_update());
        assert_eq!(view.primary_action(), Some(PrimaryAction::Update));
        assert_eq!(view.sidebar_label(), "更新需要管理员权限 · 查看原因");
        assert!(view.update_notice_or_default().contains("需要管理员权限"));
    }

    #[test]
    fn idle_configured_directory_prefers_update_as_the_only_primary_action() {
        let directory = PathBuf::from(r"D:\games\Genshin Impact Game");
        let mut view = InstallView::default();
        view.update.directory = Some(directory.clone());
        view.verify.directory = Some(directory.clone());
        view.preload.directory = Some(directory);
        assert_eq!(view.primary_action(), Some(PrimaryAction::Update));
    }

    #[test]
    fn unconfigured_install_offers_one_pick_primary_action() {
        let view = InstallView::default();
        assert_eq!(view.primary_action(), Some(PrimaryAction::PickInstall));
        let chosen = InstallView {
            parent: Some(PathBuf::from(r"D:\Games")),
            ..InstallView::default()
        };
        assert_eq!(chosen.primary_action(), Some(PrimaryAction::Install));
    }

    #[test]
    fn an_up_to_date_result_is_complete_without_a_task() {
        let mut view = update_view();
        view.update_settle(
            &Ok(update::UpdateReport::UpToDate {
                current: "7.3.0".into(),
                target: "7.3.0".into(),
            }),
            None,
        );
        assert_eq!(view.update.phase, update::UpdatePhase::Complete);
        assert!(!view.update.phase.has_task());
        assert_eq!(view.update_notice_or_default(), "已是最新版本 7.3.0");
        assert!(!view.has_sidebar_task());
    }

    fn verify_view() -> InstallView {
        InstallView {
            verify: VerifyView {
                directory: Some(PathBuf::from(r"D:\games\Genshin Impact Game")),
                ..VerifyView::default()
            },
            ..InstallView::default()
        }
    }

    fn scanned_report(clean: bool) -> verify::ScanReport {
        if clean {
            verify::ScanReport::build("7.2.0", 2, Vec::new())
        } else {
            verify::ScanReport::build(
                "7.2.0",
                4,
                vec![
                    verify::Issue {
                        file: verify::ExpectedFile {
                            category: "game".into(),
                            path: "missing.bin".into(),
                            size: 10,
                            md5: "0".repeat(32),
                        },
                        kind: verify::IssueKind::Missing,
                    },
                    verify::Issue {
                        file: verify::ExpectedFile {
                            category: "game".into(),
                            path: "data.bin".into(),
                            size: 10,
                            md5: "1".repeat(32),
                        },
                        kind: verify::IssueKind::HashMismatch {
                            expected: "1".repeat(32),
                            actual: "2".repeat(32),
                        },
                    },
                ],
            )
        }
    }

    #[test]
    fn a_scan_with_issues_offers_repair_and_stores_the_report() {
        let mut view = verify_view();
        assert!(view.can_start_verify());
        view.verify_settle(
            &Ok(verify::VerifyReport::Scanned(scanned_report(false))),
            Some(verify::VerifyProgress {
                checked: 4,
                total: 4,
            }),
        );
        assert_eq!(view.verify.phase, verify::VerifyPhase::Complete);
        assert_eq!(view.verify_phase_label(), "已完成");
        assert!(view.can_offer_repair());
        assert!(view.can_start_verify());
        assert_eq!(view.repair_issue_count(), 2);
        assert!(
            view.verify_notice_or_default()
                .contains("发现 2 个问题文件")
        );
        assert_eq!(view.scan_progress_label(), "已校验 100%（4 / 4 个文件）");
    }

    #[test]
    fn a_clean_scan_says_no_repair_is_needed() {
        let mut view = verify_view();
        view.verify_settle(
            &Ok(verify::VerifyReport::Scanned(scanned_report(true))),
            None,
        );
        assert_eq!(view.verify.phase, verify::VerifyPhase::Complete);
        assert!(!view.can_offer_repair());
        assert!(view.verify_notice_or_default().contains("无需修复"));
        assert!(view.can_start_verify());
    }

    #[test]
    fn paused_cancelled_and_mismatched_scans_never_complete() {
        let mut view = verify_view();
        view.verify_settle(&Ok(verify::VerifyReport::Paused), None);
        assert_eq!(view.verify.phase, verify::VerifyPhase::Paused);
        assert_ne!(view.verify.phase, verify::VerifyPhase::Complete);
        assert!(view.verify_notice_or_default().contains("已暂停"));
        assert!(view.can_start_verify());

        let mut view = verify_view();
        view.verify_settle(&Ok(verify::VerifyReport::Cancelled), None);
        assert_eq!(view.verify.phase, verify::VerifyPhase::Cancelled);
        assert!(view.verify_notice_or_default().contains("已取消"));
        assert!(!view.verify.phase.has_task());

        let mut view = verify_view();
        view.verify_settle(
            &Ok(verify::VerifyReport::VersionMismatch {
                current: "7.1.0".into(),
                target: "7.2.0".into(),
            }),
            None,
        );
        assert_eq!(view.verify.phase, verify::VerifyPhase::Failed);
        assert!(view.verify_notice_or_default().contains("7.1.0"));
        assert!(view.verify_notice_or_default().contains("请先更新"));

        let mut view = verify_view();
        view.verify_settle(&Err("无法下载官方清单".into()), None);
        assert_eq!(view.verify.phase, verify::VerifyPhase::Failed);
        assert!(view.verify_notice_or_default().contains("未完成校验"));
    }

    #[test]
    fn only_a_repaired_report_with_a_clean_recheck_completes() {
        let mut view = verify_view();
        view.verify_settle(
            &Ok(verify::VerifyReport::Scanned(scanned_report(false))),
            None,
        );
        view.repair_settle(
            &Ok(verify::RepairReport::Repaired {
                target: "7.2.0".into(),
                repaired: 2,
                recheck: scanned_report(true),
            }),
            Some(verify::RepairProgress {
                written: 20,
                total: 20,
            }),
        );
        assert_eq!(view.verify.phase, verify::VerifyPhase::Complete);
        assert!(
            view.verify
                .report
                .as_ref()
                .is_some_and(verify::ScanReport::is_clean)
        );
        assert!(view.verify_notice_or_default().contains("重新校验全部通过"));
        assert_eq!(view.repair_progress_label(), "已下载 100%（20 B / 20 B）");

        // A repaired report whose recheck still lists issues must not complete.
        let mut view = verify_view();
        view.repair_settle(
            &Ok(verify::RepairReport::Repaired {
                target: "7.2.0".into(),
                repaired: 1,
                recheck: scanned_report(false),
            }),
            None,
        );
        assert_eq!(view.verify.phase, verify::VerifyPhase::Failed);
        assert_ne!(view.verify.phase, verify::VerifyPhase::Complete);
    }

    #[test]
    fn failed_repairs_stay_visible_and_rolled_back_ones_can_retry() {
        let mut view = verify_view();
        view.verify_settle(
            &Ok(verify::VerifyReport::Scanned(scanned_report(false))),
            None,
        );
        view.repair_settle(
            &Ok(verify::RepairReport::Failed {
                error: "写入后的文件校验失败：data.bin".into(),
                rollback: update::RollbackReport::RolledBack,
            }),
            None,
        );
        assert_eq!(view.verify.phase, verify::VerifyPhase::Failed);
        assert!(
            view.verify_notice_or_default()
                .contains("已回退到修复前状态")
        );
        assert!(view.can_offer_repair());
        assert!(!view.can_resume_repair());

        let mut view = verify_view();
        view.repair_settle(
            &Ok(verify::RepairReport::Failed {
                error: "回退失败".into(),
                rollback: update::RollbackReport::ManualRepair("备份在 D:\\stage".into()),
            }),
            None,
        );
        assert_eq!(view.verify_phase_label(), "已失败");
        assert!(view.verify_notice_or_default().contains("备份在 D:\\stage"));
        assert!(view.can_resume_repair());
        assert_eq!(view.repair_continue_label(), "重新修复");
        // A failed repair must never pin the card: verification is still offered.
        assert!(view.can_start_verify());
    }

    #[test]
    fn a_repair_that_stopped_before_writing_offers_a_new_scan() {
        let mut view = verify_view();
        view.verify_settle(
            &Ok(verify::VerifyReport::Scanned(scanned_report(false))),
            None,
        );
        view.repair_settle(&Err("无法创建修复暂存目录：拒绝访问".into()), None);
        assert_eq!(view.verify.phase, verify::VerifyPhase::Failed);
        assert!(!view.verify.resumable);
        assert!(!view.can_resume_repair());
        assert!(view.can_start_verify());
        assert!(view.can_offer_repair());
        assert!(view.verify_notice_or_default().contains("可重新校验"));
    }

    #[test]
    fn needing_elevation_shows_the_restart_prompt_instead_of_repair_actions() {
        let mut view = verify_view();
        view.verify_settle(
            &Ok(verify::VerifyReport::Scanned(scanned_report(false))),
            None,
        );
        view.repair_settle(
            &Ok(verify::RepairReport::NeedsElevation {
                directory: PathBuf::from(r"C:\Program Files\Genshin Impact\Genshin Impact Game"),
                target: "7.2.0".into(),
            }),
            None,
        );
        assert_eq!(view.verify.phase, verify::VerifyPhase::NeedsElevation);
        assert!(view.verify.phase.has_task());
        assert!(!view.verify.resumable);
        assert!(!view.can_start_verify());
        assert!(!view.can_offer_repair());
        assert!(!view.can_resume_repair());
        assert_eq!(view.verify_phase_label(), "需要管理员权限");
        assert_eq!(view.sidebar_label(), "修复需要管理员权限 · 查看原因");
        assert!(
            view.verify_notice_or_default()
                .contains("当前游戏目录需要管理员权限才能修复")
        );
    }

    #[test]
    fn paused_and_waiting_repairs_stay_resumable() {
        let mut view = verify_view();
        view.repair_settle(&Ok(verify::RepairReport::Paused), None);
        assert_eq!(view.verify.phase, verify::VerifyPhase::Paused);
        assert!(view.can_resume_repair());
        assert!(!view.can_start_verify());

        let mut view = verify_view();
        view.repair_settle(&Ok(verify::RepairReport::WaitingForExit), None);
        assert!(view.can_resume_repair());
        assert_eq!(view.repair_continue_label(), "继续修复");
        assert!(view.verify_notice_or_default().contains("退出游戏后"));

        let mut view = verify_view();
        view.repair_settle(&Ok(verify::RepairReport::Cancelled), None);
        assert_eq!(view.verify.phase, verify::VerifyPhase::Cancelled);
        assert!(view.can_resume_repair());
    }

    #[test]
    fn verify_progress_appears_in_the_sidebar_label() {
        let mut view = verify_view();
        assert!(!view.has_sidebar_task());
        view.verify.phase = verify::VerifyPhase::Scanning;
        view.verify.progress = Some(verify::VerifyProgress {
            checked: 1,
            total: 4,
        });
        assert!(view.has_sidebar_task());
        assert_eq!(view.sidebar_label(), "校验中 · 25%");
    }

    fn preload_view() -> InstallView {
        InstallView {
            preload: PreloadView {
                directory: Some(PathBuf::from(r"D:\games\Genshin Impact Game")),
                ..PreloadView::default()
            },
            ..InstallView::default()
        }
    }

    #[test]
    fn a_preload_check_stores_versions_without_downloading() {
        let mut view = preload_view();
        assert!(view.can_check_preload());
        view.preload_settle(
            &Ok(preload::PreloadReport::Available {
                current: "7.2.0".into(),
                released: "7.2.0".into(),
                target: "7.3.0".into(),
                download_bytes: 64,
                staged_bytes: 0,
            }),
            None,
        );
        assert_eq!(view.preload.phase, preload::PreloadPhase::Idle);
        assert!(view.can_start_preload_download());
        assert!(!view.preload.downloaded);
        let label = view.preload_versions_label();
        assert!(
            label.contains("当前版本 7.2.0 → 预下载版本 7.3.0"),
            "{label}"
        );
        assert!(label.contains("64 B"), "{label}");
        assert!(view.preload_notice_or_default().contains("不会立即安装"));
    }

    #[test]
    fn a_downloaded_preload_is_staged_but_never_installed() {
        let mut view = preload_view();
        view.preload_settle(
            &Ok(preload::PreloadReport::Downloaded {
                current: "7.2.0".into(),
                target: "7.3.0".into(),
                download_bytes: 64,
            }),
            Some(update::UpdateProgress {
                written: 64,
                total: 64,
            }),
        );
        assert_eq!(view.preload.phase, preload::PreloadPhase::Downloaded);
        assert_ne!(view.preload.phase, preload::PreloadPhase::Applied);
        assert!(view.preload.downloaded);
        assert!(!view.can_install_preload());
        assert!(view.can_clear_preload());
        assert!(view.preload_notice_or_default().contains("尚未安装"));
        assert_eq!(view.sidebar_label(), "预下载已下载，等待发布");
    }

    #[test]
    fn a_released_target_offers_install_only_with_staged_bundles() {
        let mut view = preload_view();
        view.preload_settle(
            &Ok(preload::PreloadReport::ReadyToInstall {
                current: "7.2.0".into(),
                target: "7.3.0".into(),
                download_bytes: 64,
            }),
            None,
        );
        assert_eq!(view.preload.phase, preload::PreloadPhase::ReadyToInstall);
        assert!(view.can_install_preload());
        assert!(view.preload_notice_or_default().contains("复用已下载资源"));

        // Released but nothing staged: the update card owns installing.
        let mut view = preload_view();
        view.preload_settle(
            &Ok(preload::PreloadReport::Released {
                current: "7.2.0".into(),
                target: "7.3.0".into(),
                download_bytes: 64,
                staged_bytes: 0,
            }),
            None,
        );
        assert_eq!(view.preload.phase, preload::PreloadPhase::Idle);
        assert!(!view.can_install_preload());
        assert!(view.preload_notice_or_default().contains("已正式发布"));
    }

    #[test]
    fn only_an_applied_report_completes_a_preload_install() {
        let mut view = preload_view();
        view.preload.downloaded = true;
        view.preload_settle(
            &Ok(preload::PreloadReport::Applied {
                target: "7.3.0".into(),
            }),
            None,
        );
        assert_eq!(view.preload.phase, preload::PreloadPhase::Applied);
        assert_eq!(view.preload_notice_or_default(), "已安装到 7.3.0");
        assert!(!view.preload.phase.has_task());

        let mut view = preload_view();
        view.preload.downloaded = true;
        view.preload_settle(
            &Ok(preload::PreloadReport::Failed {
                error: "写入后的文件校验失败：a.bin".into(),
                rollback: update::RollbackReport::RolledBack,
            }),
            None,
        );
        assert_eq!(view.preload.phase, preload::PreloadPhase::Failed);
        assert_ne!(view.preload.phase, preload::PreloadPhase::Applied);
        assert!(view.can_continue_preload());
        assert_eq!(view.preload_continue_label(), "重试安装");
        assert!(view.preload_notice_or_default().contains("未标记完成"));

        let mut view = preload_view();
        view.preload_settle(&Err("安装位置空间不足".into()), None);
        assert_eq!(view.preload.phase, preload::PreloadPhase::Failed);
        assert_eq!(view.preload_continue_label(), "重新预下载");
    }

    #[test]
    fn expired_preload_offers_cleanup_not_install() {
        let mut view = preload_view();
        view.preload.downloaded = true;
        view.preload_settle(
            &Ok(preload::PreloadReport::Expired {
                target: "7.3.0".into(),
                released: "7.4.0".into(),
            }),
            None,
        );
        assert_eq!(view.preload.phase, preload::PreloadPhase::Expired);
        assert!(!view.can_install_preload());
        assert!(view.can_clear_preload());
        assert!(view.preload_notice_or_default().contains("已过期"));
        assert_eq!(view.sidebar_label(), "预下载已过期 · 查看原因");
    }

    #[test]
    fn a_preload_needing_elevation_shows_the_restart_prompt_instead_of_actions() {
        let mut view = preload_view();
        view.preload_settle(
            &Ok(preload::PreloadReport::NeedsElevation {
                directory: PathBuf::from(r"D:\games\Genshin Impact Game"),
            }),
            None,
        );
        assert_eq!(view.preload.phase, preload::PreloadPhase::NeedsElevation);
        assert_eq!(view.preload_phase_label(), "需要管理员权限");
        assert!(!view.can_check_preload());
        assert!(!view.can_start_preload_download());
        assert_eq!(view.primary_action(), Some(PrimaryAction::Preload));
        assert_eq!(view.sidebar_label(), "预下载需要管理员权限 · 查看原因");
        assert!(view.preload_notice_or_default().contains("需要管理员权限"));
    }

    #[test]
    fn paused_preload_stays_resumable_and_shows_progress() {
        let mut view = preload_view();
        view.preload_settle(
            &Ok(preload::PreloadReport::Paused),
            Some(update::UpdateProgress {
                written: 40,
                total: 100,
            }),
        );
        assert_eq!(view.preload.phase, preload::PreloadPhase::Paused);
        assert!(view.can_continue_preload());
        assert_eq!(view.preload_continue_label(), "继续预下载");
        assert!(!view.can_check_preload());
        assert_eq!(view.preload_progress_label(), "已下载 40%（40 B / 100 B）");
        assert_eq!(view.sidebar_label(), "预下载已暂停 · 40%");
    }

    #[test]
    fn restored_preload_uses_persisted_size_and_hides_unknown_size() {
        let mut view = InstallView::default();
        view.restore_preload(preload::PendingPreload {
            directory: PathBuf::from(r"D:\games\Genshin Impact Game"),
            current: "7.2.0".into(),
            target: "7.3.0".into(),
            downloaded: false,
            download_bytes: 10_200_000_000,
        });
        assert_eq!(view.preload.phase, preload::PreloadPhase::Paused);
        assert!(view.can_continue_preload());
        assert_eq!(
            view.preload_versions_label(),
            "当前版本 7.2.0 → 预下载版本 7.3.0（约 9.5 GB）"
        );

        // An older journal without the field restores as 0; never show "0 B".
        let mut legacy = InstallView::default();
        legacy.restore_preload(preload::PendingPreload {
            directory: PathBuf::from(r"D:\games\Genshin Impact Game"),
            current: "7.2.0".into(),
            target: "7.3.0".into(),
            downloaded: false,
            download_bytes: 0,
        });
        let label = legacy.preload_versions_label();
        assert_eq!(label, "当前版本 7.2.0 → 预下载版本 7.3.0");
        assert!(!label.contains("0 B"), "{label}");
    }

    #[test]
    fn sizes_render_in_readable_units() {
        assert_eq!(format_bytes(40), "40 B");
        assert_eq!(format_bytes(1024), "1 KB");
        assert_eq!(format_bytes(12 * 1024 * 1024), "12.0 MB");
        assert_eq!(format_bytes(3 * 1024 * 1024 * 1024), "3.0 GB");
    }

    type TestCommand = Box<dyn FnOnce()>;

    struct TestHost {
        pending: RefCell<Vec<PendingDirectoryTask>>,
        requests: RefCell<Vec<DirectoryTaskRequest>>,
        results: RefCell<
            std::collections::VecDeque<
                tokio::sync::oneshot::Receiver<Result<DirectoryTaskReport, String>>,
            >,
        >,
        last_control: RefCell<Option<DirectoryTaskControl>>,
        discarded: RefCell<Vec<DirectoryTaskKind>>,
        restarts: Cell<usize>,
        restart_ok: Cell<bool>,
    }

    impl TestHost {
        fn new(pending: Vec<PendingDirectoryTask>) -> Self {
            Self {
                pending: RefCell::new(pending),
                requests: RefCell::new(Vec::new()),
                results: RefCell::new(std::collections::VecDeque::new()),
                last_control: RefCell::new(None),
                discarded: RefCell::new(Vec::new()),
                restarts: Cell::new(0),
                restart_ok: Cell::new(true),
            }
        }

        fn enqueue(&self) -> tokio::sync::oneshot::Sender<Result<DirectoryTaskReport, String>> {
            let (sender, receiver) = tokio::sync::oneshot::channel();
            self.results.borrow_mut().push_back(receiver);
            sender
        }

        fn request_count(&self) -> usize {
            self.requests.borrow().len()
        }

        fn last_control(&self) -> DirectoryTaskControl {
            self.last_control
                .borrow()
                .clone()
                .unwrap_or_else(|| unreachable!("no task control captured"))
        }
    }

    impl DesktopHost for TestHost {
        fn installer(&self) -> Option<&dyn crate::launcher::GameInstaller> {
            Some(self)
        }

        fn restart_elevated(&self) -> Result<(), crate::launcher::ElevatedRestartError> {
            self.restarts.set(self.restarts.get() + 1);
            if self.restart_ok.get() {
                Ok(())
            } else {
                Err(crate::launcher::ElevatedRestartError::Failed(
                    "系统拒绝启动管理员实例".into(),
                ))
            }
        }
    }

    impl crate::launcher::GameInstaller for TestHost {
        fn pending(&self, kind: DirectoryTaskKind) -> Result<Option<PendingDirectoryTask>, String> {
            Ok(self
                .pending
                .borrow()
                .iter()
                .find(|task| task.kind() == kind)
                .cloned())
        }

        fn run(
            &self,
            request: DirectoryTaskRequest,
            control: DirectoryTaskControl,
        ) -> DirectoryTaskOperation {
            self.requests.borrow_mut().push(request);
            self.last_control.replace(Some(control));
            let receiver = self
                .results
                .borrow_mut()
                .pop_front()
                .unwrap_or_else(|| unreachable!("missing test task result"));
            Box::pin(async move {
                receiver
                    .await
                    .map_err(|_| "测试任务结果通道已关闭".to_owned())?
            })
        }

        fn discard_pending(&self, kind: DirectoryTaskKind) -> Result<(), String> {
            self.discarded.borrow_mut().push(kind);
            Ok(())
        }
    }

    thread_local! {
        static PROBE_HOST: RefCell<Option<Rc<TestHost>>> = const { RefCell::new(None) };
        static PROBE_RX: RefCell<Option<tokio::sync::mpsc::UnboundedReceiver<TestCommand>>> =
            const { RefCell::new(None) };
        static PROBE_SESSION: RefCell<Option<Rc<InstallSession>>> = const { RefCell::new(None) };
    }

    #[component]
    fn SessionProbe() -> impl IntoElement {
        let host = PROBE_HOST.with(|slot| slot.borrow().clone());
        let receiver = PROBE_RX.with(|slot| slot.borrow_mut().take());
        let settings = Settings::memory();
        let directory = std::path::Path::new(r"D:\Game\Genshin Impact Game");
        let set = settings.set_default_directory(Some(directory));
        assert!(set.is_ok(), "{set:?}");
        let host = host.unwrap_or_else(|| unreachable!("missing test host"));
        let desktop: Rc<dyn DesktopHost> = host;
        let session = InstallSession::new(desktop, &settings, |_| {});
        PROBE_SESSION.with(|slot| *slot.borrow_mut() = Some(session));
        spawn(async move {
            let Some(mut receiver) = receiver else {
                return;
            };
            while let Some(command) = receiver.recv().await {
                command();
            }
        });
        view()
    }

    struct SessionHarness {
        core: nsh_core::Core<nsh_core::ApproxTextEngine>,
        host: Rc<TestHost>,
        session: Rc<InstallSession>,
        commands: tokio::sync::mpsc::UnboundedSender<TestCommand>,
    }

    impl SessionHarness {
        fn open(pending: Vec<PendingDirectoryTask>) -> Self {
            let host = Rc::new(TestHost::new(pending));
            let (commands, receiver) = tokio::sync::mpsc::unbounded_channel::<TestCommand>();
            PROBE_HOST.with(|slot| *slot.borrow_mut() = Some(host.clone()));
            PROBE_RX.with(|slot| *slot.borrow_mut() = Some(receiver));
            PROBE_SESSION.with(|slot| *slot.borrow_mut() = None);
            let mut core =
                nsh_core::Core::new(nsh_core::ApproxTextEngine, size(px(200.0), px(200.0)));
            core.mount_root(&nsh_core::element::Root::of::<SessionProbe>());
            let _ = core.commit();
            core.run_component_tasks();
            let session = PROBE_SESSION
                .with(|slot| slot.borrow().clone())
                .unwrap_or_else(|| unreachable!("probe did not create a session"));
            Self {
                core,
                host,
                session,
                commands,
            }
        }

        fn run(&mut self, command: impl FnOnce() + 'static) {
            let ran = Rc::new(Cell::new(false));
            let marker = ran.clone();
            let sent = self.commands.send(Box::new(move || {
                command();
                marker.set(true);
            }));
            assert!(sent.is_ok());
            for _ in 0..16 {
                self.core.run_component_tasks();
                if ran.get() {
                    return;
                }
            }
            assert!(ran.get(), "test command did not run");
        }

        fn pump(&mut self) {
            for _ in 0..8 {
                self.core.run_component_tasks();
            }
        }

        fn view(&mut self) -> InstallView {
            let slot = Rc::new(RefCell::new(None));
            let output = slot.clone();
            let session = self.session.clone();
            self.run(move || {
                *output.borrow_mut() = Some(session.state.get_untracked());
            });
            let view = slot.borrow_mut().take();
            view.unwrap_or_else(|| unreachable!("view command produced no snapshot"))
        }
    }

    #[test]
    fn install_session_allows_only_one_active_directory_task() {
        let mut harness = SessionHarness::open(Vec::new());
        let first_result = harness.host.enqueue();
        let second_result = harness.host.enqueue();
        let session = harness.session.clone();
        harness.run(move || session.start_update());
        assert_eq!(harness.host.request_count(), 1);
        assert!(matches!(
            harness.host.requests.borrow().first(),
            Some(DirectoryTaskRequest::Update { .. })
        ));
        assert_eq!(harness.view().update.phase, update::UpdatePhase::Checking);
        assert!(harness.session.active.borrow().is_some());

        // Every other task start is rejected while the update owns the active slot.
        let session = harness.session.clone();
        harness.run(move || session.start_verify());
        let session = harness.session.clone();
        harness.run(move || session.start_preload_check());
        let session = harness.session.clone();
        harness.run(move || session.start_update());
        assert_eq!(harness.host.request_count(), 1);
        assert_eq!(harness.view().update.phase, update::UpdatePhase::Checking);

        assert!(
            first_result
                .send(Ok(DirectoryTaskReport::Update(
                    update::UpdateReport::Paused
                )))
                .is_ok()
        );
        harness.pump();
        assert!(harness.session.active.borrow().is_none());
        assert_eq!(harness.view().update.phase, update::UpdatePhase::Paused);

        let session = harness.session.clone();
        harness.run(move || session.start_verify());
        assert_eq!(harness.host.request_count(), 2);
        assert!(matches!(
            harness.host.requests.borrow().first(),
            Some(DirectoryTaskRequest::Update { .. })
        ));
        assert!(matches!(
            harness.host.requests.borrow().get(1),
            Some(DirectoryTaskRequest::Verify { .. })
        ));
        assert!(
            second_result
                .send(Ok(DirectoryTaskReport::Verify(
                    verify::VerifyReport::Scanned(scanned_report(true))
                )))
                .is_ok()
        );
        harness.pump();
        assert!(harness.session.active.borrow().is_none());
        assert_eq!(harness.view().verify.phase, verify::VerifyPhase::Complete);
    }

    #[test]
    fn install_session_pauses_and_resumes_an_update_task() {
        let mut harness = SessionHarness::open(Vec::new());
        let paused_result = harness.host.enqueue();
        let session = harness.session.clone();
        harness.run(move || session.start_update());
        let control = harness.host.last_control();
        control.report(40, 100);
        std::thread::sleep(Duration::from_millis(220));
        harness.pump();
        assert_eq!(
            harness
                .view()
                .update
                .progress
                .map(DirectoryTaskProgress::percent),
            Some(40)
        );
        let session = harness.session.clone();
        harness.run(move || session.pause_update());
        assert!(control.is_paused());
        assert_eq!(harness.view().update.phase, update::UpdatePhase::Pausing);
        assert!(
            paused_result
                .send(Ok(DirectoryTaskReport::Update(
                    update::UpdateReport::Paused
                )))
                .is_ok()
        );
        harness.pump();
        assert_eq!(harness.view().update.phase, update::UpdatePhase::Paused);
        assert!(harness.view().update.progress.is_some());
        assert!(harness.session.active.borrow().is_none());

        let applied_result = harness.host.enqueue();
        let session = harness.session.clone();
        harness.run(move || session.start_update());
        assert_eq!(harness.host.request_count(), 2);
        assert_eq!(harness.view().update.phase, update::UpdatePhase::Checking);
        assert!(
            applied_result
                .send(Ok(DirectoryTaskReport::Update(
                    update::UpdateReport::Applied {
                        target: "7.3.0".into(),
                    }
                )))
                .is_ok()
        );
        harness.pump();
        assert_eq!(harness.view().update.phase, update::UpdatePhase::Complete);
        assert_eq!(harness.view().update_notice_or_default(), "已更新到 7.3.0");
        assert!(harness.session.active.borrow().is_none());
    }

    #[test]
    fn install_session_cancels_verification_and_waiting_repair() {
        let mut harness = SessionHarness::open(Vec::new());
        let verify_result = harness.host.enqueue();
        let session = harness.session.clone();
        harness.run(move || session.start_verify());
        let control = harness.host.last_control();
        let session = harness.session.clone();
        harness.run(move || session.cancel_verify());
        assert!(control.is_cancelled());
        assert!(control.is_paused());
        assert!(
            verify_result
                .send(Ok(DirectoryTaskReport::Verify(
                    verify::VerifyReport::Cancelled
                )))
                .is_ok()
        );
        harness.pump();
        assert_eq!(harness.view().verify.phase, verify::VerifyPhase::Cancelled);
        assert!(harness.session.active.borrow().is_none());
        assert!(harness.view().can_start_verify());

        let scan_result = harness.host.enqueue();
        let session = harness.session.clone();
        harness.run(move || session.start_verify());
        assert!(
            scan_result
                .send(Ok(DirectoryTaskReport::Verify(
                    verify::VerifyReport::Scanned(scanned_report(false))
                )))
                .is_ok()
        );
        harness.pump();
        assert!(harness.view().can_offer_repair());

        let repair_result = harness.host.enqueue();
        let session = harness.session.clone();
        harness.run(move || session.start_repair());
        let control = harness.host.last_control();
        let session = harness.session.clone();
        harness.run(move || session.cancel_repair());
        assert!(control.is_cancelled());
        assert!(
            repair_result
                .send(Ok(DirectoryTaskReport::Repair(
                    verify::RepairReport::WaitingForExit
                )))
                .is_ok()
        );
        harness.pump();
        assert_eq!(harness.view().verify.phase, verify::VerifyPhase::Cancelled);
        assert!(harness.session.active.borrow().is_none());
    }

    #[test]
    fn install_session_restores_and_cancels_elevation_prompts_for_every_task() {
        let dir = PathBuf::from(r"D:\Game\Genshin Impact Game");
        let pending = vec![
            PendingDirectoryTask::Update(dir.clone()),
            PendingDirectoryTask::Repair(dir.clone()),
            PendingDirectoryTask::Preload(preload::PendingPreload {
                directory: dir.clone(),
                current: "7.2.0".into(),
                target: "7.3.0".into(),
                downloaded: false,
                download_bytes: 100,
            }),
        ];
        let mut harness = SessionHarness::open(pending);
        let view = harness.view();
        assert_eq!(view.update.phase, update::UpdatePhase::Paused);
        assert_eq!(view.verify.phase, verify::VerifyPhase::Paused);
        assert_eq!(view.preload.phase, preload::PreloadPhase::Paused);

        for (report, kind, notice) in [
            (
                DirectoryTaskReport::Update(update::UpdateReport::NeedsElevation {
                    directory: dir.clone(),
                }),
                DirectoryTaskKind::Update,
                "已取消管理员权限更新，未修改任何游戏文件，可重新检查并更新",
            ),
            (
                DirectoryTaskReport::Repair(verify::RepairReport::NeedsElevation {
                    directory: dir.clone(),
                    target: "7.2.0".into(),
                }),
                DirectoryTaskKind::Repair,
                "已取消管理员权限修复，未修改任何游戏文件，可重新校验",
            ),
            (
                DirectoryTaskReport::Preload(preload::PreloadReport::NeedsElevation {
                    directory: dir.clone(),
                }),
                DirectoryTaskKind::Preload,
                "已取消管理员权限预下载，未修改任何游戏文件，可重新检查预下载",
            ),
        ] {
            let result = harness.host.enqueue();
            let session = harness.session.clone();
            harness.run(move || match kind {
                DirectoryTaskKind::Update => session.start_update(),
                DirectoryTaskKind::Repair => session.start_repair(),
                DirectoryTaskKind::Preload => session.start_preload_download(),
                DirectoryTaskKind::Install => {}
            });
            assert!(result.send(Ok(report)).is_ok());
            harness.pump();
            let session = harness.session.clone();
            harness.run(move || session.restart_elevated());
            assert_eq!(
                harness.host.restarts.get(),
                harness.host.discarded.borrow().len() + 1
            );
            assert!(
                harness
                    .view()
                    .notice_for(kind)
                    .contains("正在以管理员身份重启启动器…")
            );
            let session = harness.session.clone();
            harness.run(move || session.cancel_pending_elevation(kind));
            assert_eq!(harness.host.discarded.borrow().last(), Some(&kind));
            assert_eq!(harness.view().notice_for(kind), notice);
        }
    }
}
