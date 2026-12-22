//! Application update controller: version checks, background polling, download
//! progress, skipped versions, channel preferences, and install/rollback state.

use super::super::DesktopHost;
use super::SettingsStore;
use crate::app_update::{
    AppUpdateService, CheckOutcome, InstallOutcome, UpdateError, UpdateFailureKind, UpdatePhase,
    UpdateState, VersionRelation,
};
use crate::error_text::{Notice, danger};
use genshin_go_core::settings::UpdateChannel;
use nsh_core::element::desktop::quit;
use nsh_core::prelude::*;
use std::{future::Future, pin::Pin, rc::Rc, time::Duration};

/// Public release page offered when the app cannot install its own update.
const APP_RELEASE_URL: &str = "https://github.com/IannTao/genshin-go/releases";

type UpdateFuture = Pin<Box<dyn Future<Output = Result<CheckOutcome, UpdateError>> + 'static>>;

/// Async backend seam for the update service so controller transitions can be tested.
trait AppUpdateDriver: 'static {
    fn state(&self) -> UpdateState;
    fn check_now(&self, channel: UpdateChannel) -> UpdateFuture;
    fn check_after_channel_switch(&self, channel: UpdateChannel) -> UpdateFuture;
    fn cancel(&self) -> bool;
    fn skip_version(&self, version: &str);
    fn install_downloaded(&self) -> Result<InstallOutcome, UpdateError>;
    fn rollback(&self) -> Result<InstallOutcome, UpdateError>;
}

impl AppUpdateDriver for AppUpdateService {
    fn state(&self) -> UpdateState {
        AppUpdateService::state(self)
    }

    fn check_now(&self, channel: UpdateChannel) -> UpdateFuture {
        let service = self.clone();
        Box::pin(async move { service.check_now(channel).await })
    }

    fn check_after_channel_switch(&self, channel: UpdateChannel) -> UpdateFuture {
        let service = self.clone();
        Box::pin(async move { service.check_after_channel_switch(channel).await })
    }

    fn cancel(&self) -> bool {
        AppUpdateService::cancel(self)
    }

    fn skip_version(&self, version: &str) {
        AppUpdateService::skip_version(self, version);
    }

    fn install_downloaded(&self) -> Result<InstallOutcome, UpdateError> {
        AppUpdateService::install_downloaded(self)
    }

    fn rollback(&self) -> Result<InstallOutcome, UpdateError> {
        AppUpdateService::rollback(self)
    }
}

/// Visible state of the update card, including its transient dialogs and notices.
#[derive(Clone, Debug, PartialEq, Eq)]
struct AppUpdateViewState {
    update: UpdateState,
    notes_expanded: bool,
    confirming_beta: bool,
    confirming_rollback: bool,
    message: Option<Notice>,
}

impl AppUpdateViewState {
    fn new(update: UpdateState) -> Self {
        Self {
            update,
            notes_expanded: false,
            confirming_beta: false,
            confirming_rollback: false,
            message: None,
        }
    }

    fn sync_update(&mut self, next: UpdateState) -> bool {
        if self.update == next {
            false
        } else {
            self.update = next;
            true
        }
    }

    fn toggle_notes(&mut self) {
        self.notes_expanded = !self.notes_expanded;
    }

    fn request_beta_switch(&mut self) {
        self.confirming_beta = true;
    }

    fn cancel_beta_switch(&mut self) {
        self.confirming_beta = false;
    }

    #[cfg(test)]
    fn request_rollback(&mut self) {
        self.confirming_rollback = true;
    }

    fn cancel_rollback(&mut self) {
        self.confirming_rollback = false;
    }

    fn clear_message(&mut self) {
        self.message = None;
    }

    fn apply_install_outcome(
        &mut self,
        result: Result<InstallOutcome, UpdateError>,
        quit_after_start: bool,
    ) -> bool {
        match result {
            Ok(InstallOutcome::Simulated) => {
                self.message = Some(Notice::success("已模拟安装更新包。"));
                false
            }
            Ok(InstallOutcome::Started) => {
                self.message = Some(Notice::info("正在退出并安装更新，重启后会运行新版本。"));
                quit_after_start
            }
            Err(error) => {
                self.message = Some(danger(error.player_message()));
                false
            }
        }
    }

    fn apply_rollback_outcome(&mut self, result: Result<InstallOutcome, UpdateError>) -> bool {
        match result {
            Ok(InstallOutcome::Simulated) => {
                self.message = Some(Notice::success("已模拟回滚。"));
                false
            }
            Ok(InstallOutcome::Started) => {
                self.message = Some(Notice::info("正在退出并回滚，重启后会运行旧版本。"));
                true
            }
            Err(error) => {
                self.message = Some(danger(error.player_message()));
                false
            }
        }
    }

