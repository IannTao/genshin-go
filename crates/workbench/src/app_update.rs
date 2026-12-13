//! Application self-update: manifest checks, resumable downloads, replacing
//! the installed app after it quits, and the manual rollback archive.
//!
//! This module checks the unsigned `latest.json` manifest, downloads the
//! matching archive, and prepares an install: the replacement itself runs in a
//! hidden helper once the app process has exited (see [`install`]). Every
//! network request is limited to the manifest and the archive it names; there
//! is no telemetry and no user-input URL.
//!
//! The manifest lives on a fixed GitHub release tag (`app` for stable,
//! `app-beta` for previews). `GENSHIN_GO_APP_UPDATE_URL` can override the
//! manifest URL for loopback tests; production code can only choose a channel.

mod install;

pub(crate) use install::{HELPER_FLAG, run_helper};

use crate::local_db::AppDataDir;
use futures_util::StreamExt as _;
use genshin_go_core::{
    local_db::atomic_write,
    settings::{AppUpdateSettings, UpdateChannel},
};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use url::Url;

/// Stable-channel manifest on the fixed `app` release tag.
pub(crate) const STABLE_MANIFEST_URL: &str =
    "https://github.com/IannTao/genshin-go/releases/download/app/latest.json";
/// Preview-channel manifest on the fixed `app-beta` release tag.
pub(crate) const BETA_MANIFEST_URL: &str =
    "https://github.com/IannTao/genshin-go/releases/download/app-beta/latest.json";

/// Application id used when no packaged `nsh/app.json` is available.
const DEFAULT_APP_ID: &str = "com.example.genshingo";
/// Manifest schema understood by this launcher.
const MANIFEST_SCHEMA: u32 = 1;
/// Largest archive the launcher is willing to download.
const MAX_ARCHIVE_BYTES: u64 = 200 * 1024 * 1024;
/// Connect timeout for every request.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
/// Whole-manifest timeout.
const MANIFEST_TIMEOUT: Duration = Duration::from_secs(30);
/// A download fails when no new bytes arrive for this long.
const DOWNLOAD_IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// How often download progress is flushed to `state.json`.
const PROGRESS_PERSIST_INTERVAL: Duration = Duration::from_secs(1);
/// Minimum interval between automatic checks.
const CHECK_INTERVAL_SECS: i64 = 24 * 60 * 60;
/// Delay before the first automatic check after launch.
pub(crate) const STARTUP_DELAY: Duration = Duration::from_secs(12);
/// Incomplete downloads older than this are removed at startup.
const PART_RETENTION_SECS: u64 = 7 * 24 * 60 * 60;
/// Free-space multiplier checked before a download starts.
const SPACE_MULTIPLIER: u64 = 5;
const SPACE_DIVISOR: u64 = 2;
/// The synthetic host the offline fixture serves archives from.
const FIXTURE_ASSET_HOST: &str = "fixture.invalid";
/// Bytes served for a fixture archive; only the hash and size matter here.
const FIXTURE_ASSET: &[u8] = b"genshin-go app update fixture archive";

/// Visible phase of the application update session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum UpdatePhase {
    /// Nothing has happened yet.
    #[default]
    Idle,
    /// A manifest request is in flight.
    Checking,
    /// The current version is at least the manifest version.
    UpToDate,
    /// A newer version exists and a download may follow.
    Available,
    /// An archive is being transferred.
    Downloading,
    /// The archive is fully downloaded and verified.
    Ready,
    /// The downloaded archive is being applied after the app quits.
    Installing,
    /// The replacement finished; the new executable starts next.
    Done,
    /// The last operation failed.
    Failed,
}

/// How an install was started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InstallOutcome {
    /// A helper replaces the app after this process exits.
    Started,
    /// `GENSHIN_GO_APP_UPDATE_APPLY=noop` staged the archive without swapping.
    Simulated,
}

/// Persisted and in-memory application update state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct UpdateState {
    /// Current phase.
    pub phase: UpdatePhase,
    /// Unix seconds of the last successful manifest check.
    pub last_check_at: Option<i64>,
    /// Unix seconds before which an automatic check should not run.
    pub next_check_at: Option<i64>,
    /// Version the player asked to skip.
    pub skipped_version: Option<String>,
    /// Version whose archive is fully downloaded.
    pub downloaded_version: Option<String>,
    /// Absolute path of the verified archive.
    pub downloaded_path: Option<String>,
    /// SHA-256 recorded when the archive was downloaded.
    pub sha256: Option<String>,
    /// Consecutive failed automatic checks, used for backoff.
    pub failure_count: u32,
    /// Manifest version from the last successful check.
    pub version: Option<String>,
    /// Release notes from the last manifest.
    pub notes: Option<String>,
    /// Archive size from the last manifest.
    pub total_bytes: Option<u64>,
    /// Bytes written so far during a download.
    pub downloaded_bytes: u64,
    /// Channel of the last check.
    pub channel: Option<UpdateChannel>,
    /// Version replaced when the recorded rollback archive was written.
    pub previous_version: Option<String>,
    /// Absolute path of the rollback archive of `previous_version`.
    pub rollback_path: Option<String>,
    /// SHA-256 of the rollback archive.
    pub rollback_sha256: Option<String>,
    /// Player-facing failure or cancellation message.
    pub message: Option<String>,
}

/// Result of one manifest check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CheckOutcome {
    /// The running version is current.
    UpToDate,
    /// A newer archive was downloaded and verified.
    Ready,
    /// A cancelled check or download.
    Cancelled,
    /// Another check or download already holds the session.
    Busy,
    /// The automatic schedule decided not to check.
    Skipped,
}

/// What the pending install replaces the app with.
enum InstallIntent {
    /// The downloaded archive of a newer version.
    Update { version: Version },
    /// The recorded archive of the version before the last update.
    Rollback { version: Version },
}

#[derive(Clone, Debug)]
struct Manifest {
    version: Version,
    notes: Option<String>,
    asset: ManifestAsset,
}

#[derive(Clone, Debug)]
struct ManifestAsset {
    url: Url,
    sha256: String,
    size: u64,
}

