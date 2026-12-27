//! Additive launcher preferences persisted in `settings.json`.
//!
//! The on-disk shape stays snake_case and `version: 1`: every field added after
//! the first release carries `#[serde(default)]`, so an older file keeps
//! loading and a newer file keeps its existing keys when an older build reads
//! it. [`Settings`] is the only writer of the file: it keeps one authoritative
//! in-memory snapshot behind a lock and serves both the UI thread and
//! background install tasks, so a stale caller snapshot can never overwrite a
//! directory or preference saved by the other thread.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

/// Current on-disk settings schema version.
pub const SETTINGS_VERSION: u32 = 1;

/// Preferred interface theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    /// Follow the operating system appearance.
    #[default]
    System,
    /// Always use the light theme.
    Light,
    /// Always use the dark theme.
    Dark,
}

/// Application update channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    /// Stable releases.
    #[default]
    Stable,
    /// Preview releases.
    Beta,
}

/// What closing the main window does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnCloseBehavior {
    /// Ends the application.
    #[default]
    Quit,
    /// Hides the window and keeps the application running in the tray.
    Tray,
}

/// Local log verbosity preferred by the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// Only errors.
    Error,
    /// Warnings and errors.
    Warn,
    /// Informational messages, warnings, and errors (the default).
    #[default]
    Info,
    /// Debug diagnostics as well.
    Debug,
}

/// Local logging preferences.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LoggingSettings {
    /// Minimum level written to the local log file.
    pub level: LogLevel,
}

/// Startup and window-lifecycle preferences.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StartupSettings {
    /// What closing the main window does.
    pub on_close: OnCloseBehavior,
    /// Whether a normal, non-elevated start restarts the launcher through UAC.
    ///
    /// Login-item starts are marked separately and do not auto-elevate, so a
    /// logon never shows a UAC prompt; the user can still restart manually.
    pub launch_as_admin: bool,
}

impl Default for StartupSettings {
    fn default() -> Self {
        Self {
            on_close: OnCloseBehavior::Quit,
            launch_as_admin: false,
        }
    }
}

/// Default main-window content width in points, matching `nsh.json`
/// `window.defaultSize.width`; the `1920×1280` default is fitted to the
/// screen work area by NSH when the display is smaller.
pub const DEFAULT_WINDOW_WIDTH: u32 = 1920;
/// Default main-window content height in points, matching `nsh.json`
/// `window.defaultSize.height`.
pub const DEFAULT_WINDOW_HEIGHT: u32 = 1280;
/// Smallest main-window content width in points, matching `nsh.json`
/// `window.minSize.width`.
pub const MIN_WINDOW_WIDTH: u32 = 760;
/// Smallest main-window content height in points, matching `nsh.json`
/// `window.minSize.height`.
pub const MIN_WINDOW_HEIGHT: u32 = 600;
/// Largest main-window content width accepted in saved preferences.
pub const MAX_WINDOW_WIDTH: u32 = 16_384;
/// Largest main-window content height accepted in saved preferences.
pub const MAX_WINDOW_HEIGHT: u32 = 16_384;

/// Main-window size preferences, stored as content points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSettings {
    /// Main-window content width in points.
    pub width: u32,
    /// Main-window content height in points.
    pub height: u32,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            width: DEFAULT_WINDOW_WIDTH,
            height: DEFAULT_WINDOW_HEIGHT,
        }
    }
}

impl WindowSettings {
    /// Clamps both dimensions to the supported range, keeping saved values
    /// above the narrow-window floor and below the upper safety cap.
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            width: self.width.clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH),
            height: self.height.clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT),
        }
    }
}

/// Appearance preferences shared by the top bar, sidebar, and Settings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    /// Theme preference.
    pub theme: ThemePreference,
    /// Whether the left navigation shows icons only.
    pub sidebar_collapsed: bool,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::System,
            sidebar_collapsed: false,
        }
    }
}

/// Application update preferences.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppUpdateSettings {
    /// Whether the launcher checks for application updates on start.
    pub auto_check: bool,
    /// Release channel to follow.
    pub channel: UpdateChannel,
}

impl Default for AppUpdateSettings {
    fn default() -> Self {
        Self {
            auto_check: true,
            channel: UpdateChannel::Stable,
        }
    }
}

