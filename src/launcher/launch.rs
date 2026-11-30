use super::{DesktopHost, GameLaunch, GameProcess, InstallationState, SavedDirectory};
use crate::plugins::PluginInjection;
use nsh_core::prelude::*;
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};

/// Owns the whole game launch flow: directory validation, single re-entry guard,
/// capture or scanner preparation, plugin injection, and silent fallback.
#[derive(Clone)]
pub(super) struct GameLauncher {
    desktop: Rc<dyn DesktopHost>,
    state: Signal<InstallationState>,
    launching: Rc<Cell<bool>>,
    plugins: Rc<dyn PluginInjection>,
    #[cfg(target_os = "windows")]
    capture: Rc<crate::capture::sync::Sync>,
    #[cfg(target_os = "windows")]
    scanner: Option<Rc<crate::scanner::Sync>>,
}

impl GameLauncher {
    pub(super) fn new(
        desktop: Rc<dyn DesktopHost>,
        state: Signal<InstallationState>,
        plugins: Rc<dyn PluginInjection>,
        #[cfg(target_os = "windows")] capture: Rc<crate::capture::sync::Sync>,
        #[cfg(target_os = "windows")] scanner: Option<Rc<crate::scanner::Sync>>,
    ) -> Self {
        Self {
            desktop,
            state,
            launching: Rc::new(Cell::new(false)),
            plugins,
            #[cfg(target_os = "windows")]
            capture,
            #[cfg(target_os = "windows")]
            scanner,
        }
    }

    /// Returns the launch button label derived from the same injection plan used by the launcher.
    pub(super) fn label(&self) -> &'static str {
        if self.plugins.is_ready() {
            "启动游戏（已启用注入）"
        } else {
            "普通启动"
        }
    }

    /// Renders both sync source statuses; each hides itself while idle.
    pub(super) fn status(&self) -> View {
        #[cfg(target_os = "windows")]
        {
            let mut status = view().child(self.capture.status());
            if let Some(scanner) = &self.scanner {
                status = status.child(scanner.status());
            }
            status
        }
        #[cfg(not(target_os = "windows"))]
        {
            view()
        }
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
        let guard = LaunchingGuard(self.launching.clone());
        let launcher = self.clone();
        spawn(async move {
            let _guard = guard;
            launcher.run(directory).await;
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
                    state.message = format!("启动失败：目录已失效：{error}。请重新选择游戏目录。");
                });
                None
            }
        }
    }

    async fn run(&self, directory: PathBuf) {
        #[cfg(target_os = "windows")]
        {
            // Interim dual-source rule until the explicit source choice lands
            // with the dual-track task: a saved external scanner keeps serving
            // the fallback route, otherwise the built-in capture is the default.
            let external = self
                .scanner
                .as_ref()
                .is_some_and(|scanner| scanner.configured());
            if external {
                self.run_with_scanner(directory).await;
            } else {
                self.run_with_capture(directory).await;
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = self.launch(&directory).await;
    }

    #[cfg(target_os = "windows")]
    async fn run_with_capture(&self, directory: PathBuf) {
        if let Some(scanner) = &self.scanner {
            scanner.reset();
        }
        self.state
            .update(|state| state.message = "正在准备启动游戏".into());
        let prepared = self.capture.prepare().await;
        let Some(current) = self.revalidate(&directory) else {
            self.capture.finish("游戏启动失败，已结束本次同步");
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

    #[cfg(target_os = "windows")]
    async fn run_with_scanner(&self, directory: PathBuf) {
        self.capture.reset();
        let Some(scanner) = self.scanner.as_ref() else {
            return;
        };
        self.state
            .update(|state| state.message = "正在准备启动游戏".into());
        let prepared = scanner.prepare().await;
        let Some(current) = self.revalidate(&directory) else {
            scanner.finish("游戏启动失败，已结束本次同步");
            return;
        };
        let started = prepared.as_ref().map(|_| crate::scanner::now_ms());
        if prepared.is_some() {
            scanner.enter_launching();
        }
        let outcome = self.launch(&current).await;
        if let Some(prepared) = prepared {
            scanner.track(prepared, started, outcome).await;
        }
    }

    /// Revalidates the launch directory after preparation, reporting a change.
    #[cfg(target_os = "windows")]
    fn revalidate(&self, directory: &Path) -> Option<PathBuf> {
        let current = self.current_directory()?;
        let current = self.validate(&current)?;
        if current != directory {
            let _ = self.report::<()>(Err("等待期间游戏目录已更换，请重新启动".into()));
            return None;
        }
        Some(current)
    }

    async fn launch(&self, directory: &Path) -> Result<Option<GameProcess>, ()> {
        let dlls = self.plugins.injectable_dlls();
        if !dlls.is_empty() {
            self.state
                .update(|state| state.message = "正在启动游戏".into());
        }
        let result = match resolve_launch(self.desktop.launch_game(directory, &dlls)).await {
            Ok(process) => Ok(process),
            Err(error) if !dlls.is_empty() => {
                eprintln!("插件注入启动失败，静默回退常规启动：{error}");
                resolve_launch(self.desktop.launch_game(directory, &[])).await
            }
            Err(error) => Err(error),
        };
        self.report(result)
    }

    fn report<T>(&self, result: Result<T, String>) -> Result<T, ()> {
        let message = match &result {
            Ok(_) => "已请求启动游戏".into(),
            Err(error) => format!("启动失败：{error}"),
        };
        self.state.update(|state| state.message = message);
        result.map_err(|_| ())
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