#[derive(Deserialize)]
struct ManifestFile {
    schema: u32,
    id: String,
    version: String,
    channel: UpdateChannel,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    assets: std::collections::BTreeMap<String, ManifestAssetFile>,
}

#[derive(Deserialize)]
struct ManifestAssetFile {
    url: String,
    sha256: String,
    size: u64,
}

enum RunFailure {
    Cancelled,
    Failed(String),
}

enum PumpOutcome {
    Complete,
    Cancelled,
}

/// Why a transfer stopped before the archive was complete.
enum PumpFailure {
    /// The server sent bytes the manifest does not describe.
    Invalid(String),
    /// A transport or write failure; the partial file can be resumed.
    Failed(String),
}

enum DownloadFailure {
    Cancelled,
    Failed(String),
}

/// Resolved identity, version, and manifest source for this installation.
#[derive(Clone, Debug)]
struct AppUpdateConfig {
    app_id: String,
    current_version: Version,
    manifest_override: Option<String>,
    allow_loopback_http: bool,
}

impl AppUpdateConfig {
    fn from_environment() -> Result<Self, String> {
        let (app_id, version) = installed_identity();
        let current_version =
            Version::parse(&version).map_err(|_| format!("当前版本号格式无效：{version}"))?;
        let manifest_override = std::env::var("GENSHIN_GO_APP_UPDATE_URL")
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let allow_loopback_http = if let Some(url) = &manifest_override {
            let parsed = Url::parse(url).map_err(|_error| "更新清单地址无效。")?;
            let loopback = is_loopback_http(&parsed);
            if parsed.scheme() != "https" && !loopback {
                return Err("更新清单地址必须使用安全连接".into());
            }
            loopback
        } else {
            false
        };
        Ok(Self {
            app_id,
            current_version,
            manifest_override,
            allow_loopback_http,
        })
    }

    #[cfg(test)]
    fn for_tests(current: &str, manifest_url: &str) -> Result<Self, String> {
        let parsed = Url::parse(manifest_url).map_err(|error| error.to_string())?;
        let current_version = Version::parse(current).map_err(|error| error.to_string())?;
        Ok(Self {
            app_id: DEFAULT_APP_ID.to_owned(),
            current_version,
            manifest_override: Some(manifest_url.to_owned()),
            allow_loopback_http: is_loopback_http(&parsed),
        })
    }

    fn manifest_url(&self, channel: UpdateChannel) -> String {
        self.manifest_override.clone().unwrap_or_else(|| {
            match channel {
                UpdateChannel::Stable => STABLE_MANIFEST_URL,
                UpdateChannel::Beta => BETA_MANIFEST_URL,
            }
            .to_owned()
        })
    }

    fn user_agent(&self) -> String {
        format!("Genshin-Go/{}", self.current_version)
    }
}

/// Owns one application update session and its persisted state.
#[derive(Clone)]
pub(crate) struct AppUpdateService {
    inner: Arc<Inner>,
}

struct Inner {
    config: AppUpdateConfig,
    updates_dir: PathBuf,
    state: Mutex<UpdateState>,
    busy: AtomicBool,
    install_busy: AtomicBool,
    install_lock: Mutex<Option<install::InstallLock>>,
    cancel: Mutex<Option<tokio::sync::watch::Sender<bool>>>,
}

impl AppUpdateService {
    /// Opens the update session under `<app data>/updates`.
    ///
    /// Startup cleanup drops expired partial downloads and forgets a recorded
    /// archive that no longer exists.
    pub(crate) fn open(app_data: &AppDataDir) -> Result<Self, String> {
        let config = AppUpdateConfig::from_environment()?;
        let service = Self::with_config(app_data.root().join("updates"), config);
        service.cleanup();
        Ok(service)
    }

    fn with_config(updates_dir: PathBuf, config: AppUpdateConfig) -> Self {
        let inner = Arc::new(Inner {
            config,
            updates_dir,
            state: Mutex::new(UpdateState::default()),
            busy: AtomicBool::new(false),
            install_busy: AtomicBool::new(false),
            install_lock: Mutex::new(None),
            cancel: Mutex::new(None),
        });
        let loaded = load_state(&inner.updates_dir.join("state.json"));
        *inner
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = loaded;
        Self { inner }
    }

    /// Builds an isolated session for tests.
    #[cfg(test)]
    fn for_tests(root: &Path, current: &str, manifest_url: &str) -> Result<Self, String> {
        Ok(Self::with_config(
            root.join("updates"),
            AppUpdateConfig::for_tests(current, manifest_url)?,
        ))
    }

    /// Returns a copy of the current state for the settings page.
    pub(crate) fn state(&self) -> UpdateState {
        self.lock_state().clone()
    }

    /// Runs an automatic check when the schedule and preferences allow it.
    ///
    /// This is the startup entry point: it honours `auto_check`, the 24-hour
    /// window, and the failure backoff. Manual checks bypass it.
    pub(crate) async fn auto_check_if_due(
        &self,
        preferences: AppUpdateSettings,
    ) -> Result<CheckOutcome, String> {
        if !preferences.auto_check || auto_check_disabled_by_env() {
            return Ok(CheckOutcome::Skipped);
        }
        let now = unix_now();
        let state = self.state();
        if let Some(last) = state.last_check_at
            && now.saturating_sub(last) < CHECK_INTERVAL_SECS
        {
            return Ok(CheckOutcome::Skipped);
        }
        if let Some(next) = state.next_check_at
            && now < next
        {
            return Ok(CheckOutcome::Skipped);
        }
        self.check(preferences.channel).await
    }

    /// Runs a manual check, ignoring the 24-hour and backoff windows.
    pub(crate) async fn check_now(&self, channel: UpdateChannel) -> Result<CheckOutcome, String> {
        self.check(channel).await
    }

    /// Checks immediately after the player switches update channels.
    pub(crate) async fn check_after_channel_switch(
        &self,
        channel: UpdateChannel,
    ) -> Result<CheckOutcome, String> {
        self.check_now(channel).await
    }

