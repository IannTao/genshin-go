//! Strongly typed projection bridge for the TSX wishes page.
//!
//! Reactive publishing and listener lifecycle follow
//! `docs/architecture/reactive-bridge.md` through `reactive_bridge`.
//!
//! Statistics, pity labels, filtering, pagination, item-name resolution and
//! record projections run in Rust over the shared local database snapshot.
//! Only the current overview or detail page crosses into `QuickJS`; the raw
//! wish history is never handed to TSX.

use super::archive::{Archive, Group, ItemKind, Pool, Rarity, Wish};
use super::port::{
    KnownIdsLoader, SyncCancelFlag, SyncProgressSink, WishSyncPort, WishSyncRequest,
};
use super::statistics::{self, PityRecord, PoolStatistics, RecordFilter};
use super::store;
use super::sync::SyncError;
use crate::encyclopedia::{Data, Encyclopedia};
use crate::error_text::{Notice, NoticeSnapshot, danger};
use crate::page_window::PageWindow;
use crate::profile::Profile;
use crate::reactive_bridge::{self, ReactiveChannel};
use crate::settings::Settings;
use chrono::{Duration, Utc};
use genshin_go_core::local_db::{ArchiveBucket, LocalDb};
use nsh_core::element::{open_url, pick_paths};
use nsh_core::file_dialog::{FileFilter, OpenDialog};
use nsh_core::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

const PAGE_SIZE: usize = 50;
const UIGF_STANDARD_URL: &str = "https://uigf.org/zh/standards/UIGF.html";

/// Link projection for one wish item resolved in the encyclopedia.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct LinkProjection {
    /// Encyclopedia category key.
    pub category: String,
    /// Stable encyclopedia slug.
    pub slug: String,
    /// Display name.
    pub name: String,
    /// Trail label shown in detail headers.
    pub trail_name: String,
}

/// One five- or four-star pity record row.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ProgressRecord {
    /// Internal item identifier.
    pub item_id: String,
    /// Item kind key: `character`, `weapon` or `unknown`.
    pub kind: String,
    /// Player-facing item kind label.
    pub kind_label: String,
    /// Resolved display name.
    pub name: String,
    /// Draws since the previous same-rarity record.
    pub draws: usize,
    /// Formatted draws label.
    pub draws_label: String,
    /// Normalized pity ratio for progress bars.
    pub ratio: f32,
    /// Tier key: `good`, `mid` or `high`.
    pub tier: String,
    /// Optional UP marker label.
    pub up_label: Option<String>,
    /// Encyclopedia link target, when resolved.
    pub target: Option<LinkProjection>,
}

/// Statistics block shown inside one wish pool card.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PoolStatisticsProjection {
    /// Captured date range label.
    pub date_range: String,
    /// Heading for the average statistic.
    pub average_title: String,
    /// Average draw summary.
    pub average_label: String,
    /// Five-star statistic summary.
    pub five_label: String,
    /// Four-star statistic summary.
    pub four_label: String,
    /// Three-star statistic summary.
    pub three_label: String,
    /// Unknown-rarity summary, when present.
    pub unknown_label: Option<String>,
    /// Small pity rate summary, for character events.
    pub small_pity_rate: Option<String>,
    /// Small pity wins count.
    pub small_pity_wins: usize,
    /// Small pity attempts count.
    pub small_pity_attempts: usize,
    /// Character guarantee state key.
    pub guarantee_state: String,
    /// Character guarantee display label.
    pub guarantee_label: String,
}

/// One pity meter projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PityProjection {
    /// Full pity description.
    pub label: String,
    /// Compact pity label.
    pub short: String,
    /// Normalized pity ratio.
    pub ratio: f32,
    /// Tier key: `good`, `mid` or `high`.
    pub tier: String,
}

/// Five- and four-star pity projections of one pool.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PoolPityProjection {
    /// Five-star pity meter.
    pub five: PityProjection,
    /// Four-star pity meter.
    pub four: PityProjection,
}

/// One pool overview card.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PoolCard {
    /// Pool key.
    pub key: String,
    /// Pool display name.
    pub label: String,
    /// Card test id.
    pub card_test_id: String,
    /// Filter chip label.
    pub filter_label: String,
    /// Filter chip test id.
    pub filter_test_id: String,
    /// Five-star toggle test id.
    pub five_toggle_test_id: String,
    /// Four-star toggle test id.
    pub four_toggle_test_id: String,
    /// Progress list test id.
    pub progress_test_id: String,
    /// Total wish count in this pool.
    pub total: usize,
    /// Statistics block.
    pub stats: PoolStatisticsProjection,
    /// Pity meters.
    pub pity: PoolPityProjection,
    /// Five-star progress records.
    pub five_records: Vec<ProgressRecord>,
    /// Four-star progress records.
    pub four_records: Vec<ProgressRecord>,
}

/// Overview across all wish pools.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct WishesOverview {
    /// Active UID.
    pub uid: String,
    /// Total wish records.
    pub total: usize,
    /// Ordered pool cards.
    pub pools: Vec<PoolCard>,
}

/// One pool filter count chip.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PoolCount {
    /// Pool key.
    pub key: String,
    /// Pool display name.
    pub label: String,
    /// Test id.
    pub test_id: String,
    /// Record count.
    pub count: usize,
}

/// Complete reactive wishes snapshot.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct WishesSnapshot {
    /// Monotonic channel revision stamped on publish.
    pub revision: u64,
    /// Data revision from the workbench.
    pub data_revision: u64,
    /// Active UID, when selected.
    pub active_uid: Option<String>,
    /// Known UID spaces.
    pub uids: Vec<String>,
    /// User-ordered pool keys.
    pub pool_order: Vec<String>,
    /// Last sync label for the active UID.
    pub last_sync: Option<String>,
    /// Snapshot load error, when present.
    pub error: Option<String>,
    /// Whether the active UID has records.
    pub has_records: bool,
    /// Total records for the active UID.
    pub total_records: usize,
    /// Overview computation error, when present.
    pub overview_error: Option<String>,
    /// Pool overview, when computed.
    pub overview: Option<WishesOverview>,
    /// Pool filter counts.
    pub pool_counts: Vec<PoolCount>,
    /// Sync progress view.
    pub sync: WishSyncProgress,
}

/// Sync progress projection inside the wishes snapshot.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct WishSyncProgress {
    /// Whether sync is running.
    pub running: bool,
    /// Whether cancellation was requested.
    pub cancelling: bool,
    /// Sync stage key.
    pub stage: String,
    /// Current pool key.
    pub pool_key: String,
    /// Current pool label.
    pub pool_label: String,
    /// Current pool index.
    pub pool_index: usize,
    /// Total pools to fetch.
    pub pool_total: usize,
    /// Fetched record count.
    pub fetched: usize,
}

/// Outcome of one wish sync action.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct WishSyncOutcome {
    /// Outcome status key.
    pub status: String,
    /// Stable failure or result code.
    pub code: Option<String>,
    /// Cached UID reported by a mismatch.
    pub cached_uid: Option<String>,
    /// Player-facing notice.
    pub notice: Option<NoticeSnapshot>,
    /// Added record count.
    pub added: Option<usize>,
    /// Synced UID.
    pub uid: Option<String>,
    /// Refreshed snapshot.
    pub snapshot: Option<WishesSnapshot>,
}

/// Outcome of persisting the pool order.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PoolOrderOutcome {
    /// Whether saving succeeded.
    pub ok: bool,
    /// Player-facing notice.
    pub notice: Option<NoticeSnapshot>,
    /// Refreshed snapshot.
    pub snapshot: Option<WishesSnapshot>,
}

/// Outcome of clearing the active UID's wishes.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ClearWishesOutcome {
    /// Outcome status key.
    pub status: String,
    /// Backup path written before clearing.
    pub backup: Option<String>,
    /// Removed record count.
    pub removed: Option<usize>,
    /// Player-facing notice.
    pub notice: Option<NoticeSnapshot>,
    /// Refreshed snapshot.
    pub snapshot: Option<WishesSnapshot>,
}

/// Outcome of switching the active UID from the wishes page.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct SwitchUidOutcome {
    /// Whether switching succeeded.
    pub ok: bool,
    /// Player-facing notice.
    pub notice: Option<NoticeSnapshot>,
    /// Refreshed snapshot.
    pub snapshot: Option<WishesSnapshot>,
}

/// Result of subscribing to the wishes bridge.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct WishesSubscription {
    /// Subscription token.
    pub token: u32,
    /// Snapshot at subscription time.
    pub snapshot: WishesSnapshot,
}