    fn apply_cancel(&mut self, cancelled: bool) {
        if !cancelled {
            self.message = Some(Notice::info("当前没有正在进行的更新下载。"));
        }
    }
}

/// Owns application-update polling, actions, and the update tab's dialog state.
#[derive(Clone)]
pub(super) struct AppUpdateController {
    store: SettingsStore,
    driver: Rc<dyn AppUpdateDriver>,
    state: Signal<AppUpdateViewState>,
}

impl AppUpdateController {
    pub(super) fn new(service: AppUpdateService, store: SettingsStore) -> Self {
        let driver: Rc<dyn AppUpdateDriver> = Rc::new(service);
        let state = signal(AppUpdateViewState::new(driver.state()));
        let polled = state;
        let polled_driver = Rc::clone(&driver);
        spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(250)).await;
                let Some(mut current) = polled.try_get() else {
                    break;
                };
                let next = polled_driver.state();
                if current.sync_update(next) && !polled.try_set(current) {
                    break;
                }
            }
        });
        Self {
            store,
            driver,
            state,
        }
    }

    fn modify(&self, change: impl FnOnce(&mut AppUpdateViewState)) {
        let Some(mut state) = self.state.try_get() else {
            return;
        };
        change(&mut state);
        let _ = self.state.try_set(state);
    }

    fn refresh(&self) {
        let next = self.driver.state();
        let Some(mut state) = self.state.try_get() else {
            return;
        };
        if state.sync_update(next) {
            let _ = self.state.try_set(state);
        }
    }

    pub(super) fn state(&self) -> UpdateState {
        self.state.get().update
    }

    pub(super) fn status_text(&self) -> String {
        update_status_text(&self.state.get().update)
    }

    pub(super) fn message(&self) -> Option<Notice> {
        update_message_text(&self.state.get())
    }

    pub(super) fn notes_expanded(&self) -> bool {
        self.state.get().notes_expanded
    }

    pub(super) fn toggle_notes(&self) {
        self.modify(AppUpdateViewState::toggle_notes);
    }

    pub(super) fn auto_check(&self) -> bool {
        self.store.settings().updates.app.auto_check
    }

    pub(super) fn toggle_auto_check(&self) {
        self.store.update(|settings| {
            settings.updates.app.auto_check = !settings.updates.app.auto_check;
        });
    }

    pub(super) fn channel(&self) -> UpdateChannel {
        self.store.settings().updates.app.channel
    }

    pub(super) fn request_channel(&self, channel: UpdateChannel) {
        match channel {
            UpdateChannel::Stable => {
                if self.channel() != UpdateChannel::Stable
                    && self.store.update(|settings| {
                        settings.updates.app.channel = UpdateChannel::Stable;
                    })
                {
                    self.run_check(UpdateChannel::Stable, true);
                }
            }
            UpdateChannel::Beta => {
                if self.channel() != UpdateChannel::Beta {
                    self.modify(AppUpdateViewState::request_beta_switch);
                }
            }
        }
    }

    pub(super) fn confirm_beta_switch(&self) {
        self.modify(AppUpdateViewState::cancel_beta_switch);
        if self.store.update(|settings| {
            settings.updates.app.channel = UpdateChannel::Beta;
        }) {
            self.run_check(UpdateChannel::Beta, true);
        }
    }

    pub(super) fn check(&self) {
        self.run_check(self.store.app_update().channel, false);
    }

    fn run_check(&self, channel: UpdateChannel, after_switch: bool) {
        self.modify(AppUpdateViewState::clear_message);
        let controller = self.clone();
        spawn(async move {
            let result = if after_switch {
                controller.driver.check_after_channel_switch(channel).await
            } else {
                controller.driver.check_now(channel).await
            };
            if let Err(error) = result {
                log::debug!("应用更新检查失败：{error}");
            }
            controller.refresh();
        });
    }

    pub(super) fn check_enabled(&self) -> bool {
        !matches!(
            self.state.get().update.phase,
            UpdatePhase::Checking | UpdatePhase::Downloading | UpdatePhase::Installing
        )
    }

    pub(super) fn cancel(&self) {
        let cancelled = self.driver.cancel();
        self.modify(|state| state.apply_cancel(cancelled));
    }

    pub(super) fn skip(&self, version: &str) {
        self.driver.skip_version(version);
        self.refresh();
    }

    pub(super) fn install(&self, quit_after_start: bool) {
        let result = self.driver.install_downloaded();
        self.refresh();
        let mut should_quit = false;
        self.modify(|state| {
            should_quit = state.apply_install_outcome(result, quit_after_start);
        });
        if should_quit {
            quit();
        }
    }

    pub(super) fn confirm_rollback(&self) {
        self.modify(AppUpdateViewState::cancel_rollback);
        self.rollback();
    }

    fn rollback(&self) {
        let result = self.driver.rollback();
        self.refresh();
        let mut should_quit = false;
        self.modify(|state| {
            should_quit = state.apply_rollback_outcome(result);
        });
        if should_quit {
            quit();
        }
    }

    pub(super) fn rollback_version(&self) -> Option<String> {
        let state = self.state.get();
        let previous = state.update.previous_version.clone()?;
        state.update.rollback_path.as_ref()?;
        Some(previous)
    }

    pub(super) fn open_release(&self, desktop: Option<&dyn DesktopHost>) {
        let result = match desktop {
            Some(desktop) => desktop.open_url(APP_RELEASE_URL),
            None => Err("当前环境不支持打开浏览器".into()),
        };
        if let Err(error) = result {
            self.modify(|state| {
                state.message = Some(danger(format!("无法打开发布页：{error}")));
            });
        }
    }
}