    /// Replaces the installed app with the verified archive.
    ///
    /// The caller must close the app after [`InstallOutcome::Started`]: the
    /// helper waits for this process to exit before swapping files. A read-only
    /// directory is refused with a manual-download message; the launcher never
    /// asks for elevation, so no UAC prompt appears.
    pub(crate) fn install_downloaded(&self) -> Result<InstallOutcome, String> {
        let state = self.state();
        if state.phase != UpdatePhase::Ready {
            return Err(self.install_failed("更新包尚未下载完成，请先检查更新"));
        }
        let archive = state
            .downloaded_path
            .as_deref()
            .map(PathBuf::from)
            .filter(|path| path.is_file())
            .ok_or_else(|| self.install_failed("更新包已不存在，请重新检查更新"))?;
        let sha256 = state
            .sha256
            .clone()
            .ok_or_else(|| self.install_failed("更新包校验信息缺失，请重新检查更新"))?;
        let version = state
            .downloaded_version
            .as_deref()
            .ok_or_else(|| self.install_failed("更新包版本信息缺失，请重新检查更新"))
            .and_then(|version| {
                Version::parse(version)
                    .map_err(|_| self.install_failed("更新包版本号无效，请重新检查更新"))
            })?;
        let size = state.total_bytes.unwrap_or_else(|| file_len(&archive));
        if !verify_file(&archive, &sha256, size) {
            return Err(self.install_failed("更新包校验失败，请重新检查更新"));
        }
        let resolved = install::current_installation().ok_or_else(|| {
            self.install_failed("当前运行方式不支持应用内更新，请从发布页手动下载")
        })?;
        self.start_install(&resolved, &archive, &InstallIntent::Update { version })
    }

    /// Replaces the app with its recorded rollback archive.
    ///
    /// The archive's name, version and SHA-256 are checked before anything is
    /// staged, and the swap uses the same helper as an update.
    pub(crate) fn rollback(&self) -> Result<InstallOutcome, String> {
        let state = self.state();
        let archive = state
            .rollback_path
            .as_deref()
            .map(PathBuf::from)
            .ok_or_else(|| self.install_failed("没有可回滚的版本"))?;
        let sha256 = state
            .rollback_sha256
            .clone()
            .ok_or_else(|| self.install_failed("回滚包校验信息缺失"))?;
        let version = state
            .previous_version
            .as_deref()
            .ok_or_else(|| self.install_failed("回滚版本记录缺失"))
            .and_then(|version| {
                Version::parse(version).map_err(|_| self.install_failed("回滚版本号无效"))
            })?;
        install::verify_rollback(&archive, &sha256, &version)
            .map_err(|error| self.install_failed(&error))?;
        let resolved = install::current_installation()
            .ok_or_else(|| self.install_failed("当前运行方式不支持应用内回滚"))?;
        self.start_install(&resolved, &archive, &InstallIntent::Rollback { version })
    }

    /// Records that the player does not want the named manifest version.
    ///
    /// A skipped version stays visible as "已跳过" after a manual check while
    /// the running version is unchanged. The downloaded archive, if any, is
    /// kept so the player can still install it explicitly.
    pub(crate) fn skip_version(&self, version: &str) {
        self.update_state(|state| {
            state.skipped_version = Some(version.to_owned());
            if state.version.as_deref() == Some(version) {
                state.phase = UpdatePhase::UpToDate;
                state.message = Some(format!("已忽略版本 {version}，手动检查仍会显示已跳过"));
            }
        });
    }