/// One row of the wish detail table.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DetailRow {
    /// Wish record id.
    pub id: String,
    /// Internal item id.
    pub item_id: String,
    /// Resolved item name.
    pub name: String,
    /// Item kind key.
    pub kind: String,
    /// Item kind label.
    pub kind_label: String,
    /// Pool key.
    pub pool_key: String,
    /// Pool label.
    pub pool_label: String,
    /// Rarity key.
    pub rarity_key: String,
    /// Rarity label.
    pub rarity_label: String,
    /// Rarity number.
    pub rarity: u32,
    /// Pity watermark.
    pub watermark: String,
    /// UTC+8 display time.
    pub time_utc8: String,
    /// Encyclopedia link target, when resolved.
    pub target: Option<LinkProjection>,
}

/// Request for one filtered wish detail page.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DetailRequest {
    /// Pool key filter.
    pub pool: Option<String>,
    /// Rarity key filter.
    pub rarity: Option<String>,
    /// Item kind filter.
    pub kind: Option<String>,
    /// Search text.
    pub query: Option<String>,
    /// Zero-based page index.
    pub page: Option<usize>,
}

/// One filtered wish detail page.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct DetailResponse {
    /// Whether the request succeeded.
    pub ok: bool,
    /// Error message, when failed.
    pub error: Option<String>,
    /// Filtered total.
    pub total: usize,
    /// Current page index.
    pub page: usize,
    /// Total page count.
    pub page_count: usize,
    /// Page size.
    pub page_size: usize,
    /// Detail rows.
    pub rows: Vec<DetailRow>,
}

/// One record group option in the import dialog.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PendingGroup {
    /// Group index.
    pub index: usize,
    /// Group label.
    pub label: String,
    /// Whether selected.
    pub selected: bool,
    /// Timezone label.
    pub timezone_label: String,
}

/// One explicit target UID option.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PendingTargetOption {
    /// Target UID.
    pub uid: String,
    /// Whether selected.
    pub selected: bool,
}

/// Import plan summary.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PendingPlan {
    /// Whether a target UID is available.
    pub has_target: bool,
    /// Plan summary.
    pub summary: Option<String>,
    /// Added record count.
    pub added: usize,
    /// Duplicate record count.
    pub duplicate: usize,
    /// Conflict record count.
    pub conflict: usize,
    /// Whether conflicts exist.
    pub conflicts: bool,
    /// Whether changes exist.
    pub has_changes: bool,
    /// Error message.
    pub error: Option<String>,
    /// Plan note.
    pub note: Option<String>,
}

/// Pending import dialog projection.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PendingImport {
    /// Source file path.
    pub source_path: String,
    /// Skipped UIGF sections.
    pub skipped: Vec<String>,
    /// Record groups.
    pub groups: Vec<PendingGroup>,
    /// Timezone label.
    pub timezone_label: String,
    /// Target mode key.
    pub target_mode: String,
    /// Target UID.
    pub target_uid: Option<String>,
    /// Target description text.
    pub target_text: String,
    /// Target UID options.
    pub target_options: Vec<PendingTargetOption>,
    /// Import plan summary.
    pub plan: PendingPlan,
}

/// Result of selecting a pending import group or target.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PendingSelection {
    /// Whether selection succeeded.
    pub ok: bool,
    /// Updated pending import.
    pub pending: Option<PendingImport>,
}

/// Outcome of starting, confirming or cancelling an import.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ImportOutcome {
    /// Outcome status key.
    pub status: String,
    /// Player-facing notice.
    pub notice: Option<NoticeSnapshot>,
    /// Pending import projection.
    pub pending: Option<PendingImport>,
    /// Refreshed snapshot.
    pub snapshot: Option<WishesSnapshot>,
}

/// Result of picking a UIGF file.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct PickFileResponse {
    /// Selected file path.
    pub path: Option<String>,
    /// Picker error.
    pub error: Option<String>,
}

/// Outcome of exporting wish records.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct ExportOutcome {
    /// Whether the export was cancelled.
    pub cancelled: Option<bool>,
    /// Player-facing notice.
    pub notice: Option<NoticeSnapshot>,
}

/// Simple `{ ok }` outcome.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub(crate) struct OkOutcome {
    /// Whether the action succeeded.
    pub ok: bool,
}

#[derive(Clone)]
struct LoadedRecords {
    uid: String,
    revision: u64,
    records: Rc<Vec<Wish>>,
    watermarks: Rc<BTreeMap<String, String>>,
}

struct PendingImportState {
    source_path: String,
    archive: Rc<Archive>,
    group: usize,
    target: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SyncView {
    running: bool,
    cancelling: bool,
    stage: &'static str,
    pool_key: &'static str,
    pool_label: String,
    pool_index: usize,
    pool_total: usize,
    fetched: usize,
}

impl Default for SyncView {
    fn default() -> Self {
        Self {
            running: false,
            cancelling: false,
            stage: "idle",
            pool_key: "",
            pool_label: String::new(),
            pool_index: 0,
            pool_total: 0,
            fetched: 0,
        }
    }
}

impl SyncView {
    fn projection(&self) -> WishSyncProgress {
        WishSyncProgress {
            running: self.running,
            cancelling: self.cancelling,
            stage: self.stage.to_owned(),
            pool_key: self.pool_key.to_owned(),
            pool_label: self.pool_label.clone(),
            pool_index: self.pool_index,
            pool_total: self.pool_total,
            fetched: self.fetched,
        }
    }
}

#[derive(Clone)]
pub(crate) struct WishesBridge {
    db: Result<LocalDb, String>,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    encyclopedia: Option<Encyclopedia>,
    settings: Settings,
    pool_order: Signal<Vec<String>>,
    last_sync: Signal<BTreeMap<String, String>>,
    wish_sync: Rc<dyn WishSyncPort>,
    sync_view: Signal<SyncView>,
    sync_cancel: Rc<RefCell<Option<Rc<Cell<bool>>>>>,
    loaded: Rc<RefCell<Option<LoadedRecords>>>,
    pending: Rc<RefCell<Option<PendingImportState>>>,
    profile_mirror: Rc<RefCell<Profile>>,
    revision_mirror: Rc<Cell<u64>>,
}

pub(crate) struct WishesChannel;

impl ReactiveChannel for WishesChannel {
    type Bridge = WishesBridge;
    type Snapshot = WishesSnapshot;

    fn stamp(snapshot: &WishesSnapshot, revision: u64) -> WishesSnapshot {
        let mut stamped = snapshot.clone();
        stamped.revision = revision;
        stamped
    }
}
impl WishesBridge {
    pub(crate) fn new(
        db: Result<LocalDb, String>,
        profile: Signal<Profile>,
        revision: Signal<u64>,
        encyclopedia: Option<Encyclopedia>,
        wish_sync: Rc<dyn WishSyncPort>,
        settings: Settings,
    ) -> Self {
        let snapshot = settings.snapshot();
        let pool_order = normalize_pool_order(&snapshot.wishes_pool_order);
        let last_sync = snapshot.wishes_last_sync;
        Self {
            db,
            profile,
            revision,
            encyclopedia,
            settings,
            pool_order: signal(pool_order),
            last_sync: signal(last_sync),
            wish_sync,
            sync_view: signal(SyncView::default()),
            sync_cancel: Rc::new(RefCell::new(None)),
            loaded: Rc::new(RefCell::new(None)),
            pending: Rc::new(RefCell::new(None)),
            profile_mirror: Rc::new(RefCell::new(Profile::default())),
            revision_mirror: Rc::new(Cell::new(0)),
        }
    }

    pub(crate) fn install(&self) {
        reactive_bridge::install::<WishesChannel>(self.clone());
    }

    fn published_snapshot(&self) -> WishesSnapshot {
        reactive_bridge::publish::<WishesChannel>(&self.snapshot())
    }

    fn data(&self) -> Option<std::sync::Arc<Data>> {
        self.encyclopedia.as_ref()?.data().ok()
    }

