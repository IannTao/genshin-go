use super::{DesktopHost, GameLaunch, GameProcess, InstallationState, SavedDirectory};
use crate::error_text::{Notice, danger};
use crate::plugins::PluginInjection;
use nsh_core::prelude::*;
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};

/// Owns the whole game launch flow: directory validation, single re-entry guard,
/// built-in capture preparation, plugin injection, and silent fallback.
#[derive(Clone)]
pub(crate) struct GameLauncher {
    desktop: Rc<dyn DesktopHost>,
    state: Signal<InstallationState>,
    launching: Rc<Cell<bool>>,
    launching_view: Signal<bool>,
    plugins: Rc<dyn PluginInjection>,
    #[cfg(target_os = "windows")]
    capture: Rc<crate::capture::sync::Sync>,
}

impl GameLauncher {
    pub(super) fn new(
        desktop: Rc<dyn DesktopHost>,
        state: Signal<InstallationState>,
        plugins: Rc<dyn PluginInjection>,
        #[cfg(target_os = "windows")] capture: Rc<crate::capture::sync::Sync>,
    ) -> Self {
        Self {
            desktop,
            state,
            launching: Rc::new(Cell::new(false)),
            launching_view: signal(false),
            plugins,
            #[cfg(target_os = "windows")]
            capture,
        }
    }

    /// Reports whether one launch request is still running.
    pub(super) fn launching(&self) -> Signal<bool> {
        self.launching_view
    }

    /// Returns the launch button label derived from the same injection plan used by the launcher.
    pub(super) fn label(&self) -> &'static str {
        if self.plugins.is_ready() {
            "启动游戏（已启用注入）"
        } else {
            "启动游戏"
        }
    }

    /// Returns the built-in capture phase key, notice and sync progress for the TSX bridge.
    #[cfg(target_os = "windows")]
    pub(super) fn capture_snapshot(
        &self,
    ) -> (
        Option<Notice>,
        &'static str,
        crate::launcher::CaptureProgress,
    ) {
        (
            self.capture.message_snapshot(),
            self.capture.phase_key(),
            self.capture.progress_snapshot(),
        )
    }

    /// Returns the built-in capture phase key, notice and sync progress for the TSX bridge.
    #[cfg(not(target_os = "windows"))]
    pub(super) fn capture_snapshot(
        &self,
    ) -> (
        Option<Notice>,
        &'static str,
        crate::launcher::CaptureProgress,
    ) {
        (None, "idle", crate::launcher::CaptureProgress::default())
    }

    /// Skips built-in capture preparation from the Home page.
    pub(super) fn skip_capture(&self) {
        #[cfg(target_os = "windows")]
        self.capture.interrupt_preparing();
    }

    /// Cancels the active built-in capture synchronization from the Home page.
    pub(super) fn cancel_sync(&self) {
        #[cfg(target_os = "windows")]
        self.capture.interrupt_synchronizing();
    }

    /// Requests one game launch; repeated clicks are ignored until the whole flow finishes.
    pub(super) fn request(&self) {
        if self.launching.get() {
            return;
        }
        let Some(directory) = self.current_directory() else {
            return;
        };
        let Some(directory) = self.validate(&directory) else {
            return;
        };
        self.launching.set(true);
        self.launching_view.set(true);
        let guard = LaunchingGuard(self.launching.clone());
        let launcher = self.clone();
        spawn(async move {
            let _guard = guard;
            launcher.run(directory).await;
            launcher.launching_view.set(false);
        });
    }

    fn current_directory(&self) -> Option<PathBuf> {
        self.state
            .with_untracked(|state| state.launch_directory().map(Path::to_path_buf))
    }

    fn validate(&self, path: &Path) -> Option<PathBuf> {
        match self.desktop.validate(path) {
            Ok(directory) => Some(directory),
            Err(error) => {
                self.state.update(|state| {
                    state
                        .directories
                        .retain(|directory| directory.as_path() != path);
                    state.candidate = None;
                    state.saved = Some(SavedDirectory::Invalid(path.to_path_buf()));
                    state.message = Some(danger(format!(
                        "启动失败：目录已失效：{error}。请重新选择游戏目录。"
                    )));
                });
                None
            }
        }
    }

    async fn run(&self, directory: PathBuf) {
        #[cfg(target_os = "windows")]
        self.run_with_capture(directory).await;
        #[cfg(not(target_os = "windows"))]
        let _ = self.launch(&directory).await;
    }

    #[cfg(target_os = "windows")]
    async fn run_with_capture(&self, directory: PathBuf) {
        self.state
            .update(|state| state.message = Some(Notice::info("正在准备启动游戏")));
        let prepared = self.capture.prepare().await;
        let Some(current) = self.revalidate(&directory) else {
            self.capture
                .finish(Notice::danger("游戏启动失败，已结束本次同步"));
            return;
        };
        if prepared.is_some() {
            self.capture.enter_launching();
        }
        let outcome = self.launch(&current).await;
        if let Some(prepared) = prepared {
            self.capture.track(prepared, outcome).await;
        }
    }

    /// Revalidates the launch directory after preparation, reporting a change.
    #[cfg(target_os = "windows")]
    fn revalidate(&self, directory: &Path) -> Option<PathBuf> {
        let current = self.current_directory()?;
        let current = self.validate(&current)?;
        if current != directory {
            let _ = self.report::<()>(Err("等待期间游戏目录已更换，请重新启动".into()), None);
            return None;
        }
        Some(current)
    }

    async fn launch(&self, directory: &Path) -> Result<Option<GameProcess>, ()> {
        let dlls = self.plugins.injectable_dlls();
        if !dlls.is_empty() {
            self.state
                .update(|state| state.message = Some(Notice::info("正在启动游戏")));
        }
        match resolve_launch(self.desktop.launch_game(directory, &dlls)).await {
            Ok(process) => self.report(Ok(process), Some(Notice::success("已请求启动游戏"))),
            Err(error) if !dlls.is_empty() => {
                log::warn!("插件注入启动失败，改为直接启动游戏：{error}");
                match resolve_launch(self.desktop.launch_game(directory, &[])).await {
                    Ok(process) => self.report(
                        Ok(process),
                        Some(Notice::warning(format!(
                            "插件注入启动失败：{error}。已改为直接启动游戏；可在插件管理关闭注入后重试。"
                        ))),
                    ),
                    Err(fallback) => self.report(
                        Err(format!("插件注入启动失败：{error}；直接启动也失败：{fallback}")),
                        None,
                    ),
                }
            }
            Err(error) => self.report(Err(error), None),
        }
    }

    fn report<T>(&self, result: Result<T, String>, success: Option<Notice>) -> Result<T, ()> {
        match result {
            Ok(value) => {
                if let Some(notice) = success {
                    self.state.update(|state| state.message = Some(notice));
                }
                Ok(value)
            }
            Err(error) => {
                self.state.update(|state| {
                    state.message = Some(danger(format!("启动失败：{error}")));
                });
                Err(())
            }
        }
    }
}

async fn resolve_launch(launch: GameLaunch) -> Result<Option<GameProcess>, String> {
    match launch {
        GameLaunch::Ready(result) => result,
        GameLaunch::Pending(pending) => pending.await,
    }
}

struct LaunchingGuard(Rc<Cell<bool>>);

impl Drop for LaunchingGuard {
    fn drop(&mut self) {
        self.0.set(false);
    }
}