    fn start_install(
        &self,
        resolved: &install::ResolvedInstallation,
        archive: &Path,
        intent: &InstallIntent,
    ) -> Result<InstallOutcome, String> {
        if self
            .inner
            .install_busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("更新安装已经开始".into());
        }
        let result = self.try_start_install(resolved, archive, intent);
        if result.is_err() {
            self.inner.install_busy.store(false, Ordering::SeqCst);
        }
        result
    }

    fn try_start_install(
        &self,
        resolved: &install::ResolvedInstallation,
        archive: &Path,
        intent: &InstallIntent,
    ) -> Result<InstallOutcome, String> {
        if !resolved.installation.can_install() {
            return Err(self.install_failed("当前目录不可写，请从发布页手动下载新版本"));
        }
        if self
            .inner
            .install_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some()
        {
            return Err("更新安装已经开始".into());
        }
        let lock = install::InstallLock::acquire(&self.inner.updates_dir.join(".lock"))
            .map_err(|error| self.install_failed(&error))?;
        *self
            .inner
            .install_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(lock);
        install::audit_archive(resolved, archive).map_err(|error| self.install_failed(&error))?;
        let old_version = self.inner.config.current_version.clone();
        let backup = match intent {
            InstallIntent::Update { .. } => {
                let directory = self.inner.updates_dir.join("rollback");
                Some(
                    install::backup_current(&resolved.root, &directory, &old_version)
                        .map_err(|error| self.install_failed(&error))?,
                )
            }
            InstallIntent::Rollback { .. } => None,
        };
        let message = match intent {
            InstallIntent::Update { version } => format!("正在退出并安装 {version}…"),
            InstallIntent::Rollback { version } => format!("正在退出并回滚到 {version}…"),
        };
        self.update_state(|state| {
            state.phase = UpdatePhase::Installing;
            state.message = Some(message);
            if let Some(backup) = backup {
                state.previous_version = Some(old_version.to_string());
                state.rollback_path = Some(backup.path.to_string_lossy().into_owned());
                state.rollback_sha256 = Some(backup.sha256);
            }
        });
        if install::apply_is_noop() {
            match install::apply_installation(resolved, archive) {
                Ok(_) => {
                    self.update_state(|state| {
                        state.phase = UpdatePhase::Done;
                        state.message = Some("已模拟安装（未替换文件）".into());
                    });
                    Ok(InstallOutcome::Simulated)
                }
                Err(error) => Err(self.install_failed(&error)),
            }
        } else {
            match install::spawn_helper(archive) {
                Ok(_) => Ok(InstallOutcome::Started),
                Err(error) => Err(self.install_failed(&error)),
            }
        }
    }

    /// Records a failed install, releases the helper lock and returns the
    /// message unchanged for the caller's `Result`.
    fn install_failed(&self, message: &str) -> String {
        self.update_state(|state| {
            state.phase = UpdatePhase::Failed;
            state.message = Some(message.to_owned());
        });
        let mut guard = self
            .inner
            .install_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        drop(guard.take());
        message.to_owned()
    }

    /// Requests cancellation of the running check or download.
    ///
    /// The partial archive is kept so a later check can resume it.
    pub(crate) fn cancel(&self) -> bool {
        let guard = self
            .inner
            .cancel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .as_ref()
            .is_some_and(|sender| sender.send(true).is_ok())
    }

    async fn check(&self, channel: UpdateChannel) -> Result<CheckOutcome, String> {
        if self
            .inner
            .busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Ok(CheckOutcome::Busy);
        }
        let (sender, mut receiver) = tokio::sync::watch::channel(false);
        *self
            .inner
            .cancel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(sender);

        let now = unix_now();
        self.update_state(|state| {
            state.phase = UpdatePhase::Checking;
            state.channel = Some(channel);
            state.message = None;
            state.version = None;
            state.notes = None;
            state.total_bytes = None;
            state.downloaded_bytes = 0;
        });

        let result = self.run_check(channel, now, &mut receiver).await;

        *self
            .inner
            .cancel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        self.inner.busy.store(false, Ordering::SeqCst);

        match result {
            Ok(outcome) => Ok(outcome),
            Err(RunFailure::Cancelled) => {
                let phase = self.state().phase;
                let downloading = phase == UpdatePhase::Downloading;
                self.update_state(|state| {
                    state.phase = if downloading {
                        UpdatePhase::Available
                    } else {
                        UpdatePhase::Idle
                    };
                    state.message = Some(
                        if downloading {
                            "已取消更新下载"
                        } else {
                            "已取消更新检查"
                        }
                        .into(),
                    );
                });
                Ok(CheckOutcome::Cancelled)
            }
            Err(RunFailure::Failed(message)) => {
                self.update_state(|state| {
                    state.phase = UpdatePhase::Failed;
                    state.message = Some(message.clone());
                    state.failure_count = state.failure_count.saturating_add(1);
                    state.next_check_at =
                        Some(now.saturating_add(backoff_secs(state.failure_count)));
                });
                Err(message)
            }
        }
    }

    async fn run_check(
        &self,
        channel: UpdateChannel,
        now: i64,
        receiver: &mut tokio::sync::watch::Receiver<bool>,
    ) -> Result<CheckOutcome, RunFailure> {
        let manifest_url = self.inner.config.manifest_url(channel);
        let bytes = self
            .fetch_manifest(&manifest_url, channel, receiver)
            .await?;
        let text = std::str::from_utf8(&bytes).map_err(|error| {
            log::warn!("更新清单文字编码无效：{error}");
            RunFailure::Failed("更新清单无法读取，请稍后重试。".to_owned())
        })?;
        let manifest = parse_manifest(
            text,
            &self.inner.config.app_id,
            channel,
            &manifest_url,
            self.inner.config.allow_loopback_http,
        )
        .map_err(RunFailure::Failed)?;

        let version_text = manifest.version.to_string();
        let newer = manifest.version > self.inner.config.current_version;
        let skipped = self.state().skipped_version.as_deref() == Some(version_text.as_str());
        self.update_state(|state| {
            state.last_check_at = Some(now);
            state.next_check_at = Some(now.saturating_add(CHECK_INTERVAL_SECS));
            state.failure_count = 0;
            state.phase = if newer && !skipped {
                UpdatePhase::Available
            } else {
                UpdatePhase::UpToDate
            };
            state.version = Some(version_text.clone());
            state.notes.clone_from(&manifest.notes);
            state.total_bytes = Some(manifest.asset.size);
            state.downloaded_bytes = 0;
            state.message = None;
        });

        if !newer || skipped {
            return Ok(CheckOutcome::UpToDate);
        }

        let previous = self.state();
        if previous.downloaded_version.as_deref() == Some(version_text.as_str())
            && previous.sha256.as_deref() == Some(manifest.asset.sha256.as_str())
            && let Some(path) = previous.downloaded_path.as_deref()
            && verify_file(Path::new(path), &manifest.asset.sha256, manifest.asset.size)
        {
            self.update_state(|state| state.phase = UpdatePhase::Ready);
            return Ok(CheckOutcome::Ready);
        }

        self.update_state(|state| {
            state.phase = UpdatePhase::Downloading;
            state.downloaded_bytes = 0;
        });
        match self.download_asset(&manifest, receiver).await {
            Ok(path) => {
                self.update_state(|state| {
                    state.phase = UpdatePhase::Ready;
                    state.downloaded_version = Some(version_text.clone());
                    state.downloaded_path = Some(path.to_string_lossy().into_owned());
                    state.sha256 = Some(manifest.asset.sha256.clone());
                    state.downloaded_bytes = manifest.asset.size;
                    state.message = None;
                    state.next_check_at = Some(now.saturating_add(CHECK_INTERVAL_SECS));
                });
                Ok(CheckOutcome::Ready)
            }
            Err(DownloadFailure::Cancelled) => Err(RunFailure::Cancelled),
            Err(DownloadFailure::Failed(message)) => Err(RunFailure::Failed(message)),
        }
    }

    async fn fetch_manifest(
        &self,
        manifest_url: &str,
        channel: UpdateChannel,
        receiver: &mut tokio::sync::watch::Receiver<bool>,
    ) -> Result<Vec<u8>, RunFailure> {
        if let Some(step) = next_fixture_step() {
            return fixture_manifest(&step, &self.inner.config, channel)
                .map_err(RunFailure::Failed);
        }

        let client = self.client().map_err(RunFailure::Failed)?;
        let request = client
            .get(manifest_url)
            .header(reqwest::header::ACCEPT, "application/json, text/plain, */*");
        let body = tokio::select! {
            () = cancelled(receiver) => return Err(RunFailure::Cancelled),
            result = tokio::time::timeout(MANIFEST_TIMEOUT, async {
                let response = request
                    .send()
                    .await
                    .map_err(|error| format!("检查更新失败：{}", crate::error_text::reqwest(&error)))?;
                let status = response.status();
                if !status.is_success() {
                    return Err(format!("检查更新失败：服务器返回 {}", status.as_u16()));
                }
                response
                    .bytes()
                    .await
                    .map(|bytes| bytes.to_vec())
                    .map_err(|error| format!("读取更新清单失败：{}", crate::error_text::reqwest(&error)))
            }) => result.map_err(|_| RunFailure::Failed("检查更新超时".to_owned()))?,
        };
        body.map_err(RunFailure::Failed)
    }

    fn client(&self) -> Result<reqwest::Client, String> {
        reqwest::Client::builder()
            .user_agent(self.inner.config.user_agent())
            .redirect(reqwest::redirect::Policy::limited(5))
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .map_err(|error| format!("创建更新客户端失败：{}", crate::error_text::reqwest(&error)))
    }

    async fn download_asset(
        &self,
        manifest: &Manifest,
        receiver: &mut tokio::sync::watch::Receiver<bool>,
    ) -> Result<PathBuf, DownloadFailure> {
        let updates_dir = &self.inner.updates_dir;
        fs::create_dir_all(updates_dir).map_err(|error| {
            DownloadFailure::Failed(format!(
                "创建更新目录失败：{}",
                crate::error_text::io(&error)
            ))
        })?;
        let version = manifest.version.to_string();
        let part = updates_dir.join(format!("{version}.zip.part"));
        let destination = updates_dir.join(format!("{version}.zip"));

        if destination.is_file()
            && verify_file(&destination, &manifest.asset.sha256, manifest.asset.size)
        {
            self.update_state(|state| state.downloaded_bytes = manifest.asset.size);
            return Ok(destination);
        }
        if destination.exists() {
            let _ = fs::remove_file(&destination);
        }

        if is_fixture_asset(&manifest.asset.url) {
            return self.write_fixture_asset(manifest, &part, &destination);
        }

        let free = available_bytes(updates_dir)
            .map_err(|error| DownloadFailure::Failed(format!("读取磁盘空间失败：{error}")))?;
        if free < manifest.asset.size.saturating_mul(SPACE_MULTIPLIER) / SPACE_DIVISOR {
            return Err(DownloadFailure::Failed("磁盘空间不足，无法下载更新".into()));
        }

        let client = self.client().map_err(DownloadFailure::Failed)?;
        for attempt in 0..=1 {
            // `None` means the server answered in a way that needs a fresh
            // request (416 or an unexpected range), so retry once from zero.
            if let Some(path) = self
                .download_attempt(manifest, &part, &destination, &client, receiver, attempt)
                .await?
            {
                return Ok(path);
            }
        }
        Err(DownloadFailure::Failed("下载更新失败".into()))
    }

    async fn download_attempt(
        &self,
        manifest: &Manifest,
        part: &Path,
        destination: &Path,
        client: &reqwest::Client,
        receiver: &mut tokio::sync::watch::Receiver<bool>,
        attempt: usize,
    ) -> Result<Option<PathBuf>, DownloadFailure> {
        let offset = file_len(part);
        let mut request = client.get(manifest.asset.url.clone());
        if offset > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={offset}-"));
        }
        let response = tokio::select! {
            () = cancelled(receiver) => return Err(DownloadFailure::Cancelled),
            response = request.send() => response
                .map_err(|error| DownloadFailure::Failed(format!("下载更新失败：{}", crate::error_text::reqwest(&error))))?,
        };
        let status = response.status();
        if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
            let _ = fs::remove_file(part);
            return if attempt == 0 {
                Ok(None)
            } else {
                Err(DownloadFailure::Failed("服务器无法续传，下载已失败".into()))
            };
        }
        let start = if status == reqwest::StatusCode::PARTIAL_CONTENT {
            content_range_start(&response)
                .ok_or_else(|| DownloadFailure::Failed("下载服务未能续传，请重试".into()))?
        } else if status.is_success() {
            if offset > 0 {
                truncate_file(part).map_err(DownloadFailure::Failed)?;
            }
            0
        } else {
            return Err(DownloadFailure::Failed(format!(
                "下载更新失败：服务器返回 {}",
                status.as_u16()
            )));
        };
        if start != offset {
            truncate_file(part).map_err(DownloadFailure::Failed)?;
            if attempt == 0 && start != 0 {
                return Ok(None);
            }
        }
        self.transfer(manifest, part, destination, response, start, receiver)
            .await
            .map(Some)
    }

    async fn transfer(
        &self,
        manifest: &Manifest,
        part: &Path,
        destination: &Path,
        response: reqwest::Response,
        start: u64,
        receiver: &mut tokio::sync::watch::Receiver<bool>,
    ) -> Result<PathBuf, DownloadFailure> {
        let mut download =
            nsh_updater::Download::new(&manifest.asset.sha256, Some(manifest.asset.size));
        if let Err(error) = replay_prefix(part, &mut download) {
            // A partial file larger than the manifest can never become a
            // valid archive; discard it instead of resuming forever.
            let _ = fs::remove_file(part);
            return Err(DownloadFailure::Failed(error));
        }
        let mut file = open_part(part, start > 0).map_err(DownloadFailure::Failed)?;
        let outcome = self
            .pump(
                response,
                &mut file,
                &mut download,
                manifest.asset.size,
                receiver,
            )
            .await;
        if let Err(error) = file.flush() {
            return Err(DownloadFailure::Failed(format!(
                "写入更新包失败：{}",
                crate::error_text::io(&error)
            )));
        }
        drop(file);
        match outcome {
            Ok(PumpOutcome::Cancelled) => return Err(DownloadFailure::Cancelled),
            Ok(PumpOutcome::Complete) => {}
            Err(PumpFailure::Invalid(message)) => {
                let _ = fs::remove_file(part);
                return Err(DownloadFailure::Failed(message));
            }
            Err(PumpFailure::Failed(message)) => return Err(DownloadFailure::Failed(message)),
        }
        download.finish().map_err(|_error| {
            let _ = fs::remove_file(part);
            DownloadFailure::Failed("更新包校验失败，请重新下载。".to_owned())
        })?;
        if destination.exists() {
            let _ = fs::remove_file(destination);
        }
        fs::rename(part, destination).map_err(|error| {
            DownloadFailure::Failed(format!("保存更新包失败：{}", crate::error_text::io(&error)))
        })?;
        Ok(destination.to_path_buf())
    }

    fn write_fixture_asset(
        &self,
        manifest: &Manifest,
        part: &Path,
        destination: &Path,
    ) -> Result<PathBuf, DownloadFailure> {
        let mut download =
            nsh_updater::Download::new(&manifest.asset.sha256, Some(manifest.asset.size));
        if download.update(FIXTURE_ASSET).is_err() {
            return Err(DownloadFailure::Failed("更新包校验失败".into()));
        }
        let mut file = open_part(part, false).map_err(DownloadFailure::Failed)?;
        file.write_all(FIXTURE_ASSET).map_err(|error| {
            DownloadFailure::Failed(format!("写入更新包失败：{}", crate::error_text::io(&error)))
        })?;
        file.flush().map_err(|error| {
            DownloadFailure::Failed(format!("写入更新包失败：{}", crate::error_text::io(&error)))
        })?;
        drop(file);
        download
            .finish()
            .map_err(|_error| DownloadFailure::Failed("更新包校验失败，请重新下载。".to_owned()))?;
        if destination.exists() {
            let _ = fs::remove_file(destination);
        }
        fs::rename(part, destination).map_err(|error| {
            DownloadFailure::Failed(format!("保存更新包失败：{}", crate::error_text::io(&error)))
        })?;
        self.update_state(|state| state.downloaded_bytes = manifest.asset.size);
        Ok(destination.to_path_buf())
    }

    async fn pump(
        &self,
        response: reqwest::Response,
        file: &mut File,
        download: &mut nsh_updater::Download,
        total: u64,
        receiver: &mut tokio::sync::watch::Receiver<bool>,
    ) -> Result<PumpOutcome, PumpFailure> {
        let mut stream = response.bytes_stream();
        let mut last_persist = Instant::now();
        loop {
            let next = tokio::select! {
                () = cancelled(receiver) => return Ok(PumpOutcome::Cancelled),
                next = tokio::time::timeout(DOWNLOAD_IDLE_TIMEOUT, stream.next()) => {
                    match next {
                        Err(_) => return Err(PumpFailure::Failed("下载更新超时".into())),
                        Ok(None) => break,
                        Ok(Some(Err(error))) => {
                            return Err(PumpFailure::Failed(format!("下载更新失败：{}", crate::error_text::reqwest(&error))));
                        }
                        Ok(Some(Ok(chunk))) => chunk,
                    }
                }
            };
            if next.is_empty() {
                continue;
            }
            let written = download.update(&next).map_err(|_error| {
                PumpFailure::Invalid("更新包校验失败，请重新下载。".to_owned())
            })?;
            file.write_all(&next).map_err(|error| {
                PumpFailure::Failed(format!("写入更新包失败：{}", crate::error_text::io(&error)))
            })?;
            self.record_progress(written.min(total), &mut last_persist);
        }
        Ok(PumpOutcome::Complete)
    }

    /// Updates the in-memory progress and flushes it to `state.json` at most
    /// once per [`PROGRESS_PERSIST_INTERVAL`]; a per-chunk atomic write would
    /// sync the disk thousands of times per archive.
    fn record_progress(&self, bytes: u64, last_persist: &mut Instant) {
        let snapshot = {
            let mut state = self.lock_state();
            state.downloaded_bytes = bytes;
            if last_persist.elapsed() < PROGRESS_PERSIST_INTERVAL {
                None
            } else {
                *last_persist = Instant::now();
                Some(state.clone())
            }
        };
        if let Some(state) = snapshot {
            self.persist(&state);
        }
    }

    fn cleanup(&self) {
        let dir = &self.inner.updates_dir;
        // Windows cannot remove the running executable, so the helper renames
        // it aside; this and any staging directory of a process that ended
        // without finishing are removed by the next launch.
        if let Some(resolved) = install::current_installation() {
            resolved.installation.remove_leftovers();
        }
        install::cleanup_rollbacks(&dir.join("rollback"));
        install::remove_stale_lock(&dir.join(".lock"));
        if let Ok(entries) = fs::read_dir(dir) {
            let now = u64::try_from(unix_now().max(0)).unwrap_or_default();
            for entry in entries.flatten() {
                let path = entry.path();
                let name = path.file_name().and_then(std::ffi::OsStr::to_str);
                // A process killed during a state write leaves its atomic temp
                // file behind; it is never read and only accumulates.
                if name.is_some_and(|name| {
                    name.starts_with(".state.json.")
                        && std::path::Path::new(name)
                            .extension()
                            .is_some_and(|extension| extension.eq_ignore_ascii_case("tmp"))
                }) {
                    let _ = fs::remove_file(path);
                    continue;
                }
                if !name.is_some_and(|name| name.ends_with(".zip.part")) {
                    continue;
                }
                let expired = entry
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .ok()
                    .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
                    .is_some_and(|modified| {
                        now.saturating_sub(modified.as_secs()) >= PART_RETENTION_SECS
                    });
                if expired {
                    let _ = fs::remove_file(path);
                }
            }
        }
        let mut state = self.state();
        let mut changed = false;
        if state.phase == UpdatePhase::Checking || state.phase == UpdatePhase::Downloading {
            state.phase = if state.version.is_some() {
                UpdatePhase::Available
            } else {
                UpdatePhase::Idle
            };
            changed = true;
        }
        if state.phase == UpdatePhase::Installing {
            // The helper never wrote a result: the app starts on the old
            // version, which the updater's own rollback left intact.
            state.phase = UpdatePhase::Failed;
            state.message = Some("上次更新安装未完成，当前版本仍可使用".into());
            changed = true;
        }
        if let Some(path) = state.downloaded_path.as_deref()
            && !Path::new(path).is_file()
        {
            state.downloaded_version = None;
            state.downloaded_path = None;
            state.sha256 = None;
            state.downloaded_bytes = 0;
            if state.phase == UpdatePhase::Ready {
                state.phase = UpdatePhase::Idle;
            }
            changed = true;
        }
        if changed {
            *self.lock_state() = state.clone();
            self.persist(&state);
        }
    }

    fn update_state(&self, change: impl FnOnce(&mut UpdateState)) {
        let snapshot = {
            let mut state = self.lock_state();
            change(&mut state);
            state.clone()
        };
        self.persist(&snapshot);
    }

    fn persist(&self, state: &UpdateState) {
        let Ok(bytes) = serde_json::to_vec_pretty(state) else {
            log::warn!("序列化应用更新状态失败，更新状态不会保存");
            return;
        };
        let path = self.inner.updates_dir.join("state.json");
        if let Err(error) = atomic_write(&path, &bytes) {
            log::warn!("写入应用更新状态失败：{error}");
        }
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, UpdateState> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    #[cfg(test)]
    fn set_state(&self, state: UpdateState) {
        *self.lock_state() = state;
    }
}