    fn load_records(&self, uid: &str, revision: u64) -> Result<LoadedRecords, String> {
        if let Some(cached) = self.loaded.borrow().as_ref()
            && cached.uid == uid
            && cached.revision == revision
        {
            return Ok(cached.clone());
        }
        let db = self.db.as_ref().map_err(Clone::clone)?;
        let records = store::load_uid(db, uid)?;
        let watermarks = Rc::new(statistics::watermarks(&records));
        let loaded = LoadedRecords {
            uid: uid.to_owned(),
            revision,
            records: Rc::new(records),
            watermarks,
        };
        *self.loaded.borrow_mut() = Some(loaded.clone());
        Ok(loaded)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one snapshot builder keeps the profile, statistics and pool projections together"
    )]
    fn snapshot(&self) -> WishesSnapshot {
        let profile = self.profile.get();
        let revision = self.revision.get();
        *self.profile_mirror.borrow_mut() = profile.clone();
        self.revision_mirror.set(revision);
        let sync = self.sync_view.get().projection();
        let pool_order = self.pool_order.get();
        let last_sync = self.last_sync.get();
        let uids = profile.uids.clone();
        let last_sync_for = |uid: Option<&str>| -> Option<String> {
            uid.and_then(|uid| last_sync.get(uid)).cloned()
        };
        let Some(uid) = profile.active_uid.clone() else {
            return WishesSnapshot {
                revision: 0_u64,
                data_revision: revision,
                active_uid: None,
                uids,
                pool_order,
                last_sync: None,
                error: None,
                has_records: false,
                total_records: 0,
                overview_error: None,
                overview: None,
                pool_counts: Vec::new(),
                sync,
            };
        };
        if let Err(error) = &self.db {
            return WishesSnapshot {
                revision: 0_u64,
                data_revision: revision,
                active_uid: Some(uid.clone()),
                uids,
                pool_order,
                last_sync: last_sync_for(Some(uid.as_str())),
                error: Some(error.clone()),
                has_records: false,
                total_records: 0,
                overview_error: None,
                overview: None,
                pool_counts: Vec::new(),
                sync,
            };
        }
        let loaded = match self.load_records(&uid, revision) {
            Ok(loaded) => loaded,
            Err(error) => {
                return WishesSnapshot {
                    revision: 0_u64,
                    data_revision: revision,
                    active_uid: Some(uid.clone()),
                    uids,
                    pool_order,
                    last_sync: last_sync_for(Some(uid.as_str())),
                    error: Some(danger(error).message().to_owned()),
                    has_records: false,
                    total_records: 0,
                    overview_error: None,
                    overview: None,
                    pool_counts: Vec::new(),
                    sync,
                };
            }
        };
        let total = loaded.records.len();
        let counts = statistics::pool_counts(&loaded.records);
        let pool_counts = Pool::ALL
            .into_iter()
            .map(|pool| {
                let meta = pool.meta();
                PoolCount {
                    key: pool_key(pool).to_owned(),
                    label: meta.filter_label.to_owned(),
                    test_id: meta.filter_test_id.to_owned(),
                    count: counts.get(&pool).copied().unwrap_or(0),
                }
            })
            .collect::<Vec<_>>();
        if total == 0 {
            return WishesSnapshot {
                revision: 0_u64,
                data_revision: revision,
                active_uid: Some(uid.clone()),
                uids,
                pool_order,
                last_sync: last_sync_for(Some(uid.as_str())),
                error: None,
                has_records: false,
                total_records: 0,
                overview_error: None,
                overview: None,
                pool_counts,
                sync,
            };
        }
        let data = self.data();
        let growth = data.as_deref().and_then(Data::growth);
        match statistics::summarize(&loaded.records, growth) {
            Ok(pools) => {
                let cards = Pool::OVERVIEW
                    .into_iter()
                    .map(|pool| pool_card_json(pool, pools.get(&pool), data.as_deref()))
                    .collect::<Vec<_>>();
                let overview = WishesOverview {
                    uid: uid.clone(),
                    total,
                    pools: cards,
                };
                WishesSnapshot {
                    revision: 0_u64,
                    data_revision: revision,
                    active_uid: Some(uid.clone()),
                    uids,
                    pool_order,
                    last_sync: last_sync_for(Some(uid.as_str())),
                    error: None,
                    has_records: true,
                    total_records: total,
                    overview_error: None,
                    overview: Some(overview),
                    pool_counts,
                    sync,
                }
            }
            Err(error) => WishesSnapshot {
                revision: 0_u64,
                data_revision: revision,
                active_uid: Some(uid.clone()),
                uids,
                pool_order,
                last_sync: last_sync_for(Some(uid.as_str())),
                error: None,
                has_records: true,
                total_records: total,
                overview_error: Some(danger(error).message().to_owned()),
                overview: None,
                pool_counts,
                sync,
            },
        }
    }

    fn detail(&self, request: &DetailRequest) -> DetailResponse {
        let Some(uid) = self.profile_mirror.borrow().active_uid.clone() else {
            return DetailResponse {
                ok: false,
                error: Some("尚未选择游戏 UID".to_owned()),
                ..DetailResponse::default()
            };
        };
        let revision = self.revision_mirror.get();
        let loaded = match self.load_records(&uid, revision) {
            Ok(loaded) => loaded,
            Err(error) => {
                return DetailResponse {
                    ok: false,
                    error: Some(danger(error).message().to_owned()),
                    ..DetailResponse::default()
                };
            }
        };
        let filter = RecordFilter {
            pool: request.pool.as_deref().and_then(pool_from_key),
            rarity: request.rarity.as_deref().and_then(rarity_from_key),
            kind: request.kind.as_deref().and_then(kind_from_key),
            query: request.query.clone().unwrap_or_default(),
        };
        let filtered = statistics::filter_records(&loaded.records, &filter);
        let total = filtered.len();
        let requested_page = request.page.unwrap_or(0);
        let window = PageWindow::new(total, PAGE_SIZE, requested_page);
        let data = self.data();
        let rows = window
            .slice(&filtered)
            .iter()
            .map(|wish| {
                let watermark = loaded.watermarks.get(&wish.id).map_or("?", String::as_str);
                detail_row_json(wish, watermark, data.as_deref())
            })
            .collect::<Vec<_>>();
        DetailResponse {
            ok: true,
            error: None,
            total,
            page: window.index,
            page_count: window.pages,
            page_size: window.per_page,
            rows,
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one pending-import projection keeps group, target and preview sections together"
    )]
    fn pending_projection(&self, pending: &PendingImportState) -> PendingImport {
        let profile = self.profile.get_untracked();
        let groups = pending
            .archive
            .groups
            .iter()
            .enumerate()
            .map(|(index, group)| PendingGroup {
                index,
                label: group_label(index, group),
                selected: index == pending.group,
                timezone_label: format!("原始时区：{}", group.timezone_label()),
            })
            .collect::<Vec<_>>();
        let timezone_label = pending
            .archive
            .groups
            .get(pending.group)
            .map_or_else(String::new, |group| {
                format!("原始时区：{}", group.timezone_label())
            });
        let group = pending.archive.groups.get(pending.group);
        let (target_mode, target_uid, target_text, target_options) = match group {
            None => (
                "missing",
                None,
                "请选择有效的原神记录组".to_owned(),
                Vec::new(),
            ),
            Some(group) => match group.uid.as_deref() {
                Some(uid) if profile.uids.iter().any(|candidate| candidate == uid) => (
                    "fixed",
                    Some(uid.to_owned()),
                    format!("目标 UID：{uid}"),
                    Vec::new(),
                ),
                Some(uid) => (
                    "needs-space",
                    Some(uid.to_owned()),
                    format!("请先创建 UID {uid} 的数据空间"),
                    Vec::new(),
                ),
                None if profile.uids.is_empty() => (
                    "no-spaces",
                    None,
                    "文件 UID 无法识别，请先创建一个 UID 数据空间".to_owned(),
                    Vec::new(),
                ),
                None => {
                    let selected = effective_target(
                        &pending.archive,
                        pending.group,
                        &profile,
                        &pending.target,
                    );
                    let options = profile
                        .uids
                        .iter()
                        .map(|uid| PendingTargetOption {
                            uid: uid.clone(),
                            selected: selected.as_deref() == Some(uid.as_str()),
                        })
                        .collect::<Vec<_>>();
                    (
                        "choose",
                        selected,
                        "文件 UID 无法识别，请明确选择导入目标".to_owned(),
                        options,
                    )
                }
            },
        };
        let plan = match group.and_then(|group| {
            effective_target(&pending.archive, pending.group, &profile, &pending.target)
                .map(|uid| (uid, group))
        }) {
            None => PendingPlan {
                has_target: false,
                summary: None,
                added: 0,
                duplicate: 0,
                conflict: 0,
                conflicts: false,
                has_changes: false,
                error: None,
                note: Some("请选择目标 UID 后再导入".to_owned()),
            },
            Some((uid, group)) => match self.db.as_ref() {
                Err(error) => PendingPlan {
                    has_target: true,
                    summary: None,
                    added: 0,
                    duplicate: 0,
                    conflict: 0,
                    conflicts: false,
                    has_changes: false,
                    error: Some(danger(error).message().to_owned()),
                    note: None,
                },
                Ok(db) => match store::preview(db, &uid, group) {
                    Ok(plan) => PendingPlan {
                        has_target: true,
                        summary: Some(plan.summary()),
                        added: plan.additions_count(),
                        duplicate: plan.duplicates_count(),
                        conflict: plan.conflicts_count(),
                        conflicts: plan.has_conflicts(),
                        has_changes: plan.has_changes(),
                        error: None,
                        note: None,
                    },
                    Err(error) => PendingPlan {
                        has_target: true,
                        summary: None,
                        added: 0,
                        duplicate: 0,
                        conflict: 0,
                        conflicts: false,
                        has_changes: false,
                        error: Some(danger(error).message().to_owned()),
                        note: None,
                    },
                },
            },
        };
        PendingImport {
            source_path: pending.source_path.clone(),
            skipped: pending
                .archive
                .skipped
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            groups,
            timezone_label,
            target_mode: target_mode.to_owned(),
            target_uid,
            target_text,
            target_options,
            plan,
        }
    }
    fn start_import(&self, raw_path: &str) -> ImportOutcome {
        let path = raw_path.trim().trim_matches('"');
        if path.is_empty() {
            return ImportOutcome {
                status: "message".to_owned(),
                notice: Some(Notice::warning("请先选择 UIGF 文件").snapshot()),
                pending: None,
                snapshot: None,
            };
        }
        let archive = match Archive::read(Path::new(path)) {
            Ok(archive) => archive,
            Err(error) => {
                return ImportOutcome {
                    status: "message".to_owned(),
                    notice: Some(danger(error).snapshot()),
                    pending: None,
                    snapshot: None,
                };
            }
        };
        if archive.groups.is_empty() {
            return ImportOutcome {
                status: "message".to_owned(),
                notice: Some(Notice::warning("该文件不包含原神祈愿记录").snapshot()),
                pending: None,
                snapshot: None,
            };
        }
        let profile = self.profile.get_untracked();
        let target = default_target(&archive, 0, &profile);
        let pending = PendingImportState {
            source_path: path.to_owned(),
            archive: Rc::new(archive),
            group: 0,
            target,
        };
        let view = self.pending_projection(&pending);
        *self.pending.borrow_mut() = Some(pending);
        ImportOutcome {
            status: "pending".to_owned(),
            notice: None,
            pending: Some(view),
            snapshot: None,
        }
    }

