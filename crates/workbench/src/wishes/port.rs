//! Workbench seam for syncing official wish history from the game web cache.
//!
//! Production runs resolve the configured/discovered game directory and hand
//! the validated in-memory link to the shared bounded HTTP transport on a
//! blocking worker. The isolated fixture runtime replaces this port with a
//! scripted offline implementation.

use super::archive::Wish;
use super::cache;
use super::sync::{self as engine, SyncError, SyncOptions, SyncProgress};
use crate::error_text::Notice;
use crate::launcher::DesktopHost;
use crate::settings::Settings;
use genshin_go_core::http;
use std::{future::Future, path::PathBuf, pin::Pin, rc::Rc};

/// Loads locally stored record IDs for a UID.
pub(crate) type KnownIdsLoader = Rc<dyn Fn(&str) -> Result<Vec<String>, String>>;
/// Receives pool and fetched-count progress updates.
pub(crate) type SyncProgressSink = Rc<dyn Fn(SyncProgress)>;
/// Polled to cancel the run promptly.
pub(crate) type SyncCancelFlag = Rc<dyn Fn() -> bool>;

/// Input for one in-memory wish-history synchronization run.
pub(crate) struct WishSyncRequest {
    /// Currently selected local UID, if any.
    pub active_uid: Option<String>,
    /// Loads locally stored record IDs for a response UID.
    pub known_ids: KnownIdsLoader,
    /// Receives pool and fetched-count progress updates.
    pub progress: SyncProgressSink,
    /// Polled to cancel the run promptly.
    pub cancel: SyncCancelFlag,
}

/// Records fetched for one UID before transactional storage.
pub(crate) struct WishSyncFetched {
    /// UID reported by the fetched records, when one was observed.
    pub uid: Option<String>,
    /// Records not known locally at fetch time.
    pub wishes: Vec<Wish>,
}

/// Non-`Send` future returned by the single-threaded workbench bridge.
pub(crate) type WishSyncOperation =
    Pin<Box<dyn Future<Output = Result<WishSyncFetched, SyncError>>>>;

/// Narrow in-process seam between the wishes bridge and cache/HTTP fetching.
pub(crate) trait WishSyncPort {
    /// Starts one incremental sync operation.
    fn sync(&self, request: WishSyncRequest) -> WishSyncOperation;
}

/// Production port backed by the game cache scanner and shared HTTP client.
pub(crate) struct RealWishSync {
    settings: Settings,
    desktop: Option<Rc<dyn DesktopHost>>,
}

impl RealWishSync {
    /// Creates the production port with settings and optional discovery host.
    pub(crate) fn new(settings: Settings, desktop: Option<Rc<dyn DesktopHost>>) -> Self {
        Self { settings, desktop }
    }
}

impl WishSyncPort for RealWishSync {
    fn sync(&self, request: WishSyncRequest) -> WishSyncOperation {
        let mut game_dirs: Vec<PathBuf> = Vec::new();
        if let Ok(Some(directory)) = self.settings.default_directory() {
            game_dirs.push(directory);
        }
        if let Some(desktop) = &self.desktop
            && let Ok(discovered) = desktop.discover()
        {
            for directory in discovered {
                if !game_dirs.contains(&directory) {
                    game_dirs.push(directory);
                }
            }
        }
        Box::pin(async move {
            let link = tokio::task::spawn_blocking(move || cache::resolve_gacha_link(&game_dirs))
                .await
                .map_err(|_| SyncError::GameDirNotFound)??;
            let options = match SyncOptions::endpoint_override_from_env() {
                Some(endpoint) => SyncOptions::loopback(endpoint),
                None => SyncOptions::default(),
            };
            let transport = http::Client::new(http::Config::default());
            let active = request.active_uid;
            let known = request.known_ids;
            let cancel = request.cancel;
            let progress = request.progress;
            let existing = |uid: &str| (known)(uid);
            let cancelled = || (cancel)();
            let on_progress = |update: SyncProgress| (progress)(update);
            let result = engine::sync_gacha(
                &transport,
                &link,
                active.as_deref(),
                &existing,
                &cancelled,
                &on_progress,
                &options,
            )
            .await?;
            Ok(WishSyncFetched {
                uid: result.uid,
                wishes: result.wishes,
            })
        })
    }
}