/// Encyclopedia update preferences.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EncyclopediaUpdateSettings {
    /// Whether the game data pack checks for updates on start.
    pub auto_check: bool,
}

impl Default for EncyclopediaUpdateSettings {
    fn default() -> Self {
        Self { auto_check: true }
    }
}

/// Grouped update preferences.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    /// Application update preferences.
    pub app: AppUpdateSettings,
    /// Encyclopedia update preferences.
    pub encyclopedia: EncyclopediaUpdateSettings,
}

/// Every launcher preference persisted in `settings.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherSettings {
    /// On-disk schema version.
    pub version: u32,
    /// Last validated game installation directory.
    pub default_directory: Option<String>,
    /// Appearance preferences.
    pub appearance: AppearanceSettings,
    /// Main-window size preference.
    pub window: WindowSettings,
    /// Startup and window-lifecycle preferences.
    pub startup: StartupSettings,
    /// Update preferences.
    pub updates: UpdateSettings,
    /// Local logging preferences.
    pub logging: LoggingSettings,
    /// User-ordered wishes pool card keys (empty uses the default order).
    pub wishes_pool_order: Vec<String>,
    /// Last successful wishes sync/import timestamp in UTC+8 per game UID.
    pub wishes_last_sync: BTreeMap<String, String>,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            default_directory: None,
            appearance: AppearanceSettings::default(),
            window: WindowSettings::default(),
            startup: StartupSettings::default(),
            updates: UpdateSettings::default(),
            logging: LoggingSettings::default(),
            wishes_pool_order: Vec::new(),
            wishes_last_sync: BTreeMap::new(),
        }
    }
}

impl LauncherSettings {
    /// Returns the saved game directory unless it is missing or blank.
    #[must_use]
    pub fn default_directory(&self) -> Option<&Path> {
        self.default_directory
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(Path::new)
    }

    /// Replaces the saved game directory, using `None` to clear it.
    pub fn set_default_directory(&mut self, directory: Option<&Path>) {
        self.default_directory =
            directory.map(|directory| directory.to_string_lossy().into_owned());
    }

    /// Returns the saved main-window size clamped to the supported range.
    #[must_use]
    pub fn window_size(&self) -> WindowSettings {
        self.window.clamped()
    }
}

/// Why a settings file did not load exactly as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsNotice {
    /// The main file was unreadable but `settings.json.bak` parsed.
    RecoveredFromBackup,
    /// Neither the main file nor its backup parsed; the main file was renamed.
    Corrupted {
        /// Path the damaged main file was moved to, if the rename succeeded.
        renamed_to: Option<PathBuf>,
    },
    /// The file was written by a newer launcher schema.
    NewerVersion {
        /// Version found in the file.
        version: u32,
    },
    /// The file could not be read at all.
    Unreadable {
        /// Kind of filesystem failure that blocked the read.
        kind: std::io::ErrorKind,
    },
}

impl SettingsNotice {
    /// Returns the player-facing explanation for this notice.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::RecoveredFromBackup => {
                "设置文件损坏，已从备份 settings.json.bak 恢复。".to_owned()
            }
            Self::Corrupted { renamed_to } => renamed_to.as_ref().map_or_else(
                || "设置文件损坏，已使用默认设置；原文件未能改名保留。".to_owned(),
                |path| {
                    let name = path.file_name().map_or_else(
                        || path.display().to_string(),
                        |name| name.to_string_lossy().into_owned(),
                    );
                    format!("设置文件损坏，已使用默认设置；原文件保留为 {name}。")
                },
            ),
            Self::NewerVersion { version } => format!(
                "设置来自更新版本的启动器（version {version}），本次不会覆盖；请升级启动器后再修改。"
            ),
            Self::Unreadable { kind } => {
                let reason = match kind {
                    std::io::ErrorKind::PermissionDenied => "没有权限读取设置文件",
                    std::io::ErrorKind::StorageFull => "磁盘空间不足",
                    std::io::ErrorKind::ReadOnlyFilesystem => "设置所在位置不可写入",
                    _ => "设置文件暂时无法读取",
                };
                format!("{reason}，已使用默认设置；请检查文件权限后重试。")
            }
        }
    }
}

