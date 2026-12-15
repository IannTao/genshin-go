//! Game library hot-update controller: encyclopedia pack status, background and
//! manual refresh, reset confirmation, and the image cache controls on the
//! settings library tab.

use super::super::LibraryServices;
use super::SettingsStore;
use crate::encyclopedia::{Encyclopedia, RefreshOutcome, Source, Status};
use crate::error_text::{Notice, danger, local_db};
use crate::image_cache::{CacheLimit, ImageCache};
use genshin_go_ui::keyboard::FocusHandle;
use nsh_core::prelude::*;

#[cfg(not(test))]
const ENCYCLOPEDIA_AUTO_REFRESH_ENV: &str = "GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH";

/// Snapshot of the library tab's state, with pure transitions shared by the
/// controller and its unit tests.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LibrarySnapshot {
    status: Option<Status>,
    refreshing: bool,
    refresh_message: Option<Notice>,
    used_bytes: u64,
    limit: CacheLimit,
    cache_message: Option<Notice>,
    confirming_reset: bool,
}

impl LibrarySnapshot {
    fn open(encyclopedia: &Result<Encyclopedia, String>, image_cache: &ImageCache) -> Self {
        Self {
            status: encyclopedia.as_ref().ok().map(Encyclopedia::status),
            refreshing: false,
            refresh_message: encyclopedia
                .as_ref()
                .err()
                .map(|error| Notice::danger(local_db(error))),
            used_bytes: image_cache.used_bytes(),
            limit: image_cache.limit(),
            cache_message: None,
            confirming_reset: false,
        }
    }

    fn begin_refresh(&mut self) -> bool {
        if self.refreshing {
            return false;
        }
        self.refreshing = true;
        true
    }

    fn finish_refresh(&mut self, outcome: &RefreshOutcome, next: Status) {
        self.refreshing = false;
        self.refresh_message = match outcome {
            RefreshOutcome::Updated => Some(Notice::success(format!(
                "资料包已更新到版本 {}",
                next.game_version
            ))),
            RefreshOutcome::Failed(_) => None,
            RefreshOutcome::LocalOverride => {
                Some(Notice::info("当前使用自定义资料包，无需在线更新"))
            }
            RefreshOutcome::Busy => Some(Notice::info("正在检查更新，请稍候")),
        };
        self.status = Some(next);
    }

    fn begin_confirm_reset(&mut self) -> bool {
        if self.confirming_reset {
            return false;
        }
        self.confirming_reset = true;
        true
    }

    fn cancel_reset(&mut self) -> bool {
        if !self.confirming_reset {
            return false;
        }
        self.confirming_reset = false;
        true
    }

    fn close_reset_confirmation(&mut self) {
        self.confirming_reset = false;
    }

    fn finish_reset(&mut self, result: Result<(), String>, next_status: Option<Status>) {
        match result {
            Ok(()) => {
                if let Some(next) = next_status {
                    self.status = Some(next);
                }
                self.refresh_message = Some(Notice::success("已重置资料包缓存，当前使用内置资料"));
            }
            Err(error) => {
                self.refresh_message = Some(danger(format!("重置资料包缓存失败：{error}")));
            }
        }
    }

    fn apply_limit_result(
        &mut self,
        limit: CacheLimit,
        used_bytes: u64,
        result: Result<(), String>,
    ) {
        match result {
            Ok(()) => {
                self.limit = limit;
                self.used_bytes = used_bytes;
                self.cache_message = None;
            }
            Err(error) => self.cache_message = Some(danger(error)),
        }
    }

    fn apply_clear_result(&mut self, used_bytes: u64, result: Result<(), String>) {
        match result {
            Ok(()) => {
                self.used_bytes = used_bytes;
                self.cache_message = Some(Notice::success("已清理图片缓存"));
            }
            Err(error) => self.cache_message = Some(danger(error)),
        }
    }
}