    fn select_group(&self, index: usize) -> PendingSelection {
        let profile = self.profile.get_untracked();
        let mut slot = self.pending.borrow_mut();
        let Some(pending) = slot.as_mut() else {
            return PendingSelection::default();
        };
        if index >= pending.archive.groups.len() {
            return PendingSelection::default();
        }
        pending.group = index;
        pending.target = default_target(&pending.archive, index, &profile);
        PendingSelection {
            ok: true,
            pending: Some(self.pending_projection(pending)),
        }
    }

    fn select_target(&self, uid: String) -> PendingSelection {
        let mut slot = self.pending.borrow_mut();
        let Some(pending) = slot.as_mut() else {
            return PendingSelection::default();
        };
        pending.target = uid;
        PendingSelection {
            ok: true,
            pending: Some(self.pending_projection(pending)),
        }
    }

    fn confirm_import(&self) -> ImportOutcome {
        let Some(pending) = self.pending.borrow().as_ref().map(|pending| {
            (
                Rc::clone(&pending.archive),
                pending.group,
                pending.target.clone(),
            )
        }) else {
            return ImportOutcome {
                status: "none".to_owned(),
                ..ImportOutcome::default()
            };
        };
        let (archive, index, target) = pending;
        let profile = self.profile.get_untracked();
        let Some(group) = archive.groups.get(index) else {
            return ImportOutcome {
                status: "message".to_owned(),
                notice: Some(danger("未找到对应的原神记录组").snapshot()),
                pending: None,
                snapshot: None,
            };
        };
        let Some(uid) = effective_target(&archive, index, &profile, &target) else {
            return ImportOutcome {
                status: "message".to_owned(),
                notice: Some(Notice::warning("请选择目标游戏 UID").snapshot()),
                pending: None,
                snapshot: None,
            };
        };
        let db = match &self.db {
            Ok(db) => db,
            Err(error) => {
                return ImportOutcome {
                    status: "message".to_owned(),
                    notice: Some(danger(error).snapshot()),
                    pending: None,
                    snapshot: None,
                };
            }
        };
        let plan = match store::preview(db, &uid, group) {
            Ok(plan) => plan,
            Err(error) => {
                return ImportOutcome {
                    status: "message".to_owned(),
                    notice: Some(danger(error).snapshot()),
                    pending: None,
                    snapshot: None,
                };
            }
        };
        if !plan.has_changes() {
            *self.pending.borrow_mut() = None;
            return ImportOutcome {
                status: "closed".to_owned(),
                notice: Some(
                    Notice::info(format!(
                        "{}。没有可导入的新增记录，本机祈愿记录未变更",
                        plan.summary()
                    ))
                    .snapshot(),
                ),
                pending: None,
                snapshot: None,
            };
        }
        match store::import(db, group, &plan) {
            Ok(backup) => {
                *self.pending.borrow_mut() = None;
                self.record_last_sync(&uid);
                self.revision.update(|revision| *revision += 1);
                ImportOutcome {
                    status: "imported".to_owned(),
                    notice: Some(Notice::success(plan.result_summary(&backup)).snapshot()),
                    pending: None,
                    snapshot: Some(self.published_snapshot()),
                }
            }
            Err(error) => ImportOutcome {
                status: "message".to_owned(),
                notice: Some(danger(format!("导入失败：{error}")).snapshot()),
                pending: None,
                snapshot: None,
            },
        }
    }

    fn cancel_import(&self) -> ImportOutcome {
        let had_pending = self.pending.borrow_mut().take().is_some();
        if had_pending {
            ImportOutcome {
                status: "cancelled".to_owned(),
                notice: Some(Notice::info("已取消 UIGF 导入，本机祈愿记录未变更").snapshot()),
                pending: None,
                snapshot: None,
            }
        } else {
            ImportOutcome {
                status: "none".to_owned(),
                ..ImportOutcome::default()
            }
        }
    }

    fn clear_import(&self) {
        *self.pending.borrow_mut() = None;
    }

    fn export_default(&self) -> ExportOutcome {
        let Some(db) = self.db.as_ref().ok() else {
            return ExportOutcome {
                cancelled: None,
                notice: Some(danger("本机数据暂不可用，无法导出祈愿记录").snapshot()),
            };
        };
        let Some(uid) = self.profile.get_untracked().active_uid else {
            return ExportOutcome {
                cancelled: None,
                notice: Some(Notice::warning("请先选择游戏 UID").snapshot()),
            };
        };
        let folder = db.app_data().bucket_dir(ArchiveBucket::WishExports);
        ExportOutcome {
            cancelled: None,
            notice: Some(export_notice(db, &uid, &folder)),
        }
    }

    fn cancel_sync(&self) -> OkOutcome {
        if !self.sync_view.get_untracked().running {
            return OkOutcome { ok: false };
        }
        if let Some(flag) = self.sync_cancel.borrow().as_ref() {
            flag.set(true);
        }
        self.sync_view.update(|view| view.cancelling = true);
        OkOutcome { ok: true }
    }
    fn finish_sync(&self) {
        *self.sync_cancel.borrow_mut() = None;
        self.sync_view.set(SyncView::default());
    }

    fn record_last_sync(&self, uid: &str) {
        let stamp = current_sync_timestamp();
        self.last_sync.update(|map| {
            map.insert(uid.to_owned(), stamp.clone());
        });
        if let Err(error) = self.settings.update(|settings| {
            settings.wishes_last_sync.insert(uid.to_owned(), stamp);
        }) {
            log::warn!("保存祈愿同步时间失败：{error}");
        }
    }

    fn forget_last_sync(&self, uid: &str) {
        self.last_sync.update(|map| {
            map.remove(uid);
        });
        if let Err(error) = self.settings.update(|settings| {
            settings.wishes_last_sync.remove(uid);
        }) {
            log::warn!("清除祈愿同步时间失败：{error}");
        }
    }

    fn set_pool_order(&self, order: &[String]) -> PoolOrderOutcome {
        let next = normalize_pool_order(order);
        match self.settings.update(|settings| {
            settings.wishes_pool_order.clone_from(&next);
        }) {
            Ok(_) => {
                self.pool_order.set(next);
                PoolOrderOutcome {
                    ok: true,
                    notice: None,
                    snapshot: Some(self.published_snapshot()),
                }
            }
            Err(error) => PoolOrderOutcome {
                ok: false,
                notice: Some(danger(format!("保存卡池顺序失败：{error}")).snapshot()),
                snapshot: Some(self.published_snapshot()),
            },
        }
    }