/// Result of loading a settings file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadedSettings {
    /// Settings to use in memory.
    pub settings: LauncherSettings,
    /// Recovery or compatibility notice to show to the player.
    pub notice: Option<SettingsNotice>,
    /// Whether writes must be refused to protect a newer schema.
    pub read_only: bool,
}

impl LoadedSettings {
    /// Returns the notice text for the Settings page.
    #[must_use]
    pub fn notice_message(&self) -> Option<String> {
        self.notice.as_ref().map(SettingsNotice::message)
    }
}

/// Single writer of `settings.json` shared by the UI thread and background tasks.
///
/// Clones share one snapshot: [`Settings::update`] applies a change to the
/// authoritative value and the file while holding one lock, so callers never
/// write a copy that was read before another thread saved its own change.
#[derive(Clone)]
pub struct Settings {
    inner: Arc<SettingsInner>,
}

struct SettingsInner {
    path: Option<PathBuf>,
    state: Mutex<SettingsState>,
}

struct SettingsState {
    value: LauncherSettings,
    notice: Option<SettingsNotice>,
    read_only: bool,
}

impl Settings {
    /// Loads `path` once and keeps the result as the writable snapshot.
    #[must_use]
    pub fn open(path: &Path) -> Self {
        Self::from_loaded(Some(path.to_path_buf()), load_at(path))
    }

    /// Creates a memory-only snapshot for callers without an application data directory.
    #[must_use]
    pub fn memory() -> Self {
        Self::from_loaded(None, LoadedSettings::default())
    }