pub(super) fn update_status_text(state: &UpdateState) -> String {
    let version = state.version.clone().unwrap_or_default();
    match state.phase {
        UpdatePhase::Idle => state.last_check_at.map_or_else(
            || "尚未检查更新".to_owned(),
            |checked| format!("上次检查：{}", super::format_update_time(checked)),
        ),
        UpdatePhase::Checking => "正在检查更新…".to_owned(),
        UpdatePhase::UpToDate => {
            if state.version_relation == VersionRelation::Older {
                format!("通道最新版本 {version} 低于当前版本")
            } else if state.version_relation == VersionRelation::Newer
                && state.skipped_version.is_some()
                && state.skipped_version.as_deref() == state.version.as_deref()
            {
                format!("已跳过版本 {version}")
            } else {
                "已是最新版本".to_owned()
            }
        }
        UpdatePhase::Available => state.total_bytes.map_or_else(
            || format!("发现新版本 {version}"),
            |size| format!("发现新版本 {version}（{}）", super::format_megabytes(size)),
        ),
        UpdatePhase::Downloading => format!("正在下载更新 {version}"),
        UpdatePhase::Ready => format!("版本 {version} 已下载，重启后更新"),
        UpdatePhase::Installing => "正在退出并安装更新…".to_owned(),
        UpdatePhase::Done => "更新已完成。".to_owned(),
        UpdatePhase::Failed => "更新未完成".to_owned(),
    }
}

pub(super) fn update_skip_version(state: &UpdateState) -> Option<String> {
    if state.version_relation != VersionRelation::Newer {
        return None;
    }
    let version = state.version.clone()?;
    if state.skipped_version.as_deref() == Some(version.as_str()) {
        return None;
    }
    if !matches!(state.phase, UpdatePhase::Available | UpdatePhase::Ready) {
        return None;
    }
    Some(version)
}