    fn clear_wishes(&self) -> ClearWishesOutcome {
        let Some(db) = self.db.as_ref().ok() else {
            return ClearWishesOutcome {
                status: "error".to_owned(),
                backup: None,
                removed: None,
                notice: Some(danger("本机数据暂不可用，无法清空祈愿记录").snapshot()),
                snapshot: Some(self.published_snapshot()),
            };
        };
        let Some(uid) = self.profile.get_untracked().active_uid else {
            return ClearWishesOutcome {
                status: "error".to_owned(),
                backup: None,
                removed: None,
                notice: Some(Notice::warning("请先选择游戏 UID").snapshot()),
                snapshot: Some(self.published_snapshot()),
            };
        };
        match store::clear(db, &uid) {
            Ok(cleared) => {
                *self.pending.borrow_mut() = None;
                self.forget_last_sync(&uid);
                self.revision.update(|revision| *revision += 1);
                ClearWishesOutcome {
                    status: "cleared".to_owned(),
                    backup: Some(cleared.backup.display().to_string()),
                    removed: Some(cleared.removed),
                    notice: Some(Notice::success(cleared.result_summary(&uid)).snapshot()),
                    snapshot: Some(self.published_snapshot()),
                }
            }
            Err(error) => {
                let notice = if error == "没有可清空的祈愿记录" {
                    Notice::info(error)
                } else {
                    danger(format!("清空祈愿记录失败：{error}"))
                };
                ClearWishesOutcome {
                    status: "error".to_owned(),
                    backup: None,
                    removed: None,
                    notice: Some(notice.snapshot()),
                    snapshot: Some(self.published_snapshot()),
                }
            }
        }
    }

    fn switch_uid(&self, uid: &str) -> SwitchUidOutcome {
        let Some(db) = self.db.as_ref().ok() else {
            return SwitchUidOutcome {
                ok: false,
                notice: Some(danger("本机数据暂不可用，无法切换 UID").snapshot()),
                snapshot: Some(self.published_snapshot()),
            };
        };
        match db.select_uid(uid, false) {
            Ok(profile) => {
                self.profile.set(profile);
                self.pending.borrow_mut().take();
                SwitchUidOutcome {
                    ok: true,
                    notice: None,
                    snapshot: Some(self.published_snapshot()),
                }
            }
            Err(error) => SwitchUidOutcome {
                ok: false,
                notice: Some(danger(error).snapshot()),
                snapshot: Some(self.published_snapshot()),
            },
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one sync orchestration keeps progress, UID isolation, storage and notices together"
    )]
    async fn start_sync(&self) -> WishSyncOutcome {
        if self.sync_view.get_untracked().running {
            return WishSyncOutcome {
                status: "busy".to_owned(),
                code: Some("busy".to_owned()),
                cached_uid: None,
                notice: Some(Notice::warning("正在同步祈愿记录，请稍候").snapshot()),
                added: None,
                uid: None,
                snapshot: Some(self.published_snapshot()),
            };
        }
        let db = match &self.db {
            Ok(db) => db.clone(),
            Err(error) => {
                return WishSyncOutcome {
                    status: "error".to_owned(),
                    code: Some("local_data".to_owned()),
                    cached_uid: None,
                    notice: Some(danger(error).snapshot()),
                    added: None,
                    uid: None,
                    snapshot: Some(self.published_snapshot()),
                };
            }
        };
        let cancel = Rc::new(Cell::new(false));
        *self.sync_cancel.borrow_mut() = Some(Rc::clone(&cancel));
        self.sync_view.set(SyncView {
            running: true,
            stage: "cache",
            ..SyncView::default()
        });
        let active_uid = self.profile.get_untracked().active_uid.clone();
        let known_db = db.clone();
        let known_ids: KnownIdsLoader = Rc::new(move |uid| {
            store::load_uid(&known_db, uid)
                .map(|records| records.into_iter().map(|wish| wish.id).collect::<Vec<_>>())
        });
        let progress_signal = self.sync_view;
        let progress: SyncProgressSink = Rc::new(move |update| {
            let key = pool_key(update.pool);
            let label = update.pool.meta().label.to_owned();
            progress_signal.update(|view| {
                view.running = true;
                view.stage = "fetching";
                view.pool_key = key;
                view.pool_label = label;
                view.pool_index = update.pool_index;
                view.pool_total = update.pool_total;
                view.fetched = update.fetched;
            });
        });
        let cancel_for_request: SyncCancelFlag = {
            let flag = Rc::clone(&cancel);
            Rc::new(move || flag.get())
        };
        let request = WishSyncRequest {
            active_uid,
            known_ids,
            progress,
            cancel: cancel_for_request,
        };
        let result = self.wish_sync.sync(request).await;
        *self.sync_cancel.borrow_mut() = None;
        if cancel.get() {
            self.finish_sync();
            let notice = Notice::info("已取消同步祈愿记录，本次结果未写入");
            return WishSyncOutcome {
                status: "cancelled".to_owned(),
                code: Some("cancelled".to_owned()),
                cached_uid: None,
                notice: Some(notice.snapshot()),
                added: None,
                uid: None,
                snapshot: Some(self.published_snapshot()),
            };
        }
        let mut fetched = match result {
            Ok(fetched) => fetched,
            Err(error) => {
                self.finish_sync();
                log::warn!("祈愿记录同步失败：{error:?}");
                let status = if matches!(error, SyncError::Cancelled) {
                    "cancelled"
                } else {
                    "error"
                };
                let code = super::port::failure_code(&error);
                let cached_uid = match &error {
                    SyncError::UidMismatch { cached_uid, .. } => Some(cached_uid.clone()),
                    _ => None,
                };
                let notice = super::port::failure_notice(&error);
                return WishSyncOutcome {
                    status: status.to_owned(),
                    code: Some(code.to_owned()),
                    cached_uid,
                    notice: Some(notice.snapshot()),
                    added: None,
                    uid: None,
                    snapshot: Some(self.published_snapshot()),
                };
            }
        };
        let Some(uid) = fetched.uid.clone() else {
            self.finish_sync();
            let notice = Notice::info("没有可同步的祈愿记录");
            return WishSyncOutcome {
                status: "completed".to_owned(),
                code: Some("empty".to_owned()),
                cached_uid: None,
                notice: Some(notice.snapshot()),
                added: Some(0),
                uid: None,
                snapshot: Some(self.published_snapshot()),
            };
        };
        let current_profile = self.profile.get_untracked();
        if let Some(active) = current_profile.active_uid.as_deref()
            && active != uid
        {
            self.finish_sync();
            let error = SyncError::UidMismatch {
                active_uid: active.to_owned(),
                cached_uid: uid.clone(),
            };
            let notice = super::port::failure_notice(&error);
            return WishSyncOutcome {
                status: "error".to_owned(),
                code: Some("uid_mismatch".to_owned()),
                cached_uid: Some(uid),
                notice: Some(notice.snapshot()),
                added: None,
                uid: None,
                snapshot: Some(self.published_snapshot()),
            };
        }
        if let Some(data) = self.data() {
            enrich_synced_item_ids(data.as_ref(), &mut fetched.wishes);
        }
        match store::insert_synced(&db, &uid, &fetched.wishes) {
            Ok(added) => {
                self.finish_sync();
                if let Ok(profile) = db.load_profile() {
                    self.profile.set(profile);
                }
                self.record_last_sync(&uid);
                self.revision.update(|revision| *revision += 1);
                let notice = if added == 0 {
                    Notice::info(format!("已同步 UID {uid} 的祈愿记录：没有新增记录"))
                } else {
                    Notice::success(format!("已同步 UID {uid} 的祈愿记录：新增 {added} 条"))
                };
                WishSyncOutcome {
                    status: "completed".to_owned(),
                    code: Some("ok".to_owned()),
                    cached_uid: None,
                    notice: Some(notice.snapshot()),
                    added: Some(added),
                    uid: Some(uid),
                    snapshot: Some(self.published_snapshot()),
                }
            }
            Err(error) => {
                self.finish_sync();
                let mismatch = error.contains("不一致");
                let notice = if mismatch {
                    Notice::danger(error)
                } else {
                    danger(format!("保存祈愿记录失败：{error}"))
                };
                WishSyncOutcome {
                    status: "error".to_owned(),
                    code: Some(
                        if mismatch {
                            "uid_mismatch"
                        } else {
                            "storage_error"
                        }
                        .to_owned(),
                    ),
                    cached_uid: None,
                    notice: Some(notice.snapshot()),
                    added: None,
                    uid: None,
                    snapshot: Some(self.published_snapshot()),
                }
            }
        }
    }
}
fn current_bridge() -> Option<WishesBridge> {
    reactive_bridge::current_bridge::<WishesChannel>()
}

fn default_snapshot() -> WishesSnapshot {
    WishesSnapshot {
        revision: 0,
        data_revision: 0,
        active_uid: None,
        uids: Vec::new(),
        pool_order: default_pool_order(),
        last_sync: None,
        error: None,
        has_records: false,
        total_records: 0,
        overview_error: None,
        overview: None,
        pool_counts: Vec::new(),
        sync: SyncView::default().projection(),
    }
}

/// Installs the effect forwarding profile, revision and statistics changes to
/// the subscribed TSX wishes page. Call once while the workbench mounts.
pub(crate) fn mount_notifications() {
    reactive_bridge::mount_notifications::<WishesChannel>(WishesBridge::snapshot);
}