/// Owns encyclopedia hot-update state and image cache controls for the library tab.
#[derive(Clone)]
pub(super) struct LibraryController {
    store: SettingsStore,
    encyclopedia: Result<Encyclopedia, String>,
    image_cache: ImageCache,
    status: Signal<Option<Status>>,
    refreshing: Signal<bool>,
    refresh_message: Signal<Option<Notice>>,
    used_bytes: Signal<u64>,
    limit: Signal<CacheLimit>,
    cache_message: Signal<Option<Notice>>,
    confirming_reset: Signal<bool>,
    reset_handle: Signal<Option<FocusHandle>>,
}

impl LibraryController {
    pub(super) fn new(services: LibraryServices, store: SettingsStore) -> Self {
        let LibraryServices {
            encyclopedia,
            image_cache,
        } = services;
        let initial = LibrarySnapshot::open(&encyclopedia, &image_cache);
        Self {
            store,
            encyclopedia,
            image_cache,
            status: signal(initial.status),
            refreshing: signal(initial.refreshing),
            refresh_message: signal(initial.refresh_message),
            used_bytes: signal(initial.used_bytes),
            limit: signal(initial.limit),
            cache_message: signal(initial.cache_message),
            confirming_reset: signal(initial.confirming_reset),
            reset_handle: signal(None),
        }
    }

    fn snapshot(&self) -> LibrarySnapshot {
        LibrarySnapshot {
            status: self.status.get_untracked(),
            refreshing: self.refreshing.get_untracked(),
            refresh_message: self.refresh_message.get_untracked(),
            used_bytes: self.used_bytes.get_untracked(),
            limit: self.limit.get_untracked(),
            cache_message: self.cache_message.get_untracked(),
            confirming_reset: self.confirming_reset.get_untracked(),
        }
    }

    fn apply_snapshot(&self, next: LibrarySnapshot) {
        let _ = self.status.try_set(next.status);
        let _ = self.refreshing.try_set(next.refreshing);
        let _ = self.refresh_message.try_set(next.refresh_message);
        let _ = self.used_bytes.try_set(next.used_bytes);
        let _ = self.limit.try_set(next.limit);
        let _ = self.cache_message.try_set(next.cache_message);
        let _ = self.confirming_reset.try_set(next.confirming_reset);
    }

    pub(super) fn status(&self) -> Option<Status> {
        self.status.get()
    }

    pub(super) fn refreshing(&self) -> bool {
        self.refreshing.get()
    }

    pub(super) fn refresh_message_signal(&self) -> Signal<Option<Notice>> {
        self.refresh_message
    }

    pub(super) fn used_bytes(&self) -> u64 {
        self.used_bytes.get()
    }

    pub(super) fn limit(&self) -> CacheLimit {
        self.limit.get()
    }

    pub(super) fn cache_message_signal(&self) -> Signal<Option<Notice>> {
        self.cache_message
    }

    pub(super) fn confirming_reset(&self) -> bool {
        self.confirming_reset.get()
    }

    pub(super) fn reset_enabled(&self) -> bool {
        reset_enabled_for(self.status.get().as_ref())
    }

    pub(super) fn set_reset_handle(&self, handle: Option<FocusHandle>) {
        let _ = self.reset_handle.try_set(handle);
    }

    pub(super) fn reset_restore_target(&self) -> Option<FocusHandle> {
        self.reset_handle.get_untracked()
    }

    pub(super) fn encyclopedia_version(&self) -> Option<String> {
        self.status
            .get_untracked()
            .map(|status| status.game_version)
    }

    pub(super) fn encyclopedia_auto_check(&self) -> bool {
        self.store.settings().updates.encyclopedia.auto_check
    }

    pub(super) fn toggle_encyclopedia_auto_check(&self) {
        self.store.update(|settings| {
            settings.updates.encyclopedia.auto_check = !settings.updates.encyclopedia.auto_check;
        });
    }

    pub(super) fn refresh(&self) {
        let Ok(encyclopedia) = self.encyclopedia.clone() else {
            return;
        };
        let mut snapshot = self.snapshot();
        if !snapshot.begin_refresh() {
            return;
        }
        self.apply_snapshot(snapshot);
        let controller = self.clone();
        spawn(async move {
            let outcome = encyclopedia.refresh().await;
            let next = encyclopedia.status();
            let mut snapshot = controller.snapshot();
            snapshot.finish_refresh(&outcome, next);
            controller.apply_snapshot(snapshot);
        });
    }