fn update_message_text(state: &AppUpdateViewState) -> Option<Notice> {
    if let Some(notice) = state.message.clone() {
        return Some(notice);
    }
    if state.update.phase == UpdatePhase::Failed {
        let message = state.update.failure.map_or_else(
            || {
                state
                    .update
                    .message
                    .clone()
                    .unwrap_or_else(|| UpdateFailureKind::Other.player_message().to_owned())
            },
            |kind| kind.player_message().to_owned(),
        );
        return Some(danger(message));
    }
    state
        .update
        .message
        .clone()
        .map(|text| match state.update.phase {
            UpdatePhase::Done | UpdatePhase::UpToDate => Notice::success(text),
            UpdatePhase::Failed => danger(text),
            _ => Notice::info(text),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_failure_copy_names_the_read_only_directory() {
        assert_eq!(
            UpdateFailureKind::ReadOnlyDirectory.player_message(),
            "当前目录不可写，请从发布页手动下载新版本。"
        );
        assert_eq!(
            UpdateFailureKind::UnsupportedInstall.player_message(),
            "当前安装方式不支持应用内更新，请从发布页手动下载新版本。"
        );
        assert!(UpdateFailureKind::ReadOnlyDirectory.requires_release());
        assert!(UpdateFailureKind::UnsupportedInstall.requires_release());
    }

    #[test]
    fn update_failure_copy_distinguishes_timeout_disk_and_other_windows() {
        assert_eq!(
            UpdateFailureKind::DownloadTimeout.player_message(),
            "下载更新超时，请检查网络后重试；已下载的部分会保留。"
        );
        assert_eq!(
            UpdateFailureKind::CheckTimeout.player_message(),
            "检查更新超时，请检查网络后重试。"
        );
        assert_eq!(
            UpdateFailureKind::CheckFailed.player_message(),
            "检查更新失败，请检查网络后重试。"
        );
        assert_eq!(
            UpdateFailureKind::ManifestInvalid.player_message(),
            "更新信息无效，请稍后重试。"
        );
        assert_eq!(
            UpdateFailureKind::Storage.player_message(),
            "读取或保存更新文件失败，请检查磁盘后重试。"
        );
        assert_eq!(
            UpdateFailureKind::Busy.player_message(),
            "另一个启动器窗口正在更新，请关闭其他窗口后重试。"
        );
        assert_eq!(
            UpdateFailureKind::DiskFull.player_message(),
            "磁盘空间不足，请清理空间后重试。"
        );
        assert_eq!(
            UpdateFailureKind::Other.player_message(),
            "更新未完成，请稍后重试。"
        );
        assert!(!UpdateFailureKind::CheckTimeout.requires_release());
    }

    #[test]
    fn polling_replaces_only_the_update_snapshot_and_keeps_dialog_state() {
        let initial = UpdateState {
            phase: UpdatePhase::Available,
            version: Some("1.0.1".into()),
            ..UpdateState::default()
        };
        let mut state = AppUpdateViewState::new(initial.clone());
        state.toggle_notes();
        state.request_beta_switch();
        state.message = Some(Notice::info("notice"));

        assert!(!state.sync_update(initial));
        let next = UpdateState {
            phase: UpdatePhase::Downloading,
            version: Some("1.0.1".into()),
            downloaded_bytes: 42,
            ..UpdateState::default()
        };
        assert!(state.sync_update(next.clone()));
        assert_eq!(state.update, next);
        assert!(state.notes_expanded);
        assert!(state.confirming_beta);
        assert_eq!(state.message, Some(Notice::info("notice")));
        assert!(!state.sync_update(state.update.clone()));
    }

    #[test]
    fn install_outcomes_map_messages_and_quit_decision() {
        let mut state = AppUpdateViewState::new(UpdateState::default());
        assert!(!state.apply_install_outcome(Ok(InstallOutcome::Simulated), true));
        assert_eq!(state.message, Some(Notice::success("已模拟安装更新包。")));

        assert!(state.apply_install_outcome(Ok(InstallOutcome::Started), true));
        assert_eq!(
            state.message,
            Some(Notice::info("正在退出并安装更新，重启后会运行新版本。"))
        );
        assert!(!state.apply_install_outcome(Ok(InstallOutcome::Started), false));
        assert!(!state.apply_install_outcome(
            Err(UpdateError::new(UpdateFailureKind::ReadOnlyDirectory)),
            true
        ));
        assert_eq!(
            state.message,
            Some(danger("当前目录不可写，请从发布页手动下载新版本。"))
        );
    }

    #[test]
    fn rollback_and_cancel_outcomes_map_copy_and_quit_decision() {
        let mut state = AppUpdateViewState::new(UpdateState::default());
        assert!(!state.apply_rollback_outcome(Ok(InstallOutcome::Simulated)));
        assert_eq!(state.message, Some(Notice::success("已模拟回滚。")));
        assert!(state.apply_rollback_outcome(Ok(InstallOutcome::Started)));
        assert_eq!(
            state.message,
            Some(Notice::info("正在退出并回滚，重启后会运行旧版本。"))
        );
        assert!(!state.apply_rollback_outcome(Err(UpdateError::new(
            UpdateFailureKind::RollbackUnavailable
        ))));
        assert_eq!(state.message, Some(danger("没有可回滚的版本。")));

        state.clear_message();
        state.apply_cancel(true);
        assert_eq!(state.message, None);
        state.apply_cancel(false);
        assert_eq!(
            state.message,
            Some(Notice::info("当前没有正在进行的更新下载。"))
        );
    }

    #[test]
    fn update_dialogs_open_and_close_independently() {
        let mut state = AppUpdateViewState::new(UpdateState::default());
        state.request_beta_switch();
        assert!(state.confirming_beta);
        state.cancel_beta_switch();
        assert!(!state.confirming_beta);

        state.request_rollback();
        assert!(state.confirming_rollback);
        state.cancel_rollback();
        assert!(!state.confirming_rollback);
        state.request_rollback();
        assert!(state.confirming_rollback);
    }

    #[test]
    fn update_status_text_describes_each_phase_and_skipped_version() {
        assert_eq!(update_status_text(&UpdateState::default()), "尚未检查更新");
        let available = UpdateState {
            phase: UpdatePhase::Available,
            version: Some("1.0.1".into()),
            total_bytes: Some(12 * 1024 * 1024),
            ..UpdateState::default()
        };
        assert_eq!(update_status_text(&available), "发现新版本 1.0.1（12 MB）");
        let skipped = UpdateState {
            phase: UpdatePhase::UpToDate,
            version: Some("1.0.1".into()),
            version_relation: VersionRelation::Newer,
            skipped_version: Some("1.0.1".into()),
            ..UpdateState::default()
        };
        assert_eq!(update_status_text(&skipped), "已跳过版本 1.0.1");
        let older = UpdateState {
            phase: UpdatePhase::UpToDate,
            version: Some("1.0.1-beta.20261215.1".into()),
            version_relation: VersionRelation::Older,
            skipped_version: Some("1.0.1-beta.20261215.1".into()),
            ..UpdateState::default()
        };
        assert_eq!(
            update_status_text(&older),
            "通道最新版本 1.0.1-beta.20261215.1 低于当前版本"
        );
        let equal_with_old_skip = UpdateState {
            phase: UpdatePhase::UpToDate,
            version: Some("1.0.1".into()),
            skipped_version: Some("1.0.1".into()),
            ..UpdateState::default()
        };
        assert_eq!(update_status_text(&equal_with_old_skip), "已是最新版本");
        assert_eq!(
            update_status_text(&UpdateState {
                phase: UpdatePhase::Ready,
                version: Some("1.0.1".into()),
                ..UpdateState::default()
            }),
            "版本 1.0.1 已下载，重启后更新"
        );
    }

    #[test]
    fn update_status_text_keeps_unified_date_versions_complete() {
        let stable = UpdateState {
            phase: UpdatePhase::Available,
            version: Some("1.1.0-20261223".into()),
            total_bytes: Some(12 * 1024 * 1024),
            ..UpdateState::default()
        };
        assert_eq!(
            update_status_text(&stable),
            "发现新版本 1.1.0-20261223（12 MB）"
        );
        let beta = UpdateState {
            phase: UpdatePhase::Ready,
            version: Some("1.1.0-20261223.1".into()),
            ..UpdateState::default()
        };
        assert_eq!(
            update_status_text(&beta),
            "版本 1.1.0-20261223.1 已下载，重启后更新"
        );
    }

    #[test]
    fn skip_candidate_only_offers_available_or_ready_unskipped_versions() {
        let available = UpdateState {
            phase: UpdatePhase::Available,
            version: Some("1.0.1".into()),
            version_relation: VersionRelation::Newer,
            ..UpdateState::default()
        };
        assert_eq!(update_skip_version(&available), Some("1.0.1".into()));
        let mut skipped = available.clone();
        skipped.skipped_version = Some("1.0.1".into());
        assert_eq!(update_skip_version(&skipped), None);
        let mut checking = available.clone();
        checking.phase = UpdatePhase::Checking;
        assert_eq!(update_skip_version(&checking), None);
        assert_eq!(
            update_skip_version(&UpdateState {
                phase: UpdatePhase::Ready,
                version: Some("1.0.2".into()),
                version_relation: VersionRelation::Newer,
                ..UpdateState::default()
            }),
            Some("1.0.2".into())
        );
        assert_eq!(
            update_skip_version(&UpdateState {
                phase: UpdatePhase::Available,
                version: Some("1.0.0".into()),
                ..UpdateState::default()
            }),
            None
        );
    }

    #[test]
    fn message_text_prefers_transient_notice_and_friendly_failure() {
        let mut state = AppUpdateViewState::new(UpdateState {
            phase: UpdatePhase::Failed,
            failure: Some(UpdateFailureKind::CheckFailed),
            ..UpdateState::default()
        });
        assert_eq!(
            update_message_text(&state),
            Some(danger("检查更新失败，请检查网络后重试。"))
        );
        state.message = Some(Notice::success("已模拟回滚。"));
        assert_eq!(
            update_message_text(&state),
            Some(Notice::success("已模拟回滚。"))
        );
        state.message = None;
        state.update = UpdateState {
            phase: UpdatePhase::Done,
            message: Some("更新已完成。".into()),
            ..UpdateState::default()
        };
        assert_eq!(
            update_message_text(&state),
            Some(Notice::success("更新已完成。"))
        );
        state.update = UpdateState {
            phase: UpdatePhase::Downloading,
            message: Some("正在下载".into()),
            ..UpdateState::default()
        };
        assert_eq!(update_message_text(&state), Some(Notice::info("正在下载")));
    }
}