/// Starts the delayed automatic check and returns the shared service.
///
/// Preferences are captured at launch: the delayed task must not hold the
/// settings signal, which belongs to the UI owner and is disposed when the
/// window closes or a test host remounts the app.
#[cfg(all(target_os = "windows", not(test)))]
pub(crate) fn start_background(
    app_data: &Result<AppDataDir, String>,
    preferences: AppUpdateSettings,
) -> Option<AppUpdateService> {
    let directory = match app_data {
        Ok(directory) => directory,
        Err(error) => {
            log::debug!("应用更新不可用：{error}");
            return None;
        }
    };
    let service = match AppUpdateService::open(directory) {
        Ok(service) => service,
        Err(error) => {
            log::debug!("应用更新不可用：{error}");
            return None;
        }
    };
    let delayed = service.clone();
    nsh_core::prelude::spawn(async move {
        tokio::time::sleep(STARTUP_DELAY).await;
        match delayed.auto_check_if_due(preferences).await {
            Ok(_) => {}
            Err(error) => log::debug!("应用自动检查失败：{error}"),
        }
    });
    Some(service)
}

fn installed_identity() -> (String, String) {
    let mut app_id = None;
    let mut version = None;
    for path in identity_paths() {
        let Some(value) = read_identity(&path) else {
            continue;
        };
        if app_id.is_none() {
            app_id = value.0;
        }
        if version.is_none() {
            version = value.1;
        }
    }
    (
        app_id.unwrap_or_else(|| DEFAULT_APP_ID.to_owned()),
        version.unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned()),
    )
}