    #[cfg(not(test))]
    pub(super) fn auto_refresh_if_needed(&self) {
        let override_value = std::env::var(ENCYCLOPEDIA_AUTO_REFRESH_ENV).ok();
        let enabled = resolve_auto_refresh(
            self.store.settings().updates.encyclopedia.auto_check,
            override_value.as_deref(),
        );
        if enabled
            && self
                .encyclopedia
                .as_ref()
                .is_ok_and(Encyclopedia::needs_refresh)
        {
            self.refresh();
        }
    }

    pub(super) fn confirm_reset_encyclopedia(&self) {
        let mut snapshot = self.snapshot();
        if snapshot.begin_confirm_reset() {
            self.apply_snapshot(snapshot);
        }
    }

    pub(super) fn cancel_reset_encyclopedia(&self) {
        let mut snapshot = self.snapshot();
        if snapshot.cancel_reset() {
            self.apply_snapshot(snapshot);
        }
    }

    pub(super) fn perform_reset_encyclopedia(&self) {
        let mut snapshot = self.snapshot();
        snapshot.close_reset_confirmation();
        let result = match &self.encyclopedia {
            Ok(encyclopedia) => encyclopedia.reset_cache(),
            Err(error) => Err(error.clone()),
        };
        let next_status = result
            .as_ref()
            .ok()
            .and_then(|()| self.encyclopedia.as_ref().ok().map(Encyclopedia::status));
        snapshot.finish_reset(result, next_status);
        self.apply_snapshot(snapshot);
    }

    pub(super) fn set_limit(&self, limit: CacheLimit) {
        let result = self.image_cache.set_limit(limit);
        let actual_limit = self.image_cache.limit();
        let used_bytes = self.image_cache.used_bytes();
        let mut snapshot = self.snapshot();
        snapshot.apply_limit_result(actual_limit, used_bytes, result);
        self.apply_snapshot(snapshot);
    }

    pub(super) fn clear_cache(&self) {
        let result = self.image_cache.clear();
        let used_bytes = self.image_cache.used_bytes();
        let mut snapshot = self.snapshot();
        snapshot.apply_clear_result(used_bytes, result);
        self.apply_snapshot(snapshot);
    }
}

fn reset_enabled_for(status: Option<&Status>) -> bool {
    status.is_some_and(|status| matches!(status.source, Source::Downloaded | Source::Cache))
}