fn enrich_synced_item_ids(data: &Data, wishes: &mut [Wish]) {
    for wish in wishes {
        if !wish.item_id().is_empty() {
            continue;
        }
        let Some(entry) =
            crate::item_icon::resolve_wish_entry(data, "", wish.name(), wish.item_kind())
        else {
            continue;
        };
        if let Some(item_id) = data.internal_id(entry) {
            wish.set_item_id_if_empty(&item_id.to_string());
        }
    }
}

fn export_notice(db: &LocalDb, uid: &str, folder: &Path) -> NoticeSnapshot {
    let notice = match store::export(db, uid, folder) {
        Ok(path) => Notice::success(format!("UID {uid} 的祈愿记录已导出：{}", path.display())),
        Err(error) => danger(format!("导出失败：{error}")),
    };
    notice.snapshot()
}

fn default_target(archive: &Archive, index: usize, profile: &Profile) -> String {
    let Some(group) = archive.groups.get(index) else {
        return String::new();
    };
    match group.uid.as_deref() {
        Some(uid) if profile.uids.iter().any(|candidate| candidate == uid) => uid.to_owned(),
        Some(_) | None => String::new(),
    }
}

fn effective_target(
    archive: &Archive,
    index: usize,
    profile: &Profile,
    selected: &str,
) -> Option<String> {
    let group = archive.groups.get(index)?;
    match group.uid.as_deref() {
        Some(uid) => profile
            .uids
            .iter()
            .any(|candidate| candidate == uid)
            .then(|| uid.to_owned()),
        None => profile
            .uids
            .iter()
            .any(|candidate| candidate == selected)
            .then(|| selected.to_owned()),
    }
}

fn group_label(index: usize, group: &Group) -> String {
    group.uid.as_deref().map_or_else(
        || {
            format!(
                "记录组 {}（UID 无法识别 · {} 条）",
                index + 1,
                group.list.len()
            )
        },
        |uid| {
            format!(
                "记录组 {}（UID {uid} · {} 条）",
                index + 1,
                group.list.len()
            )
        },
    )
}

const fn pool_key(pool: Pool) -> &'static str {
    match pool {
        Pool::Standard => "standard",
        Pool::Character => "character",
        Pool::Weapon => "weapon",
        Pool::ChronicledAndLightrace => "chronicled",
        Pool::Beginner => "beginner",
    }
}

fn default_pool_order() -> Vec<String> {
    Pool::OVERVIEW
        .into_iter()
        .map(|pool| pool_key(pool).to_owned())
        .collect()
}

fn normalize_pool_order(order: &[String]) -> Vec<String> {
    let defaults = default_pool_order();
    let mut normalized = Vec::with_capacity(defaults.len());
    for key in order {
        if defaults.contains(key) && !normalized.contains(key) {
            normalized.push(key.clone());
        }
    }
    for key in defaults {
        if !normalized.contains(&key) {
            normalized.push(key);
        }
    }
    normalized
}

fn current_sync_timestamp() -> String {
    (Utc::now() + Duration::hours(8))
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

fn pool_from_key(key: &str) -> Option<Pool> {
    match key {
        "standard" => Some(Pool::Standard),
        "character" => Some(Pool::Character),
        "weapon" => Some(Pool::Weapon),
        "chronicled" => Some(Pool::ChronicledAndLightrace),
        "beginner" => Some(Pool::Beginner),
        _ => None,
    }
}

const fn kind_key(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Character => "character",
        ItemKind::Weapon => "weapon",
        ItemKind::Unknown => "unknown",
    }
}

fn kind_from_key(key: &str) -> Option<ItemKind> {
    match key {
        "character" => Some(ItemKind::Character),
        "weapon" => Some(ItemKind::Weapon),
        _ => None,
    }
}

const fn rarity_key(rarity: Rarity) -> &'static str {
    match rarity {
        Rarity::Three => "three",
        Rarity::Four => "four",
        Rarity::Five => "five",
        Rarity::Unknown => "unknown",
    }
}

const fn rarity_label(rarity: Rarity) -> &'static str {
    match rarity {
        Rarity::Three => "3 星",
        Rarity::Four => "4 星",
        Rarity::Five => "5 星",
        Rarity::Unknown => "未知",
    }
}

fn rarity_from_key(key: &str) -> Option<Rarity> {
    match key {
        "3" => Some(Rarity::Three),
        "4" => Some(Rarity::Four),
        "5" => Some(Rarity::Five),
        _ => None,
    }
}

const fn rarity_number(rarity: Rarity) -> u32 {
    match rarity {
        Rarity::Three => 3,
        Rarity::Four => 4,
        Rarity::Five => 5,
        Rarity::Unknown => 0,
    }
}

fn tier_key(draws: usize, pool: Pool, rarity: Rarity) -> &'static str {
    if rarity == Rarity::Four {
        return if draws <= 4 {
            "good"
        } else if draws <= 7 {
            "mid"
        } else {
            "high"
        };
    }
    let (green_max, blue_max) = if pool == Pool::Weapon {
        (35, 62)
    } else {
        (40, 69)
    };
    if draws <= green_max {
        "good"
    } else if draws <= blue_max {
        "mid"
    } else {
        "high"
    }
}

fn record_ratio(draws: usize, limit: usize) -> f32 {
    if limit == 0 || draws == 0 {
        return 0.0;
    }
    let draws = u16::try_from(draws.min(limit)).unwrap_or(u16::MAX);
    let limit = u16::try_from(limit).unwrap_or(u16::MAX).max(1);
    f32::from(draws) / f32::from(limit)
}

fn resolved_item(
    data: Option<&Data>,
    item_id: &str,
    name: Option<&str>,
    kind: ItemKind,
) -> (String, Option<LinkProjection>) {
    if let Some(data) = data
        && let Some(entry) = crate::item_icon::resolve_wish_entry(data, item_id, name, kind)
    {
        let resolved_name = data.name(entry).to_owned();
        let target = LinkProjection {
            category: entry.category().key().to_owned(),
            slug: data.slug(entry).clone(),
            name: resolved_name.clone(),
            trail_name: resolved_name.clone(),
        };
        return (resolved_name, Some(target));
    }
    let fallback = name.map_or_else(|| format!("物品 {item_id}"), |name| name.trim().to_owned());
    (fallback, None)
}

fn progress_record_projection(
    pool: Pool,
    rarity: Rarity,
    record: &PityRecord,
    data: Option<&Data>,
) -> ProgressRecord {
    let limit = if rarity == Rarity::Four {
        statistics::FOUR_STAR_LIMIT
    } else {
        pool.meta().five_star_limit.unwrap_or(90)
    };
    let (name, target) = resolved_item(
        data,
        record.item_id(),
        Some(record.name()),
        record.item_kind(),
    );
    ProgressRecord {
        item_id: record.item_id().to_owned(),
        kind: kind_key(record.item_kind()).to_owned(),
        kind_label: record.item_kind().label().to_owned(),
        name,
        draws: record.draws(),
        draws_label: record.draws_label(),
        ratio: record_ratio(record.draws(), limit),
        tier: tier_key(record.draws(), pool, rarity).to_owned(),
        up_label: record.up_label().map(str::to_owned),
        target,
    }
}

fn pool_card_json(pool: Pool, stats: Option<&PoolStatistics>, data: Option<&Data>) -> PoolCard {
    let empty = PoolStatistics::default();
    let stats = stats.unwrap_or(&empty);
    let meta = pool.meta();
    let five_records = stats
        .five_star_records()
        .iter()
        .map(|record| progress_record_projection(pool, Rarity::Five, record, data))
        .collect::<Vec<_>>();
    let four_records = stats
        .four_star_records()
        .iter()
        .map(|record| progress_record_projection(pool, Rarity::Four, record, data))
        .collect::<Vec<_>>();
    let five_draws = stats.five_pity_draws();
    let four_draws = stats.four_pity_draws();
    let guarantee = stats.character_guarantee();
    PoolCard {
        key: pool_key(pool).to_owned(),
        label: meta.label.to_owned(),
        card_test_id: meta.card_test_id.to_owned(),
        filter_label: meta.filter_label.to_owned(),
        filter_test_id: meta.filter_test_id.to_owned(),
        five_toggle_test_id: meta.five_toggle_test_id.to_owned(),
        four_toggle_test_id: meta.four_toggle_test_id.to_owned(),
        progress_test_id: meta.progress_test_id.to_owned(),
        total: stats.total(),
        stats: PoolStatisticsProjection {
            date_range: format!("起止日期：{}", stats.date_range_label()),
            average_title: if pool == Pool::Character {
                "5 星 平均 / UP".to_owned()
            } else {
                "5 星 平均".to_owned()
            },
            average_label: if pool == Pool::Character {
                stats.up_summary_label()
            } else {
                stats.five_average_label()
            },
            five_label: stats.stat_label(Rarity::Five),
            four_label: stats.stat_label(Rarity::Four),
            three_label: stats.stat_label(Rarity::Three),
            unknown_label: (stats.rarity_count(Rarity::Unknown) > 0)
                .then(|| stats.stat_label(Rarity::Unknown)),
            small_pity_rate: (pool == Pool::Character).then(|| stats.small_pity_rate_label()),
            small_pity_wins: stats.small_pity_wins(),
            small_pity_attempts: stats.small_pity_attempts(),
            guarantee_state: guarantee.key().to_owned(),
            guarantee_label: guarantee.label().to_owned(),
        },
        pity: PoolPityProjection {
            five: PityProjection {
                label: stats.five_pity_label(pool),
                short: stats.five_pity_short(pool),
                ratio: stats.five_pity_ratio(pool),
                tier: tier_key(five_draws, pool, Rarity::Five).to_owned(),
            },
            four: PityProjection {
                label: stats.four_pity_label(),
                short: stats.four_pity_short(),
                ratio: stats.four_pity_ratio(),
                tier: tier_key(four_draws, pool, Rarity::Four).to_owned(),
            },
        },
        five_records,
        four_records,
    }
}