/// Maps one sync failure to a stable structured code consumed by TSX.
pub(crate) const fn failure_code(error: &SyncError) -> &'static str {
    match error {
        SyncError::Cancelled => "cancelled",
        SyncError::GameDirNotFound => "game_dir_not_found",
        SyncError::CacheUnavailable => "cache_unavailable",
        SyncError::HistoryNotOpened => "history_not_opened",
        SyncError::AuthExpired => "auth_expired",
        SyncError::RateLimited => "rate_limited",
        SyncError::Network(_) => "network",
        SyncError::InvalidJson => "invalid_json",
        SyncError::Malformed => "malformed",
        SyncError::Rejected { .. } => "rejected",
        SyncError::UidMismatch { .. } => "uid_mismatch",
        SyncError::LocalData => "local_data",
    }
}

/// Maps one sync failure to concise player-facing copy without credentials.
pub(crate) fn failure_notice(error: &SyncError) -> Notice {
    match error {
        SyncError::Cancelled => Notice::info("已取消同步祈愿记录，本次结果未写入"),
        SyncError::GameDirNotFound => {
            Notice::danger("未找到游戏目录，请在游戏管理中选择正确的游戏目录")
        }
        SyncError::CacheUnavailable | SyncError::HistoryNotOpened => {
            Notice::danger("未在游戏内打开祈愿历史记录，请在游戏内打开祈愿历史记录后重试")
        }
        SyncError::AuthExpired => {
            Notice::danger("祈愿记录链接已过期，请在游戏内重新打开祈愿历史记录后重试")
        }
        SyncError::RateLimited => Notice::danger("请求过于频繁，请稍后重试"),
        SyncError::Network(_)
        | SyncError::InvalidJson
        | SyncError::Malformed
        | SyncError::Rejected { .. } => Notice::danger(engine::player_message(error)),
        SyncError::UidMismatch {
            active_uid,
            cached_uid,
        } => Notice::danger(format!(
            "游戏内祈愿记录属于 UID {cached_uid}，当前已选 UID {active_uid}，请先切换至 UID {cached_uid} 后再同步"
        )),
        SyncError::LocalData => Notice::danger("无法读取本机祈愿记录，请稍后重试"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_copy_names_both_uids_and_never_authkey() {
        let mismatch = SyncError::UidMismatch {
            active_uid: "123456789".into(),
            cached_uid: "987654321".into(),
        };
        let notice = failure_notice(&mismatch);
        assert!(notice.message().contains("123456789"));
        assert!(notice.message().contains("987654321"));
        assert!(!notice.message().contains("authkey"));
        let expired = failure_notice(&SyncError::AuthExpired);
        assert!(expired.message().contains("过期"));
        assert!(expired.message().contains("重新打开"));
        assert!(!expired.message().contains("authkey"));
        assert_eq!(failure_code(&mismatch), "uid_mismatch");
        assert_eq!(
            failure_code(&SyncError::GameDirNotFound),
            "game_dir_not_found"
        );
        assert_eq!(
            failure_code(&SyncError::HistoryNotOpened),
            "history_not_opened"
        );
        assert_eq!(failure_code(&SyncError::RateLimited), "rate_limited");
        assert_eq!(failure_code(&SyncError::Cancelled), "cancelled");
        let cancelled = failure_notice(&SyncError::Cancelled);
        assert!(cancelled.message().contains("未写入"));
        let status = failure_notice(&SyncError::Network(http::Error::Status(503)));
        assert!(status.message().contains("HTTP 503"));
        assert!(!status.message().contains("http://"));
        let rejected = failure_notice(&SyncError::Rejected { retcode: 400_001 });
        assert!(rejected.message().contains("400001"));
        assert!(!rejected.message().contains("authkey"));
        assert!(!rejected.message().contains("http://"));
        let invalid = failure_notice(&SyncError::InvalidJson);
        assert!(invalid.message().contains("无法解析"));
        let malformed = failure_notice(&SyncError::Malformed);
        assert!(malformed.message().contains("格式异常"));
        assert_ne!(status.message(), invalid.message());
        assert_ne!(invalid.message(), malformed.message());
    }
}