fn identity_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(directory) = std::env::var_os("NSH_APP_DIR") {
        let directory = PathBuf::from(directory);
        paths.push(
            directory
                .join("nsh")
                .join("assets")
                .join("nsh-updater.json"),
        );
        paths.push(directory.join("app.json"));
        paths.push(directory.join("nsh").join("app.json"));
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        paths.push(
            directory
                .join("nsh")
                .join("assets")
                .join("nsh-updater.json"),
        );
        paths.push(directory.join("nsh").join("app.json"));
    }
    paths
}

fn read_identity(path: &Path) -> Option<(Option<String>, Option<String>)> {
    let text = fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let app_id = value
        .get("id")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    if app_id.is_none() && version.is_none() {
        return None;
    }
    Some((app_id, version))
}

fn load_state(path: &Path) -> UpdateState {
    match fs::read(path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(state) => state,
            Err(error) => {
                log::warn!("读取应用更新状态失败：{}", crate::error_text::json(&error));
                UpdateState::default()
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => UpdateState::default(),
        Err(error) => {
            log::warn!("读取应用更新状态失败：{}", crate::error_text::io(&error));
            UpdateState::default()
        }
    }
}

/// Parses and validates one manifest document.
fn parse_manifest(
    text: &str,
    app_id: &str,
    channel: UpdateChannel,
    manifest_url: &str,
    allow_loopback_http: bool,
) -> Result<Manifest, String> {
    let file: ManifestFile = serde_json::from_str(text)
        .map_err(|error| format!("更新清单格式无效：{}", crate::error_text::json(&error)))?;
    if file.schema != MANIFEST_SCHEMA {
        return Err(format!("更新清单格式版本不受支持：{}", file.schema));
    }
    if file.id != app_id {
        return Err("更新清单不属于当前应用".into());
    }
    if file.channel != channel {
        return Err("更新清单通道与当前通道不符".into());
    }
    let version = Version::parse(&file.version).map_err(|_| "更新清单版本号格式无效".to_owned())?;
    let asset = file
        .assets
        .get("windows-x86_64")
        .ok_or_else(|| "更新清单缺少适用于本机的安装包".to_owned())?;
    if asset.url.trim().is_empty() {
        return Err("更新包地址为空".into());
    }
    if asset.size == 0 || asset.size > MAX_ARCHIVE_BYTES {
        return Err("更新包大小超出允许范围".into());
    }
    if asset.sha256.len() != 64 || !asset.sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("更新包校验值格式无效".into());
    }
    let base = Url::parse(manifest_url).map_err(|_| "更新清单地址无效".to_owned())?;
    let url = base.join(&asset.url).map_err(|_error| "更新包地址无效。")?;
    if !is_allowed_asset_url(&url, &base, allow_loopback_http) {
        return Err("更新包地址必须来自同一安全来源".into());
    }
    Ok(Manifest {
        version,
        notes: file.notes,
        asset: ManifestAsset {
            url,
            sha256: asset.sha256.to_ascii_lowercase(),
            size: asset.size,
        },
    })
}