fn detail_row_json(wish: &Wish, watermark: &str, data: Option<&Data>) -> DetailRow {
    let rarity = wish.rarity();
    let display_name = wish.display_name();
    let pool = wish.pool();
    let (name, target) = resolved_item(
        data,
        wish.item_id(),
        Some(display_name.as_str()),
        wish.item_kind(),
    );
    DetailRow {
        id: wish.id.as_str().to_owned(),
        item_id: wish.item_id().to_owned(),
        name,
        kind: kind_key(wish.item_kind()).to_owned(),
        kind_label: wish.item_kind().label().to_owned(),
        pool_key: pool.map_or("unknown", pool_key).to_owned(),
        pool_label: pool
            .map_or("未知卡池", |pool| pool.meta().filter_label)
            .to_owned(),
        rarity_key: rarity_key(rarity).to_owned(),
        rarity_label: rarity_label(rarity).to_owned(),
        rarity: rarity_number(rarity),
        watermark: watermark.to_owned(),
        time_utc8: wish.display_time_utc8(),
        target,
    }
}
/// TSX-facing wishes statistics, chapter import/export and detail bridge.
#[module]
pub struct NativeWishes;

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module actions receive request structures and strings by value from TSX"
)]
impl NativeWishes {
    /// Subscribes to profile, revision, sync and statistics changes, returning
    /// the subscription token and current snapshot.
    pub(crate) fn subscribe(
        listener: Callback<WishesSnapshot>,
        _cx: &mut ModuleCx,
    ) -> WishesSubscription {
        let (token, snapshot) = reactive_bridge::subscribe::<WishesChannel>(
            listener,
            default_snapshot(),
            WishesBridge::snapshot,
        );
        WishesSubscription { token, snapshot }
    }

    /// Releases the listener registered under `token`.
    pub(crate) fn unsubscribe(token: u32, _cx: &mut ModuleCx) {
        reactive_bridge::unsubscribe::<WishesChannel>(token);
    }

    /// Returns the current overview snapshot.
    pub(crate) fn get_snapshot(_cx: &mut ModuleCx) -> WishesSnapshot {
        reactive_bridge::current::<WishesChannel>(default_snapshot(), WishesBridge::snapshot)
    }

    /// Returns one filtered detail page projected from the cached history.
    #[must_use]
    pub(crate) fn detail(request: DetailRequest) -> DetailResponse {
        current_bridge().map_or_else(
            || DetailResponse {
                ok: false,
                error: Some("本机祈愿数据暂不可用".to_owned()),
                ..DetailResponse::default()
            },
            |bridge| bridge.detail(&request),
        )
    }

    /// Opens the native UIGF file picker and returns the chosen path or error.
    pub(crate) async fn pick_import_file() -> PickFileResponse {
        let request = pick_paths(
            OpenDialog::files()
                .title("选择 UIGF JSON 文件")
                .filter(FileFilter::new("UIGF JSON", ["json"])),
        );
        match request.await {
            Ok(Some(paths)) => match paths.into_iter().next() {
                Some(path) => PickFileResponse {
                    path: Some(path.to_string_lossy().into_owned()),
                    error: None,
                },
                None => PickFileResponse::default(),
            },
            Ok(None) => PickFileResponse::default(),
            Err(error) => {
                log::warn!("选择 UIGF 文件失败：{error}");
                PickFileResponse {
                    path: None,
                    error: Some(danger(error).message().to_owned()),
                }
            }
        }
    }

    /// Reads and imports one UIGF file path, returning a message or pending
    /// ownership dialog projection.
    pub(crate) fn start_import(path: String, _cx: &mut ModuleCx) -> ImportOutcome {
        current_bridge().map_or_else(
            || ImportOutcome {
                status: "message".to_owned(),
                notice: Some(danger("本机祈愿数据暂不可用").snapshot()),
                ..ImportOutcome::default()
            },
            |bridge| bridge.start_import(&path),
        )
    }

    /// Selects one archive group in the pending import dialog.
    pub(crate) fn select_import_group(index: u32, _cx: &mut ModuleCx) -> PendingSelection {
        let Ok(index) = usize::try_from(index) else {
            return PendingSelection::default();
        };
        current_bridge().map_or_else(PendingSelection::default, |bridge| {
            bridge.select_group(index)
        })
    }

    /// Selects an explicit target UID in the pending import dialog.
    pub(crate) fn select_import_target(uid: String, _cx: &mut ModuleCx) -> PendingSelection {
        current_bridge().map_or_else(PendingSelection::default, |bridge| {
            bridge.select_target(uid)
        })
    }

    /// Confirms the pending import after backing up the target UID's history.
    pub(crate) fn confirm_import(_cx: &mut ModuleCx) -> ImportOutcome {
        current_bridge().map_or_else(
            || ImportOutcome {
                status: "none".to_owned(),
                ..ImportOutcome::default()
            },
            |bridge| bridge.confirm_import(),
        )
    }

    /// Cancels the pending import dialog and reports the cancellation notice.
    pub(crate) fn cancel_import(_cx: &mut ModuleCx) -> ImportOutcome {
        current_bridge().map_or_else(
            || ImportOutcome {
                status: "none".to_owned(),
                ..ImportOutcome::default()
            },
            |bridge| bridge.cancel_import(),
        )
    }

    /// Clears pending import state silently when the active UID changes.
    pub(crate) fn clear_import(_cx: &mut ModuleCx) {
        if let Some(bridge) = current_bridge() {
            bridge.clear_import();
        }
    }

    /// Exports the active UID's wish history to the local data directory.
    pub(crate) fn export_default(_cx: &mut ModuleCx) -> ExportOutcome {
        current_bridge().map_or_else(
            || ExportOutcome {
                cancelled: None,
                notice: None,
            },
            |bridge| bridge.export_default(),
        )
    }

    /// Opens the folder picker and exports the active UID's wish history there.
    pub(crate) async fn export_with_picker() -> ExportOutcome {
        let Some(bridge) = current_bridge() else {
            return ExportOutcome {
                cancelled: Some(false),
                notice: None,
            };
        };
        let Some(uid) = bridge.profile_mirror.borrow().active_uid.clone() else {
            return ExportOutcome {
                cancelled: Some(false),
                notice: Some(Notice::warning("请先选择游戏 UID").snapshot()),
            };
        };
        let db = match &bridge.db {
            Ok(db) => db.clone(),
            Err(error) => {
                return ExportOutcome {
                    cancelled: Some(false),
                    notice: Some(danger(error).snapshot()),
                };
            }
        };
        let request = pick_paths(OpenDialog::folders().title("选择 UIGF 导出目录"));
        match request.await {
            Ok(Some(paths)) => match paths.first() {
                Some(folder) => ExportOutcome {
                    cancelled: Some(false),
                    notice: Some(export_notice(&db, &uid, folder)),
                },
                None => ExportOutcome {
                    cancelled: Some(true),
                    notice: None,
                },
            },
            Ok(None) => ExportOutcome {
                cancelled: Some(true),
                notice: None,
            },
            Err(error) => {
                log::warn!("选择 UIGF 导出目录失败：{error}");
                ExportOutcome {
                    cancelled: Some(false),
                    notice: Some(danger("无法打开目录选择窗口，请稍后重试。").snapshot()),
                }
            }
        }
    }

