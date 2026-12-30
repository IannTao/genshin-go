mod app_update;
mod bridge;
mod library;
mod preferences;
mod startup;

pub use bridge::NativeSettings;
pub(super) use bridge::{SettingsBridge, mount_notifications};

#[cfg(target_os = "windows")]
use self::app_update::AppUpdateController;
#[cfg(target_os = "windows")]
use self::library::LibraryController;
pub(super) use self::preferences::PreferencesController;
use super::LibraryServices;
#[cfg(target_os = "windows")]
use crate::app_update::AppUpdateService;
use crate::error_text::{Notice, danger, local_db};
use crate::settings::Settings;
use genshin_go_core::local_db::AppDataDir;
use genshin_go_core::settings::{AppUpdateSettings, LauncherSettings, ThemePreference};
use nsh_core::prelude::*;
use std::path::PathBuf;

/// Copyable handle to the shared `settings.json` writer and the UI mirror of its snapshot.
#[derive(Clone, Copy)]
pub(super) struct SettingsStore {
    module: Stored<Settings>,
    settings: Signal<LauncherSettings>,
    data_dir: Signal<Option<PathBuf>>,
    load_notice: Signal<Option<Notice>>,
    save_error: Signal<Option<Notice>>,
}

impl SettingsStore {
    pub(super) fn settings(self) -> LauncherSettings {
        self.settings.get()
    }

    pub(super) fn theme_preference(self) -> ThemePreference {
        self.settings.get().appearance.theme
    }

    /// Reads the application-update preferences without subscribing the caller
    /// to settings changes; startup wiring must not re-render the whole shell.
    pub(super) fn app_update(self) -> AppUpdateSettings {
        self.settings.get_untracked().updates.app
    }

    /// Reads the administrator-launch preference without subscribing the caller
    /// to settings changes; startup wiring runs inside a spawned task.
    pub(super) fn launch_as_admin(self) -> bool {
        self.settings.get_untracked().startup.launch_as_admin
    }

    pub(super) fn sidebar_collapsed(self) -> bool {
        self.settings.get().appearance.sidebar_collapsed
    }

    pub(super) fn data_dir(self) -> Option<PathBuf> {
        self.data_dir.get_untracked()
    }

    pub(super) fn notice(self) -> Option<Notice> {
        self.save_error.get().or_else(|| self.load_notice.get())
    }

    /// Applies a change to the shared settings and persists it.
    ///
    /// The change is applied to the deep module's authoritative snapshot, so a
    /// copy this store read earlier can never overwrite a background write. The
    /// signal is only updated after a successful write, so a failed save leaves
    /// the UI showing the value that is actually on disk.
    pub(super) fn update(self, change: impl FnOnce(&mut LauncherSettings)) -> bool {
        let module = self.module.get();
        match module.update(change) {
            Ok(next) => {
                let stored = self.settings.try_set(next);
                self.save_error.try_set(None);
                stored
            }
            Err(error) => {
                let message = if module.is_read_only() {
                    error
                } else {
                    format!("设置未保存：{error}")
                };
                self.save_error.try_set(Some(danger(message)));
                false
            }
        }
    }
}

/// Owns the shared runtime services and controllers needed by the Settings page.
#[derive(Clone)]
pub(super) struct SettingsRuntime {
    store: SettingsStore,
    preferences: PreferencesController,
    #[cfg(target_os = "windows")]
    update: Option<AppUpdateController>,
    #[cfg(target_os = "windows")]
    library: Option<LibraryController>,
}

impl SettingsRuntime {
    pub(super) fn new(
        settings: &Settings,
        app_data: &Result<AppDataDir, String>,
        library: Option<LibraryServices>,
        revisions: crate::role_data::RoleDataRevisions,
    ) -> Self {
        let (data_dir, notice) = match app_data {
            Ok(directory) => (
                Some(directory.root().to_path_buf()),
                settings
                    .notice_message()
                    .map(|notice| Notice::warning(local_db(&notice))),
            ),
            Err(error) => {
                log::warn!("启动器数据目录不可用：{error}");
                (
                    None,
                    Some(Notice::danger(
                        "无法访问启动器数据目录，设置将不会保存；请检查系统权限后重试。",
                    )),
                )
            }
        };
        let store = SettingsStore {
            module: stored(settings.clone()),
            settings: signal(settings.snapshot()),
            data_dir: signal(data_dir),
            load_notice: signal(notice),
            save_error: signal(None),
        };
        let preferences = PreferencesController::new(store);
        #[cfg(target_os = "windows")]
        {
            Self {
                store,
                preferences,
                update: None,
                library: library.map(|services| LibraryController::new(services, store, revisions)),
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (library, revisions);
            Self { store, preferences }
        }
    }

    /// Attaches the application-update session opened by the shell.
    #[cfg(target_os = "windows")]
    pub(super) fn set_app_update(&mut self, service: Option<AppUpdateService>) {
        self.update = service.map(|service| AppUpdateController::new(service, self.store));
    }

    #[cfg(target_os = "windows")]
    fn update(&self) -> Option<AppUpdateController> {
        self.update.clone()
    }

    pub(super) fn store(&self) -> SettingsStore {
        self.store
    }

    pub(super) fn preferences(&self) -> PreferencesController {
        self.preferences
    }

    /// Returns the loaded encyclopedia pack version for local diagnostics.
    pub(super) fn encyclopedia_version(&self) -> Option<String> {
        #[cfg(target_os = "windows")]
        {
            self.library
                .as_ref()
                .and_then(LibraryController::encyclopedia_version)
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }

    #[cfg(all(target_os = "windows", not(test)))]
    pub(super) fn auto_refresh_if_needed(&self) {
        if let Some(library) = &self.library {
            library.auto_refresh_if_needed();
        }
    }
}

#[cfg(target_os = "windows")]
fn format_time(seconds: u64) -> String {
    let Ok(seconds) = i64::try_from(seconds) else {
        return "未知时间".to_owned();
    };
    chrono::DateTime::from_timestamp(seconds, 0).map_or_else(
        || "未知时间".to_owned(),
        |time| {
            time.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        },
    )
}

#[cfg(target_os = "windows")]
fn format_update_time(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0).map_or_else(
        || "未知时间".to_owned(),
        |time| {
            time.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        },
    )
}

fn format_megabytes(bytes: u64) -> String {
    #[expect(
        clippy::cast_precision_loss,
        reason = "缓存用量仅用于展示一位小数的 MB 文本"
    )]
    let megabytes = bytes as f64 / megabyte() as f64;
    if megabytes < 10.0 {
        format!("{megabytes:.1} MB")
    } else {
        format!("{megabytes:.0} MB")
    }
}

#[cfg(target_os = "windows")]
fn progress_percent(used: u64, limit: u64) -> f32 {
    if limit == 0 {
        return 0.0;
    }
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "进度条只需要 0 到 100 的近似百分比"
    )]
    let percent = (used as f64 / limit as f64 * 100.0) as f32;
    percent.clamp(0.0, 100.0)
}

const fn megabyte() -> u64 {
    1024 * 1024
}