fn is_allowed_asset_url(url: &Url, base: &Url, allow_loopback_http: bool) -> bool {
    match url.scheme() {
        // Release assets are named relative to `latest.json`; an absolute URL
        // may only stay on the manifest origin. Loopback test fixtures may use
        // their own host, but production never leaves GitHub.
        "https" => allow_loopback_http || same_origin(url, base),
        "http" => allow_loopback_http && is_loopback_host(url),
        _ => false,
    }
}

fn same_origin(left: &Url, right: &Url) -> bool {
    left.scheme() == right.scheme()
        && left.host_str() == right.host_str()
        && left.port_or_known_default() == right.port_or_known_default()
}

fn is_loopback_http(url: &Url) -> bool {
    url.scheme() == "http" && is_loopback_host(url)
}

fn is_loopback_host(url: &Url) -> bool {
    matches!(
        url.host_str(),
        Some("127.0.0.1" | "localhost" | "::1" | "[::1]")
    )
}

fn backoff_secs(failures: u32) -> i64 {
    match failures {
        0 | 1 => 6 * 60 * 60,
        2 => 12 * 60 * 60,
        _ => 24 * 60 * 60,
    }
}

fn auto_check_disabled_by_env() -> bool {
    std::env::var("GENSHIN_GO_APP_UPDATE_AUTO_CHECK").is_ok_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "off" | "none" | "false" | "0"
        )
    })
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            i64::try_from(duration.as_secs()).unwrap_or(i64::MAX)
        })
}