    /// Starts an incremental wish-history sync from the game web cache and
    /// returns the terminal outcome plus refreshed snapshot.
    pub(crate) async fn start_sync() -> WishSyncOutcome {
        let Some(bridge) = current_bridge() else {
            return WishSyncOutcome {
                status: "error".to_owned(),
                code: Some("local_data".to_owned()),
                cached_uid: None,
                notice: Some(danger("本机祈愿数据暂不可用").snapshot()),
                added: None,
                uid: None,
                snapshot: Some(default_snapshot()),
            };
        };
        bridge.start_sync().await
    }

    /// Requests cancellation of the active wish-history sync.
    pub(crate) fn cancel_sync(_cx: &mut ModuleCx) -> OkOutcome {
        current_bridge().map_or_else(|| OkOutcome { ok: false }, |bridge| bridge.cancel_sync())
    }

    /// Persists the user-ordered pool overview card keys and returns the new snapshot.
    pub(crate) fn set_pool_order(order: Vec<String>, _cx: &mut ModuleCx) -> PoolOrderOutcome {
        current_bridge().map_or_else(
            || PoolOrderOutcome {
                ok: false,
                notice: Some(danger("本机祈愿数据暂不可用").snapshot()),
                snapshot: Some(default_snapshot()),
            },
            |bridge| bridge.set_pool_order(&order),
        )
    }

    /// Clears only the active UID's wish records after writing a backup file.
    pub(crate) fn clear_wishes(_cx: &mut ModuleCx) -> ClearWishesOutcome {
        current_bridge().map_or_else(
            || ClearWishesOutcome {
                status: "error".to_owned(),
                backup: None,
                removed: None,
                notice: Some(danger("本机祈愿数据暂不可用").snapshot()),
                snapshot: Some(default_snapshot()),
            },
            |bridge| bridge.clear_wishes(),
        )
    }

    /// Switches the active UID space in place for one-step sync error repair.
    pub(crate) fn switch_uid(uid: String, _cx: &mut ModuleCx) -> SwitchUidOutcome {
        current_bridge().map_or_else(
            || SwitchUidOutcome {
                ok: false,
                notice: Some(danger("本机祈愿数据暂不可用").snapshot()),
                snapshot: Some(default_snapshot()),
            },
            |bridge| bridge.switch_uid(&uid),
        )
    }

    /// Opens the UIGF standard page in the default browser.
    pub(crate) async fn open_standard() -> bool {
        open_url(UIGF_STANDARD_URL).await
    }
}
#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "bridge projection tests fail fast with their fixture context"
)]
mod tests {
    use super::*;

    fn sample_records() -> Result<Vec<Wish>, String> {
        serde_json::from_str(
            r#"[
                {"id":"4","time":"2025-10-01 08:03:00","item_id":"11301","name":"冷刃","gacha_type":"301","uigf_gacha_type":"301","rank_type":"3","item_type":"武器"},
                {"id":"3","time":"2025-10-01 08:02:00","item_id":"10000042","name":"刻晴","gacha_type":"400","uigf_gacha_type":"301","rank_type":"5","item_type":"角色"},
                {"id":"2","time":"2025-10-01 08:01:00","item_id":"10000034","name":"诺艾尔","gacha_type":"400","uigf_gacha_type":"301","rank_type":"4","item_type":"角色"},
                {"id":"1","time":"2025-10-01 08:00:00","item_id":"10000002","name":"神里绫华","gacha_type":"301","uigf_gacha_type":"301","rank_type":"5","item_type":"角色"}
            ]"#,
        )
        .map_err(|error| error.to_string())
    }

    #[test]
    fn pool_projection_keeps_pity_labels_lower_bounds_and_averages() -> Result<(), String> {
        let records = sample_records()?;
        let pools = statistics::summarize(&records, None)?;
        let card = nsh_core::element::to_json(&pool_card_json(
            Pool::Character,
            pools.get(&Pool::Character),
            None,
        ))
        .expect("card json");
        assert_eq!(card["key"], "character");
        assert_eq!(card["label"], "角色活动祈愿");
        assert_eq!(card["total"], 4);
        assert_eq!(
            card["pity"]["five"]["label"],
            "距上次五星：1 / 90 抽 · 最多再抽 89 次"
        );
        assert_eq!(card["pity"]["five"]["short"], "1 / 90");
        assert_eq!(card["pity"]["five"]["tier"], "good");
        assert_eq!(card["pity"]["four"]["label"], "距上次四星：2 / 10 抽");
        assert_eq!(card["pity"]["four"]["short"], "2 / 10");
        assert_eq!(card["stats"]["averageLabel"], "2.0 / UP - (0)");
        assert_eq!(card["stats"]["smallPityRate"], "—");
        assert_eq!(card["stats"]["guaranteeState"], "unknown");
        assert_eq!(card["stats"]["guaranteeLabel"], "未知");
        assert_eq!(card["stats"]["fiveLabel"], "2 [50.00%]");
        assert_eq!(card["fiveRecords"][0]["name"], "刻晴");
        assert_eq!(card["fiveRecords"][0]["drawsLabel"], "2");
        assert_eq!(card["fiveRecords"][1]["name"], "神里绫华");
        assert_eq!(card["fiveRecords"][1]["drawsLabel"], "≥1");
        assert_eq!(card["fourRecords"][0]["name"], "诺艾尔");
        assert_eq!(card["fourRecords"][0]["drawsLabel"], "≥2");
        Ok(())
    }

    #[test]
    fn detail_rows_project_watermarks_utc8_and_rarity_keys() -> Result<(), String> {
        let records = sample_records()?;
        let marks = statistics::watermarks(&records);
        let row = nsh_core::element::to_json(&detail_row_json(
            &records[1],
            marks.get("3").map_or("?", String::as_str),
            None,
        ))
        .expect("row json");
        assert_eq!(row["id"], "3");
        assert_eq!(row["name"], "刻晴");
        assert_eq!(row["kind"], "character");
        assert_eq!(row["kindLabel"], "角色");
        assert_eq!(row["poolKey"], "character");
        assert_eq!(row["poolLabel"], "角色池");
        assert_eq!(row["rarityKey"], "five");
        assert_eq!(row["rarityLabel"], "5 星");
        assert_eq!(row["watermark"], "2/90");
        assert_eq!(row["timeUtc8"], "2025-10-01 16:02:00");
        assert!(row["target"].is_null());
        Ok(())
    }

    #[test]
    fn enriches_empty_item_ids_from_localized_names_and_keeps_unknowns() -> Result<(), String> {
        let data = Data::parse(&crate::encyclopedia::bundled_bytes()?)?;
        let mut records: Vec<Wish> = serde_json::from_str(
            r#"[
                {"id":"2","time":"2025-10-01 08:01:00","item_id":"","name":"神里绫华","gacha_type":"301","uigf_gacha_type":"301","rank_type":"5","item_type":"角色"},
                {"id":"1","time":"2025-10-01 08:00:00","item_id":"","name":"未收录角色","gacha_type":"301","uigf_gacha_type":"301","rank_type":"4","item_type":"角色"}
            ]"#,
        )
        .map_err(|error| error.to_string())?;
        enrich_synced_item_ids(&data, &mut records);
        assert_eq!(records[0].item_id(), "10000002");
        assert_eq!(records[1].item_id(), "");
        assert_eq!(records[1].display_name(), "未收录角色");
        Ok(())
    }

    #[test]
    fn pool_order_normalizes_defaults_and_drops_unknown_keys() {
        assert_eq!(
            default_pool_order(),
            vec!["character", "weapon", "chronicled", "standard"]
        );
        assert_eq!(
            normalize_pool_order(&[
                "standard".into(),
                "weapon".into(),
                "standard".into(),
                "bogus".into(),
            ]),
            vec!["standard", "weapon", "character", "chronicled"]
        );
        assert_eq!(normalize_pool_order(&[]), default_pool_order());
    }

    #[test]
    fn tier_projection_matches_pool_and_rarity_thresholds() {
        assert_eq!(tier_key(40, Pool::Character, Rarity::Five), "good");
        assert_eq!(tier_key(41, Pool::Character, Rarity::Five), "mid");
        assert_eq!(tier_key(69, Pool::Character, Rarity::Five), "mid");
        assert_eq!(tier_key(70, Pool::Character, Rarity::Five), "high");
        assert_eq!(tier_key(35, Pool::Weapon, Rarity::Five), "good");
        assert_eq!(tier_key(36, Pool::Weapon, Rarity::Five), "mid");
        assert_eq!(tier_key(62, Pool::Weapon, Rarity::Five), "mid");
        assert_eq!(tier_key(63, Pool::Weapon, Rarity::Five), "high");
        assert_eq!(tier_key(4, Pool::Character, Rarity::Four), "good");
        assert_eq!(tier_key(5, Pool::Character, Rarity::Four), "mid");
        assert_eq!(tier_key(7, Pool::Character, Rarity::Four), "mid");
        assert_eq!(tier_key(8, Pool::Character, Rarity::Four), "high");
    }
}
