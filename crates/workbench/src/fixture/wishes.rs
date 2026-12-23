//! Scripted offline wish-sync port used only by the isolated fixture host.

use crate::wishes::{
    archive::Wish,
    port::{WishSyncFetched, WishSyncOperation, WishSyncPort, WishSyncRequest},
    sync::{SyncError, SyncProgress},
};
use genshin_go_core::http;
use nsh_core::prelude::*;
use std::{rc::Rc, time::Duration};

use super::Environment;

/// Modes selectable from the fixture host controls.
pub(super) const SUCCESS: u32 = 0;
pub(super) const NO_DIRECTORY: u32 = 1;
pub(super) const NOT_OPENED: u32 = 2;
pub(super) const EXPIRED: u32 = 3;
pub(super) const RATE_LIMITED: u32 = 4;
pub(super) const NETWORK: u32 = 5;
pub(super) const UID_MISMATCH: u32 = 6;
pub(super) const REJECTED: u32 = 7;
pub(super) const INVALID_RESPONSE: u32 = 8;
pub(super) const HTTP_STATUS: u32 = 9;

pub(super) struct FixtureWishSync {
    environment: Rc<Environment>,
}

impl FixtureWishSync {
    pub(super) fn new(environment: Rc<Environment>) -> Self {
        Self { environment }
    }
}

impl WishSyncPort for FixtureWishSync {
    fn sync(&self, request: WishSyncRequest) -> WishSyncOperation {
        let mode = self.environment.wish_sync_mode.get_untracked();
        let fallback_uid = self.environment.wish_sync_uid.get_untracked();
        Box::pin(async move {
            timer(Duration::from_millis(25)).await;
            if (request.cancel)() {
                return Err(SyncError::Cancelled);
            }
            match mode {
                NO_DIRECTORY => return Err(SyncError::GameDirNotFound),
                NOT_OPENED => return Err(SyncError::HistoryNotOpened),
                EXPIRED => return Err(SyncError::AuthExpired),
                RATE_LIMITED => return Err(SyncError::RateLimited),
                NETWORK => return Err(SyncError::Network(http::Error::Connect)),
                REJECTED => return Err(SyncError::Rejected { retcode: 400_001 }),
                INVALID_RESPONSE => return Err(SyncError::InvalidJson),
                HTTP_STATUS => return Err(SyncError::Network(http::Error::Status(503))),
                _ => {}
            }
            let uid = if mode == UID_MISMATCH {
                "123450999".to_owned()
            } else {
                request
                    .active_uid
                    .clone()
                    .unwrap_or_else(|| fallback_uid.clone())
            };
            let wishes = fixture_wishes();
            let pools = [
                (crate::wishes::archive::Pool::Character, "301"),
                (crate::wishes::archive::Pool::Weapon, "302"),
                (crate::wishes::archive::Pool::Standard, "200"),
                (crate::wishes::archive::Pool::Beginner, "100"),
                (crate::wishes::archive::Pool::ChronicledAndLightrace, "500"),
            ];
            let mut fetched = 0usize;
            for (index, (pool, _code)) in pools.into_iter().enumerate() {
                (request.progress)(SyncProgress {
                    pool,
                    pool_index: index + 1,
                    pool_total: 5,
                    fetched,
                });
                timer(Duration::from_millis(120)).await;
                if (request.cancel)() {
                    return Err(SyncError::Cancelled);
                }
                if index == 0 {
                    fetched = wishes.len();
                    (request.progress)(SyncProgress {
                        pool,
                        pool_index: 1,
                        pool_total: 5,
                        fetched,
                    });
                }
            }
            if (request.cancel)() {
                return Err(SyncError::Cancelled);
            }
            Ok(WishSyncFetched {
                uid: Some(uid),
                wishes,
            })
        })
    }
}

fn fixture_wishes() -> Vec<Wish> {
    [
        (
            "9000000000000000003",
            "11401",
            "西风剑",
            "2025-10-05 09:58:00",
            "302",
            "4",
            "武器",
        ),
        (
            "9000000000000000002",
            "10000042",
            "刻晴",
            "2025-10-05 09:59:00",
            "301",
            "5",
            "角色",
        ),
        (
            "9000000000000000001",
            "10000002",
            "神里绫华",
            "2025-10-05 10:00:00",
            "301",
            "5",
            "角色",
        ),
    ]
    .into_iter()
    .filter_map(|(id, item_id, name, time, gacha_type, rank, item_type)| {
        let uigf = if gacha_type == "400" {
            "301"
        } else {
            gacha_type
        };
        let mut wish: Wish = serde_json::from_value(serde_json::json!({
            "id": id,
            "time": time,
            "item_id": item_id,
            "name": name,
            "gacha_type": gacha_type,
            "uigf_gacha_type": uigf,
            "rank_type": rank,
            "item_type": item_type,
            "count": "1"
        }))
        .ok()?;
        wish.normalize(8).ok()?;
        Some(wish)
    })
    .collect()
}
