//! Connects the launcher UI to resumable installation operations.

use crate::launcher::{
    ACCENT, CONTROL, DesktopHost, DirectoryPurpose, INK, MUTED_INK, button, card_heading,
    card_surface, primary_button,
};
use nsh_core::prelude::*;
use std::{
    cell::RefCell,
    future::Future,
    path::PathBuf,
    pin::Pin,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[cfg(target_os = "windows")]
pub(crate) mod windows;

const DIRECTORY_NAME: &str = "Genshin Impact Game";

/// Resolves to the saved default installation, or to no path after pausing.
pub type InstallOperation = Pin<Box<dyn Future<Output = Result<Option<PathBuf>, String>>>>;

/// Shares pause requests and byte progress with an installation worker.
#[derive(Clone, Default)]
pub struct InstallControl(Arc<Control>);

#[derive(Default)]
struct Control {
    paused: AtomicBool,
    progress: Mutex<Option<Progress>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Progress {
    written: u64,
    total: u64,
}

impl InstallControl {
    fn pause(&self) {
        self.0.paused.store(true, Ordering::Relaxed);
    }

    /// Indicates whether the worker should stop at a recoverable boundary.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.0.paused.load(Ordering::Relaxed)
    }

    /// Reports the verified bytes written and total bytes required.
    pub fn report(&self, written: u64, total: u64) {
        if let Ok(mut progress) = self.0.progress.lock() {
            *progress = Some(Progress { written, total });
        }
    }

    fn progress(&self) -> Option<Progress> {
        self.0.progress.lock().ok().and_then(|progress| *progress)
    }
}

impl Progress {
    fn percent(self) -> u128 {
        (u128::from(self.written) * 100)
            .checked_div(u128::from(self.total))
            .unwrap_or(0)
    }
}

#[derive(Clone, Default, PartialEq)]
struct InstallView {
    parent: Option<PathBuf>,
    pending: Option<PathBuf>,
    picking: bool,
    phase: InstallPhase,
    progress: Option<Progress>,
    notice: Option<String>,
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
    fn sidebar_label(&self) -> String {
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
                "已写入 {}%（{} / {} 字节）",
                progress.percent(),
                progress.written,
                progress.total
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

    fn notice_or_boundary(&self) -> String {
        self.notice.clone().unwrap_or_else(|| {
            if self.phase == InstallPhase::Setup {
                "尚未开始下载".into()
            } else {
                self.phase.message(true).to_owned()
            }
        })
    }

    fn can_continue(&self) -> bool {
        self.phase.can_continue() && !self.picking && self.has_destination()
    }

    fn has_destination(&self) -> bool {
        self.pending.is_some() || self.parent.is_some()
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

pub(crate) struct InstallSession {
    owner: Owner,
    state: Signal<InstallView>,
    active: RefCell<Option<InstallControl>>,
    desktop: Rc<dyn DesktopHost>,
    on_installed: Box<dyn Fn(PathBuf)>,
}

impl InstallSession {
    pub(crate) fn new(
        desktop: Rc<dyn DesktopHost>,
        on_installed: impl Fn(PathBuf) + 'static,
    ) -> Rc<Self> {
        let mut initial = InstallView::default();
        if let Some(installer) = desktop.installer() {
            match installer.pending_install() {
                Ok(Some(path)) => {
                    initial.pending = Some(path);
                    initial.phase = InstallPhase::Restored;
                }
                Ok(None) => {}
                Err(error) => {
                    initial.notice = Some(format!("读取安装任务失败：{error}"));
                }
            }
        }
        let session = Rc::new(Self {
            owner: Owner::current(),
            state: signal(initial),
            active: RefCell::default(),
            desktop,
            on_installed: Box::new(on_installed),
        });
        let cleanup_session = session.clone();
        cleanup(move || {
            if let Some(control) = cleanup_session.active.borrow_mut().take() {
                control.pause();
            }
        });
        session
    }

    pub(crate) fn sidebar_status(&self, open_task: impl Fn() + 'static) -> View {
        let state = self.state;
        view()
            .mt(auto())
            .px_1()
            .py_2()
            .rounded(px(6.0))
            .text_size(px(12.0))
            .role(AccessibilityRole::Button)
            .style_when(
                move || !state.with(|view| view.phase.has_task()),
                Styled::hidden,
            )
            .on_press(open_task)
            .child(text(move || state.with(InstallView::sidebar_label)))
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

    pub(crate) fn can_offer_install(&self) -> bool {
        self.desktop.installer().is_some()
            && self
                .state
                .with(|view| view.can_pick() && !view.phase.has_task())
    }

    /// Renders the install task card with progress, destination, and actions.
    pub(crate) fn task_card(self: &Rc<Self>) -> If {
        let enabled = self.desktop.installer().is_some();
        let session = self.clone();
        when(enabled, move || session.game_controls())
    }

    /// Renders the three status cards below the install task card.
    pub(crate) fn status_cards(self: &Rc<Self>) -> View {
        let state = self.state;
        let (first, second, third) = (state, state, state);
        view()
            .test_id("game-status-cards")
            .w_full()
            .min_w(px(0.0))
            .flex_row()
            .flex_wrap()
            .items_stretch()
            .gap_3()
            .child(
                card_surface()
                    .flex_1()
                    .min_w(px(220.0))
                    .child(card_heading("安装状态"))
                    .child(
                        text(move || first.with(InstallView::phase_label))
                            .text_size(px(14.0))
                            .text_color(INK),
                    )
                    .child(
                        text(move || {
                            first.with(|view| {
                                view.progress.map_or_else(
                                    || view.phase.message(false).to_owned(),
                                    |progress| {
                                        format!(
                                            "已写入 {}%（{} / {} 字节）",
                                            progress.percent(),
                                            progress.written,
                                            progress.total
                                        )
                                    },
                                )
                            })
                        })
                        .text_size(px(12.0))
                        .text_color(MUTED_INK)
                        .tabular_nums(),
                    ),
            )
            .child(
                card_surface()
                    .flex_1()
                    .min_w(px(220.0))
                    .child(card_heading("目标位置"))
                    .child(
                        text(move || {
                            let destination = second.with(InstallView::destination);
                            if destination.is_empty() {
                                "尚未选择安装位置".to_owned()
                            } else {
                                destination
                            }
                        })
                        .w_full()
                        .min_w(px(0.0))
                        .text_size(px(13.0))
                        .text_color(INK),
                    )
                    .child(
                        text("下载完成后会写入默认游戏目录。")
                            .text_size(px(12.0))
                            .text_color(MUTED_INK),
                    ),
            )
            .child(
                card_surface()
                    .flex_1()
                    .min_w(px(220.0))
                    .child(card_heading("系统边界"))
                    .child(
                        text(move || third.with(InstallView::notice_or_boundary))
                            .w_full()
                            .min_w(px(0.0))
                            .text_size(px(13.0))
                            .text_color(INK),
                    )
                    .child(
                        text("仅国服官服 · 不修改游戏文件")
                            .text_size(px(12.0))
                            .text_color(MUTED_INK),
                    ),
            )
    }

    fn game_controls(self: &Rc<Self>) -> View {
        let state = self.state;
        let picker = self.clone();
        let starter = self.clone();
        let progress_state = state;
        card_surface()
            .test_id("game-install-task-card")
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
                    .child(
                        view()
                            .flex_shrink_0()
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded_full()
                            .bg(CONTROL)
                            .child(
                                text(move || progress_state.with(InstallView::phase_label))
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(MUTED_INK),
                            ),
                    ),
            )
            .child(
                text(move || {
                    let destination = state.with(InstallView::destination);
                    if destination.is_empty() {
                        "尚未选择安装位置".to_owned()
                    } else {
                        destination
                    }
                })
                .w_full()
                .min_w(px(0.0))
                .text_size(px(13.0))
                .text_color(INK),
            )
            .child(
                view().w_full().h(px(9.0)).rounded_full().bg(CONTROL).child(
                    view()
                        .h_full()
                        .rounded_full()
                        .bg(ACCENT)
                        .w(move || relative(progress_state.with(InstallView::progress_ratio))),
                ),
            )
            .child(self.task_status(true))
            .child(when(
                move || state.with(|view| view.notice.is_some()),
                move || text(move || state.with(|view| view.notice.clone().unwrap_or_default())),
            ))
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
                            button("选择安装位置", move || picker.pick())
                        },
                    ))
                    .child(when(
                        move || {
                            state.with(|view| {
                                view.parent.is_some() && !view.phase.has_task() && view.can_pick()
                            })
                        },
                        move || {
                            let starter = starter.clone();
                            primary_button("开始下载", move || starter.start())
                        },
                    )),
            )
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
            .child(text(move || {
                state.with(|view| view.phase.message(show_reason).to_owned())
            }))
            .child(when(
                move || {
                    state.with(|view| {
                        view.progress.is_some() || view.phase == InstallPhase::Restored
                    })
                },
                move || text(move || state.with(InstallView::progress_label)),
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

    fn pause(&self) {
        if let Some(control) = self.active.borrow().as_ref() {
            control.pause();
            self.state.update(|view| view.phase = InstallPhase::Pausing);
        }
    }

    fn start(self: &Rc<Self>) {
        let Some(installer) = self.desktop.installer() else {
            return;
        };
        let state = self.state;
        let current = state.get_untracked();
        if current.phase.in_progress() || current.picking {
            return;
        }
        let parent = if current.pending.is_some() {
            None
        } else if let Some(parent) = current.parent {
            Some(parent)
        } else {
            return;
        };
        let control = InstallControl::default();
        self.active.replace(Some(control.clone()));
        state.update(|view| {
            view.phase = InstallPhase::Downloading;
            view.notice = None;
        });
        let operation = installer.install_game(parent, control.clone());
        let session = self.clone();
        self.owner.run(|| {
            let progress_control = control.clone();
            spawn(async move {
                while !progress_control.is_paused() {
                    let next = progress_control.progress();
                    if next.is_some() && state.with_untracked(|view| view.progress != next) {
                        state.update(|view| view.progress = next);
                    }
                    timer(Duration::from_millis(200)).await;
                }
            });
            spawn(async move {
                let result = operation.await;
                control.pause();
                session.finish(&control, result);
            });
        });
    }

    fn finish(&self, control: &InstallControl, result: Result<Option<PathBuf>, String>) {
        let pending = self
            .desktop
            .installer()
            .map_or(Ok(None), crate::launcher::GameInstaller::pending_install);
        self.active.replace(None);
        let progress = control.progress();
        self.state
            .update(|view| view.settle(pending, &result, progress));
        if let Ok(Some(path)) = result {
            (self.on_installed)(path);
        }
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
                            view.notice = Some(format!("无法选择安装位置：{error}"));
                        }
                    }
                });
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(view.progress_label(), "已写入 40%（40 / 100 字节）");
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
}