fn resolve_auto_refresh(configured: bool, override_value: Option<&str>) -> bool {
    override_value.map_or(configured, |value| {
        !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "off" | "none" | "false" | "0"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(source: Source) -> Status {
        Status {
            source,
            game_version: "7.0.0".into(),
            fetched_at: None,
            checked_at: None,
            warning: None,
            updating: false,
        }
    }

    fn snapshot() -> LibrarySnapshot {
        LibrarySnapshot {
            status: Some(status(Source::Bundled)),
            refreshing: false,
            refresh_message: None,
            used_bytes: 0,
            limit: CacheLimit::Mb256,
            cache_message: None,
            confirming_reset: false,
        }
    }

    #[test]
    fn saved_preference_decides_when_the_override_is_absent() {
        assert!(resolve_auto_refresh(true, None));
        assert!(!resolve_auto_refresh(false, None));
    }

    #[test]
    fn environment_override_beats_the_saved_preference() {
        for disabled in ["off", "none", "false", "0", " OFF "] {
            assert!(
                !resolve_auto_refresh(true, Some(disabled)),
                "{disabled:?} 应关闭自动检查"
            );
            assert!(
                !resolve_auto_refresh(false, Some(disabled)),
                "{disabled:?} 应关闭自动检查"
            );
        }
        for enabled in ["on", "true", "1", "yes"] {
            assert!(
                resolve_auto_refresh(false, Some(enabled)),
                "{enabled:?} 应覆盖已关闭的设置"
            );
        }
    }

    #[test]
    fn refresh_guards_reentry_and_maps_every_outcome() {
        let mut state = snapshot();
        assert!(state.begin_refresh());
        assert!(state.refreshing);
        assert!(!state.begin_refresh());

        state.finish_refresh(&RefreshOutcome::Updated, status(Source::Downloaded));
        assert!(!state.refreshing);
        assert_eq!(
            state.refresh_message,
            Some(Notice::success("资料包已更新到版本 7.0.0"))
        );
        assert_eq!(
            state.status.as_ref().map(|status| status.source),
            Some(Source::Downloaded)
        );

        state.begin_refresh();
        state.finish_refresh(
            &RefreshOutcome::Failed("offline".into()),
            status(Source::Bundled),
        );
        assert_eq!(state.refresh_message, None);
        assert_eq!(
            state.status.as_ref().map(|status| status.source),
            Some(Source::Bundled)
        );

        state.begin_refresh();
        state.finish_refresh(&RefreshOutcome::LocalOverride, status(Source::Local));
        assert_eq!(
            state.refresh_message,
            Some(Notice::info("当前使用自定义资料包，无需在线更新"))
        );

        state.begin_refresh();
        state.finish_refresh(&RefreshOutcome::Busy, status(Source::Cache));
        assert_eq!(
            state.refresh_message,
            Some(Notice::info("正在检查更新，请稍候"))
        );
    }

    #[test]
    fn reset_confirmation_flows_through_cancel_and_both_results() {
        let mut state = snapshot();
        assert!(!reset_enabled_for(state.status.as_ref()));
        assert!(state.begin_confirm_reset());
        assert!(state.confirming_reset);
        assert!(!state.begin_confirm_reset());
        assert!(state.cancel_reset());
        assert!(!state.confirming_reset);
        assert!(!state.cancel_reset());

        state.begin_confirm_reset();
        state.close_reset_confirmation();
        state.finish_reset(Ok(()), Some(status(Source::Bundled)));
        assert_eq!(
            state.refresh_message,
            Some(Notice::success("已重置资料包缓存，当前使用内置资料"))
        );
        assert_eq!(
            state.status.as_ref().map(|status| status.source),
            Some(Source::Bundled)
        );
        assert!(!reset_enabled_for(state.status.as_ref()));

        let previous = state.status.clone();
        state.finish_reset(Err("无法删除缓存".into()), Some(status(Source::Downloaded)));
        assert_eq!(
            state.refresh_message,
            Some(danger("重置资料包缓存失败：无法删除缓存"))
        );
        assert_eq!(state.status, previous);
    }

    #[test]
    fn reset_is_offered_only_for_downloaded_or_cached_packs() {
        for (source, expected) in [
            (Source::Downloaded, true),
            (Source::Cache, true),
            (Source::Bundled, false),
            (Source::Local, false),
        ] {
            let mut state = snapshot();
            state.status = Some(status(source));
            assert_eq!(
                reset_enabled_for(state.status.as_ref()),
                expected,
                "{source:?}"
            );
        }
    }

    #[test]
    fn image_cache_limit_and_clear_handle_success_and_failure() {
        let mut state = snapshot();
        state.apply_limit_result(CacheLimit::Mb512, 100, Ok(()));
        assert_eq!(state.limit, CacheLimit::Mb512);
        assert_eq!(state.used_bytes, 100);
        assert_eq!(state.cache_message, None);

        state.apply_limit_result(CacheLimit::Mb128, 0, Err("无法保存图片空间上限".into()));
        assert_eq!(state.limit, CacheLimit::Mb512);
        assert_eq!(state.used_bytes, 100);
        assert_eq!(state.cache_message, Some(danger("无法保存图片空间上限")));

        state.apply_clear_result(0, Ok(()));
        assert_eq!(state.used_bytes, 0);
        assert_eq!(state.cache_message, Some(Notice::success("已清理图片缓存")));

        state.apply_clear_result(0, Err("无法清理图片".into()));
        assert_eq!(state.cache_message, Some(danger("无法清理图片")));
    }
}