    fn from_loaded(path: Option<PathBuf>, loaded: LoadedSettings) -> Self {
        Self {
            inner: Arc::new(SettingsInner {
                path,
                state: Mutex::new(SettingsState {
                    value: loaded.settings,
                    notice: loaded.notice,
                    read_only: loaded.read_only,
                }),
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, SettingsState> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Returns a copy of the current snapshot.
    #[must_use]
    pub fn snapshot(&self) -> LauncherSettings {
        self.lock().value.clone()
    }

    /// Returns the load-time recovery or compatibility notice, if any.
    #[must_use]
    pub fn notice_message(&self) -> Option<String> {
        self.lock().notice.as_ref().map(SettingsNotice::message)
    }

    /// Returns whether a newer on-disk schema blocks every write.
    #[must_use]
    pub fn is_read_only(&self) -> bool {
        self.lock().read_only
    }

    /// Reads the saved game directory, refusing when the file is newer.
    pub fn default_directory(&self) -> Result<Option<PathBuf>, String> {
        let state = self.lock();
        if state.read_only {
            return Err(state.notice.as_ref().map_or_else(
                || "设置来自更新版本，请升级启动器后再修改。".to_owned(),
                SettingsNotice::message,
            ));
        }
        Ok(state.value.default_directory().map(Path::to_path_buf))
    }

    /// Applies `change` to the authoritative snapshot and the file under one lock.
    ///
    /// A failed write leaves both the snapshot and the file as they were, so the
    /// UI keeps showing what is actually on disk.
    pub fn update(
        &self,
        change: impl FnOnce(&mut LauncherSettings),
    ) -> Result<LauncherSettings, String> {
        let mut state = self.lock();
        if state.read_only {
            return Err(state.notice.as_ref().map_or_else(
                || "设置来自更新版本，请升级启动器后再修改。".to_owned(),
                SettingsNotice::message,
            ));
        }
        let mut next = state.value.clone();
        change(&mut next);
        let next = normalize(next);
        if let Some(path) = self.inner.path.as_ref() {
            save_at(path, &next)?;
        }
        state.value = next.clone();
        Ok(next)
    }

    /// Replaces the saved game directory, using `None` to clear it.
    pub fn set_default_directory(
        &self,
        directory: Option<&Path>,
    ) -> Result<LauncherSettings, String> {
        self.update(|settings| settings.set_default_directory(directory))
    }
}

/// Returns the recovery copy that a save writes before replacing the main file.
#[must_use]
pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map_or_else(
        || std::ffi::OsString::from("settings.json"),
        std::ffi::OsStr::to_os_string,
    );
    name.push(".bak");
    path.with_file_name(name)
}

/// Loads `settings.json`, falling back to its backup and then to defaults.
///
/// A missing file silently yields [`LauncherSettings::default`]. Invalid JSON
/// is recovered from `settings.json.bak`; when both copies are invalid the main
/// file is renamed to `settings.json.corrupt-<time>` so it is never overwritten.
#[must_use]
pub fn load_at(path: &Path) -> LoadedSettings {
    match fs::read(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => LoadedSettings::default(),
        Err(error) => {
            log::warn!("读取设置文件失败：{error}");
            LoadedSettings {
                settings: LauncherSettings::default(),
                notice: Some(SettingsNotice::Unreadable { kind: error.kind() }),
                read_only: false,
            }
        }
        Ok(bytes) => match serde_json::from_slice::<LauncherSettings>(&bytes) {
            Ok(settings) if settings.version > SETTINGS_VERSION => LoadedSettings {
                settings: LauncherSettings::default(),
                notice: Some(SettingsNotice::NewerVersion {
                    version: settings.version,
                }),
                read_only: true,
            },
            Ok(settings) => LoadedSettings {
                settings: normalize(settings),
                notice: None,
                read_only: false,
            },
            Err(_) => recover(path),
        },
    }
}

/// Writes settings by backing up the previous readable copy first.
///
/// A file written by a newer schema is never overwritten. The backup is only
/// replaced when the current main file parses, so a corrupt file cannot destroy
/// the last good recovery copy.
pub fn save_at(path: &Path, settings: &LauncherSettings) -> Result<(), String> {
    save_with(path, settings, crate::local_db::atomic_write)
}

fn save_with(
    path: &Path,
    settings: &LauncherSettings,
    write: impl FnOnce(&Path, &[u8]) -> Result<(), String>,
) -> Result<(), String> {
    if let Some(version) = existing_version(path)
        && version > SETTINGS_VERSION
    {
        return Err(format!(
            "设置来自更新版本的启动器（version {version}），请升级启动器后再修改。"
        ));
    }
    if let Ok(bytes) = fs::read(path)
        && serde_json::from_slice::<LauncherSettings>(&bytes).is_ok()
    {
        crate::local_db::atomic_write(&backup_path(path), &bytes)?;
    }
    let bytes = serde_json::to_vec_pretty(&normalize(settings.clone()))
        .map_err(|error| error.to_string())?;
    write(path, &bytes)
}

fn recover(path: &Path) -> LoadedSettings {
    let backup = backup_path(path);
    if let Ok(bytes) = fs::read(&backup) {
        match serde_json::from_slice::<LauncherSettings>(&bytes) {
            Ok(settings) if settings.version > SETTINGS_VERSION => {
                return LoadedSettings {
                    settings: LauncherSettings::default(),
                    notice: Some(SettingsNotice::NewerVersion {
                        version: settings.version,
                    }),
                    read_only: true,
                };
            }
            Ok(settings) => {
                return LoadedSettings {
                    settings: normalize(settings),
                    notice: Some(SettingsNotice::RecoveredFromBackup),
                    read_only: false,
                };
            }
            Err(_) => {}
        }
    }
    let renamed = corrupt_path(path);
    let renamed_to = fs::rename(path, &renamed).ok().map(|()| renamed);
    LoadedSettings {
        settings: LauncherSettings::default(),
        notice: Some(SettingsNotice::Corrupted { renamed_to }),
        read_only: false,
    }
}

fn corrupt_path(path: &Path) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis());
    let stem = path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or("settings.json");
    let mut candidate = path.with_file_name(format!("{stem}.corrupt-{stamp}"));
    let mut suffix = 1_u32;
    while candidate.exists() {
        candidate = path.with_file_name(format!("{stem}.corrupt-{stamp}-{suffix}"));
        suffix = suffix.saturating_add(1);
    }
    candidate
}

fn existing_version(path: &Path) -> Option<u32> {
    let bytes = fs::read(path).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    value
        .get("version")?
        .as_u64()
        .and_then(|version| u32::try_from(version).ok())
}

fn normalize(mut settings: LauncherSettings) -> LauncherSettings {
    settings.version = SETTINGS_VERSION;
    settings.window = settings.window.clamped();
    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sandbox(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/t01-fixtures")
            .join(format!("settings-{name}-{}-{unique}", std::process::id()));
        fs::create_dir_all(&path)?;
        Ok(path)
    }

    fn read(path: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        Ok(fs::read(path)?)
    }

    #[test]
    fn legacy_file_keeps_defaults_for_new_fields() -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("legacy")?;
        let path = root.join("settings.json");
        fs::write(&path, br#"{"version":1,"default_directory":"D:\\Genshin"}"#)?;

        let loaded = load_at(&path);
        assert_eq!(loaded.settings.version, SETTINGS_VERSION);
        assert_eq!(
            loaded.settings.default_directory(),
            Some(Path::new(r"D:\Genshin"))
        );
        assert_eq!(loaded.settings.appearance, AppearanceSettings::default());
        assert_eq!(
            loaded.settings.window,
            WindowSettings {
                width: DEFAULT_WINDOW_WIDTH,
                height: DEFAULT_WINDOW_HEIGHT,
            }
        );
        assert_eq!(loaded.settings.window_size().width, 1920);
        assert_eq!(loaded.settings.window_size().height, 1280);
        assert_eq!(loaded.settings.startup, StartupSettings::default());
        assert_eq!(loaded.settings.startup.on_close, OnCloseBehavior::Quit);
        assert!(!loaded.settings.startup.launch_as_admin);
        assert_eq!(loaded.settings.updates, UpdateSettings::default());
        assert!(loaded.settings.updates.app.auto_check);
        assert!(loaded.settings.updates.encyclopedia.auto_check);
        assert_eq!(loaded.settings.appearance.theme, ThemePreference::System);
        assert!(!loaded.settings.appearance.sidebar_collapsed);
        assert!(loaded.notice.is_none());
        assert!(!loaded.read_only);
        Ok(())
    }

    #[test]
    fn window_size_round_trips_and_clamps_to_supported_bounds()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("window-size")?;
        let path = root.join("settings.json");
        fs::write(&path, br#"{"version":1}"#)?;
        assert_eq!(
            load_at(&path).settings.window_size(),
            WindowSettings {
                width: 1920,
                height: 1280,
            }
        );

        let settings = LauncherSettings {
            window: WindowSettings {
                width: 1280,
                height: 800,
            },
            ..LauncherSettings::default()
        };
        save_at(&path, &settings)?;
        let stored: LauncherSettings = serde_json::from_slice(&read(&path)?)?;
        assert_eq!(
            stored.window,
            WindowSettings {
                width: 1280,
                height: 800,
            }
        );
        assert_eq!(
            load_at(&path).settings.window,
            WindowSettings {
                width: 1280,
                height: 800,
            }
        );

        fs::write(
            &path,
            br#"{"version":1,"window":{"width":100,"height":99999}}"#,
        )?;
        assert_eq!(
            load_at(&path).settings.window_size(),
            WindowSettings {
                width: MIN_WINDOW_WIDTH,
                height: MAX_WINDOW_HEIGHT,
            }
        );

        let too_small = LauncherSettings {
            window: WindowSettings {
                width: 1,
                height: 1,
            },
            ..LauncherSettings::default()
        };
        save_at(&path, &too_small)?;
        assert_eq!(
            load_at(&path).settings.window,
            WindowSettings {
                width: MIN_WINDOW_WIDTH,
                height: MIN_WINDOW_HEIGHT,
            }
        );
        Ok(())
    }

    #[test]
    fn tray_close_behavior_round_trips_and_defaults_to_quit()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("startup")?;
        let path = root.join("settings.json");
        let mut settings = LauncherSettings::default();
        assert_eq!(settings.startup.on_close, OnCloseBehavior::Quit);
        settings.startup.on_close = OnCloseBehavior::Tray;
        save_at(&path, &settings)?;

        let stored: LauncherSettings = serde_json::from_slice(&read(&path)?)?;
        assert_eq!(stored.startup.on_close, OnCloseBehavior::Tray);
        assert_eq!(
            load_at(&path).settings.startup.on_close,
            OnCloseBehavior::Tray
        );

        fs::write(&path, br#"{"version":1}"#)?;
        assert_eq!(
            load_at(&path).settings.startup.on_close,
            OnCloseBehavior::Quit
        );
        assert!(!load_at(&path).settings.startup.launch_as_admin);
        Ok(())
    }

    #[test]
    fn launch_as_admin_round_trips_and_defaults_to_false() -> Result<(), Box<dyn std::error::Error>>
    {
        let root = sandbox("launch-as-admin")?;
        let path = root.join("settings.json");
        fs::write(&path, br#"{"version":1}"#)?;
        assert!(!load_at(&path).settings.startup.launch_as_admin);

        let mut settings = LauncherSettings::default();
        settings.startup.launch_as_admin = true;
        save_at(&path, &settings)?;

        let stored: LauncherSettings = serde_json::from_slice(&read(&path)?)?;
        assert!(stored.startup.launch_as_admin);
        assert!(load_at(&path).settings.startup.launch_as_admin);
        let value = serde_json::to_value(&stored)?;
        assert_eq!(
            value
                .get("startup")
                .and_then(|startup| startup.get("launch_as_admin"))
                .and_then(serde_json::Value::as_bool),
            Some(true)
        );
        Ok(())
    }

    #[test]
    fn missing_or_blank_directory_reads_as_none() -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("directory")?;
        let missing = root.join("missing.json");
        fs::write(&missing, br#"{"version":1}"#)?;
        assert_eq!(load_at(&missing).settings.default_directory(), None);

        let blank = root.join("blank.json");
        fs::write(&blank, br#"{"version":1,"default_directory":"   "}"#)?;
        assert_eq!(load_at(&blank).settings.default_directory(), None);

        let kept = root.join("kept.json");
        fs::write(&kept, br#"{"version":1,"default_directory":""}"#)?;
        let mut settings = load_at(&kept).settings;
        assert_eq!(settings.default_directory(), None);
        settings.set_default_directory(None);
        assert!(settings.default_directory.is_none());
        Ok(())
    }

    #[test]
    fn corrupt_main_recovers_from_backup() -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("backup")?;
        let path = root.join("settings.json");
        let mut backup = LauncherSettings::default();
        backup.appearance.theme = ThemePreference::Dark;
        fs::write(
            backup_path(&path),
            serde_json::to_vec(&backup).map_err(|error| error.to_string())?,
        )?;
        fs::write(&path, b"{ not json")?;

        let loaded = load_at(&path);
        assert_eq!(loaded.settings.appearance.theme, ThemePreference::Dark);
        assert_eq!(loaded.notice, Some(SettingsNotice::RecoveredFromBackup));
        assert!(!loaded.read_only);
        assert!(path.exists());
        Ok(())
    }

    #[test]
    fn corrupt_main_and_backup_are_renamed_and_defaults_used()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("corrupt")?;
        let path = root.join("settings.json");
        fs::write(&path, b"{ not json")?;
        fs::write(backup_path(&path), b"also broken")?;

        let loaded = load_at(&path);
        assert_eq!(loaded.settings, LauncherSettings::default());
        assert!(!loaded.read_only);
        assert!(!path.exists());
        let Some(SettingsNotice::Corrupted { renamed_to }) = loaded.notice.as_ref() else {
            panic!("expected a corruption notice");
        };
        let Some(renamed) = renamed_to.as_ref() else {
            panic!("expected the corrupt file to be renamed");
        };
        let name = renamed
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or_default();
        assert!(name.starts_with("settings.json.corrupt-"));
        assert!(renamed.is_file());
        assert!(backup_path(&path).is_file());
        Ok(())
    }

    #[test]
    fn future_version_is_not_overwritten() -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("future")?;
        let path = root.join("settings.json");
        let original = br#"{"version":9,"appearance":{"theme":"dark"}}"#;
        fs::write(&path, original)?;

        let loaded = load_at(&path);
        assert_eq!(loaded.settings, LauncherSettings::default());
        assert!(loaded.read_only);
        assert_eq!(
            loaded.notice,
            Some(SettingsNotice::NewerVersion { version: 9 })
        );
        assert!(loaded.notice_message().is_some());

        let mut next = LauncherSettings::default();
        next.appearance.theme = ThemePreference::Light;
        let Err(error) = save_at(&path, &next) else {
            panic!("future settings must stay read-only");
        };
        assert!(error.contains("更新版本"));
        assert_eq!(read(&path)?, original);
        assert!(!backup_path(&path).exists());
        Ok(())
    }

    #[test]
    fn saving_rotates_the_previous_readable_file_into_the_backup()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("rotate")?;
        let path = root.join("settings.json");
        let mut first = LauncherSettings::default();
        first.set_default_directory(Some(Path::new(r"D:\First")));
        save_at(&path, &first)?;
        assert!(!backup_path(&path).exists());

        let mut second = first.clone();
        second.appearance.theme = ThemePreference::Dark;
        second.appearance.sidebar_collapsed = true;
        save_at(&path, &second)?;

        let backup: LauncherSettings = serde_json::from_slice(&read(&backup_path(&path))?)?;
        assert_eq!(backup.appearance, AppearanceSettings::default());
        let stored: LauncherSettings = serde_json::from_slice(&read(&path)?)?;
        assert_eq!(stored.appearance, second.appearance);
        assert_eq!(stored.default_directory(), Some(Path::new(r"D:\First")));
        Ok(())
    }