fn file_len(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |metadata| metadata.len())
}

fn truncate_file(path: &Path) -> Result<(), String> {
    match OpenOptions::new().write(true).truncate(true).open(path) {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "清理续传文件失败：{}",
            crate::error_text::io(&error)
        )),
    }
}

fn open_part(path: &Path, append: bool) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.create(true).write(true);
    if append {
        options.append(true);
    } else {
        options.truncate(true);
    }
    options
        .open(path)
        .map_err(|error| format!("打开更新包文件失败：{}", crate::error_text::io(&error)))
}

fn replay_prefix(path: &Path, download: &mut nsh_updater::Download) -> Result<(), String> {
    if file_len(path) == 0 {
        return Ok(());
    }
    let mut file = File::open(path)
        .map_err(|error| format!("读取续传文件失败：{}", crate::error_text::io(&error)))?;
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("读取续传文件失败：{}", crate::error_text::io(&error)))?;
        if read == 0 {
            break;
        }
        download
            .update(&buffer[..read])
            .map_err(|_error| "续传文件校验失败，请重新下载。".to_owned())?;
    }
    Ok(())
}

fn verify_file(path: &Path, sha256: &str, size: u64) -> bool {
    if file_len(path) != size {
        return false;
    }
    let mut download = nsh_updater::Download::new(sha256, Some(size));
    if replay_prefix(path, &mut download).is_err() {
        return false;
    }
    download.finish().is_ok()
}

fn content_range_start(response: &reqwest::Response) -> Option<u64> {
    let value = response
        .headers()
        .get(reqwest::header::CONTENT_RANGE)?
        .to_str()
        .ok()?;
    let rest = value.trim().strip_prefix("bytes ")?;
    let start = rest.split('-').next()?;
    start.parse().ok()
}

fn sha256_hex(bytes: &[u8]) -> String {
    nsh_updater::sha256(bytes)
}

/// Serves the offline UI fixture sequence: `valid`, `corrupt`, `timeout`,
/// `up-to-date`. The sequence restarts when the variable value changes.
fn next_fixture_step() -> Option<String> {
    static STEP: Mutex<Option<(String, usize)>> = Mutex::new(None);
    let sequence = std::env::var("GENSHIN_GO_APP_UPDATE_FIXTURE").ok()?;
    let steps = sequence
        .split(',')
        .map(str::trim)
        .filter(|step| !step.is_empty())
        .collect::<Vec<_>>();
    if steps.is_empty() {
        return None;
    }
    let mut state = STEP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let index = match state.as_mut() {
        Some((current, index)) if current == &sequence => {
            *index = index.saturating_add(1).min(steps.len() - 1);
            *index
        }
        _ => {
            *state = Some((sequence.clone(), 0));
            0
        }
    };
    Some(steps[index].to_owned())
}

fn fixture_manifest(
    step: &str,
    config: &AppUpdateConfig,
    channel: UpdateChannel,
) -> Result<Vec<u8>, String> {
    if step == "timeout" {
        return Err("检查更新超时".into());
    }
    if step == "corrupt" {
        return Ok(br#"{"schema":1,"broken":"#.to_vec());
    }
    let current = &config.current_version;
    let version = if step == "up-to-date" {
        current.to_string()
    } else if step == "valid" {
        format!(
            "{}.{}.{}",
            current.major,
            current.minor,
            current.patch.saturating_add(1)
        )
    } else {
        return Err(format!("未知的应用更新夹具：{step}"));
    };
    let asset_url = format!("https://{FIXTURE_ASSET_HOST}/{version}.zip");
    let manifest = serde_json::json!({
        "schema": MANIFEST_SCHEMA,
        "id": config.app_id,
        "version": version,
        "channel": channel,
        "notes": "离线夹具更新说明",
        "assets": {
            "windows-x86_64": {
                "url": asset_url,
                "sha256": sha256_hex(FIXTURE_ASSET),
                "size": u64::try_from(FIXTURE_ASSET.len()).unwrap_or_default(),
            }
        }
    });
    serde_json::to_vec(&manifest).map_err(|error| error.to_string())
}

fn is_fixture_asset(url: &Url) -> bool {
    std::env::var_os("GENSHIN_GO_APP_UPDATE_FIXTURE").is_some()
        && url.host_str() == Some(FIXTURE_ASSET_HOST)
}

async fn cancelled(receiver: &mut tokio::sync::watch::Receiver<bool>) {
    loop {
        if *receiver.borrow() {
            return;
        }
        if receiver.changed().await.is_err() {
            return;
        }
    }
}

#[cfg(target_os = "windows")]
fn available_bytes(path: &Path) -> Result<u64, String> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::PCWSTR};

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free = 0_u64;
    #[expect(
        unsafe_code,
        reason = "Windows reports free disk space through a UTF-16 path"
    )]
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&raw mut free), None, None) }
        .map_err(|_error| "无法读取磁盘可用空间".to_owned())?;
    Ok(free)
}

#[cfg(not(target_os = "windows"))]
fn available_bytes(_path: &Path) -> Result<u64, String> {
    Ok(u64::MAX)
}

#[cfg(test)]
mod tests;