    #[test]
    fn a_failed_final_write_keeps_the_previous_file() -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("write-failure")?;
        let path = root.join("settings.json");
        let mut first = LauncherSettings::default();
        first.appearance.theme = ThemePreference::Light;
        save_at(&path, &first)?;
        let original = read(&path)?;

        let mut second = first.clone();
        second.appearance.theme = ThemePreference::Dark;
        let Err(error) = save_with(&path, &second, |_, _| Err("disk full".into())) else {
            panic!("injected write must fail");
        };
        assert_eq!(error, "disk full");
        assert_eq!(read(&path)?, original);
        Ok(())
    }

    #[test]
    fn serialized_keys_stay_snake_case() -> Result<(), Box<dyn std::error::Error>> {
        let value = serde_json::to_value(LauncherSettings::default())?;
        assert_eq!(
            value.get("version").and_then(serde_json::Value::as_u64),
            Some(1)
        );
        let appearance = value
            .get("appearance")
            .ok_or_else(|| std::io::Error::other("appearance"))?;
        assert_eq!(
            appearance.get("theme").and_then(|v| v.as_str()),
            Some("system")
        );
        assert_eq!(
            appearance
                .get("sidebar_collapsed")
                .and_then(serde_json::Value::as_bool),
            Some(false)
        );
        let window = value
            .get("window")
            .ok_or_else(|| std::io::Error::other("window"))?;
        assert_eq!(
            window.get("width").and_then(serde_json::Value::as_u64),
            Some(1920)
        );
        assert_eq!(
            window.get("height").and_then(serde_json::Value::as_u64),
            Some(1280)
        );
        let startup = value
            .get("startup")
            .ok_or_else(|| std::io::Error::other("startup"))?;
        assert_eq!(
            startup.get("on_close").and_then(|v| v.as_str()),
            Some("quit")
        );
        assert_eq!(
            startup
                .get("launch_as_admin")
                .and_then(serde_json::Value::as_bool),
            Some(false)
        );
        let updates = value
            .get("updates")
            .ok_or_else(|| std::io::Error::other("updates"))?;
        let app = updates
            .get("app")
            .ok_or_else(|| std::io::Error::other("app updates"))?;
        assert_eq!(
            app.get("auto_check").and_then(serde_json::Value::as_bool),
            Some(true)
        );
        assert_eq!(app.get("channel").and_then(|v| v.as_str()), Some("stable"));
        let encyclopedia = updates
            .get("encyclopedia")
            .ok_or_else(|| std::io::Error::other("encyclopedia updates"))?;
        assert_eq!(
            encyclopedia
                .get("auto_check")
                .and_then(serde_json::Value::as_bool),
            Some(true)
        );
        let logging = value
            .get("logging")
            .ok_or_else(|| std::io::Error::other("logging"))?;
        assert_eq!(logging.get("level").and_then(|v| v.as_str()), Some("info"));
        assert_eq!(
            value
                .get("wishes_pool_order")
                .and_then(serde_json::Value::as_array)
                .map(Vec::len),
            Some(0)
        );
        assert!(
            value
                .get("wishes_last_sync")
                .and_then(serde_json::Value::as_object)
                .is_some()
        );
        Ok(())
    }

    #[test]
    fn wishes_pool_order_and_last_sync_round_trip_additively()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("wishes-preferences")?;
        let path = root.join("settings.json");
        fs::write(&path, br#"{"version":1}"#)?;
        let loaded = load_at(&path).settings;
        assert_eq!(loaded.wishes_pool_order, Vec::<String>::new());
        assert_eq!(loaded.wishes_last_sync, BTreeMap::new());

        let mut settings = LauncherSettings {
            wishes_pool_order: vec!["weapon".into(), "character".into()],
            ..LauncherSettings::default()
        };
        settings
            .wishes_last_sync
            .insert("123456789".into(), "2026-12-27 10:30".into());
        save_at(&path, &settings)?;

        let stored: LauncherSettings = serde_json::from_slice(&read(&path)?)?;
        assert_eq!(
            stored.wishes_pool_order,
            vec!["weapon".to_owned(), "character".to_owned()]
        );
        assert_eq!(
            stored.wishes_last_sync.get("123456789").map(String::as_str),
            Some("2026-12-27 10:30")
        );
        let reopened = load_at(&path).settings;
        assert_eq!(reopened.wishes_pool_order, stored.wishes_pool_order);
        assert_eq!(reopened.wishes_last_sync, stored.wishes_last_sync);
        Ok(())
    }

    #[test]
    fn log_level_round_trips_and_defaults_to_info() -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("logging")?;
        let path = root.join("settings.json");
        fs::write(&path, br#"{"version":1}"#)?;
        assert_eq!(load_at(&path).settings.logging.level, LogLevel::Info);

        let mut settings = LauncherSettings::default();
        settings.logging.level = LogLevel::Debug;
        save_at(&path, &settings)?;

        let stored: LauncherSettings = serde_json::from_slice(&read(&path)?)?;
        assert_eq!(stored.logging.level, LogLevel::Debug);
        assert_eq!(
            load_at(&path).settings.logging,
            LoggingSettings {
                level: LogLevel::Debug,
            }
        );
        Ok(())
    }

    #[test]
    fn a_later_appearance_change_keeps_the_saved_directory()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("single-writer")?;
        let path = root.join("settings.json");
        let settings = Settings::open(&path);
        let stale = settings.snapshot();
        assert_eq!(stale.default_directory(), None);
        settings.set_default_directory(Some(Path::new(r"D:\Genshin")))?;

        settings.update(|next| {
            next.appearance.theme = ThemePreference::Dark;
            next.appearance.sidebar_collapsed = true;
        })?;

        let reread = Settings::open(&path).snapshot();
        assert_eq!(reread.default_directory(), Some(Path::new(r"D:\Genshin")));
        assert_eq!(reread.appearance.theme, ThemePreference::Dark);
        assert!(reread.appearance.sidebar_collapsed);
        Ok(())
    }

    #[test]
    fn directory_and_theme_writes_from_two_threads_keep_both()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("single-writer-threads")?;
        let path = root.join("settings.json");
        let settings = Settings::open(&path);
        let install = settings.clone();
        let handle =
            std::thread::spawn(move || install.set_default_directory(Some(Path::new(r"E:\Game"))));

        settings.update(|next| next.appearance.theme = ThemePreference::Light)?;
        handle.join().map_err(|_| "the install thread panicked")??;

        let stored = Settings::open(&path).snapshot();
        assert_eq!(stored.default_directory(), Some(Path::new(r"E:\Game")));
        assert_eq!(stored.appearance.theme, ThemePreference::Light);
        Ok(())
    }

    #[test]
    fn a_newer_file_blocks_snapshot_writes_and_directory_reads()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = sandbox("single-writer-newer")?;
        let path = root.join("settings.json");
        let original = br#"{"version":9,"default_directory":"D:\\Kept"}"#;
        fs::write(&path, original)?;

        let settings = Settings::open(&path);
        assert!(settings.is_read_only());
        assert!(settings.notice_message().is_some());
        assert!(settings.default_directory().is_err());
        assert!(
            settings
                .update(|next| next.appearance.theme = ThemePreference::Dark)
                .is_err()
        );
        assert_eq!(read(&path)?, original);
        Ok(())
    }
}
