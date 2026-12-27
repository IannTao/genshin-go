//! Strongly typed projection bridge for the TSX wishes page.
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
use crate::encyclopedia::{Category, Data, Encyclopedia};
use crate::error_text::{Notice, danger};
use crate::image_cache::ImageCache;
use crate::local_db::{ArchiveBucket, LocalDb};
use crate::page_window::PageWindow;
use crate::profile::Profile;
use crate::settings::Settings;
use crate::tone::Tone;
use chrono::{Duration, Utc};
use nsh_core::element::{open_url, pick_paths};
use nsh_core::file_dialog::{FileFilter, OpenDialog};
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

const PAGE_SIZE: usize = 50;
const UIGF_STANDARD_URL: &str = "https://uigf.org/zh/standards/UIGF.html";

#[derive(Clone)]
struct LoadedRecords {
    uid: String,
    revision: u64,
    records: Rc<Vec<Wish>>,
    watermarks: Rc<BTreeMap<String, String>>,
}

struct PendingImport {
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
    fn projection(&self) -> Value {
        json!({
            "running": self.running,
            "cancelling": self.cancelling,
            "stage": self.stage,
            "poolKey": self.pool_key,
            "poolLabel": self.pool_label,
            "poolIndex": self.pool_index,
            "poolTotal": self.pool_total,
            "fetched": self.fetched,
        })
    }
}

#[derive(Clone)]
pub(crate) struct WishesBridge {
    db: Result<LocalDb, String>,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    encyclopedia: Option<Encyclopedia>,
    image_cache: Option<ImageCache>,
    settings: Settings,
    pool_order: Signal<Vec<String>>,
    last_sync: Signal<BTreeMap<String, String>>,
    wish_sync: Rc<dyn WishSyncPort>,
    sync_view: Signal<SyncView>,
    sync_cancel: Rc<RefCell<Option<Rc<Cell<bool>>>>>,
    loaded: Rc<RefCell<Option<LoadedRecords>>>,
    pending: Rc<RefCell<Option<PendingImport>>>,
    snapshot_revision: Rc<Cell<u64>>,
    profile_mirror: Rc<RefCell<Profile>>,
    revision_mirror: Rc<Cell<u64>>,
}

#[derive(Default)]
struct ListenerSlot {
    token: u32,
    listener: Option<Callback<Value>>,
}

thread_local! {
    static BRIDGE: RefCell<Option<WishesBridge>> = const { RefCell::new(None) };
    static LISTENER: RefCell<ListenerSlot> = const {
        RefCell::new(ListenerSlot {
            token: 0,
            listener: None,
        })
    };
    static NEXT_TOKEN: Cell<u32> = const { Cell::new(1) };
}

impl WishesBridge {
    pub(crate) fn new(
        db: Result<LocalDb, String>,
        profile: Signal<Profile>,
        revision: Signal<u64>,
        encyclopedia: Option<Encyclopedia>,
        image_cache: Option<ImageCache>,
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
            image_cache,
            settings,
            pool_order: signal(pool_order),
            last_sync: signal(last_sync),
            wish_sync,
            sync_view: signal(SyncView::default()),
            sync_cancel: Rc::new(RefCell::new(None)),
            loaded: Rc::new(RefCell::new(None)),
            pending: Rc::new(RefCell::new(None)),
            snapshot_revision: Rc::new(Cell::new(0)),
            profile_mirror: Rc::new(RefCell::new(Profile::default())),
            revision_mirror: Rc::new(Cell::new(0)),
        }
    }

    pub(crate) fn install(&self) {
        BRIDGE.with(|slot| *slot.borrow_mut() = Some(self.clone()));
    }

    fn next_snapshot_revision(&self) -> u64 {
        let next = self.snapshot_revision.get().wrapping_add(1);
        self.snapshot_revision.set(next);
        next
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
    fn snapshot(&self) -> Value {
        let profile = self.profile.get();
        let revision = self.revision.get();
        *self.profile_mirror.borrow_mut() = profile.clone();
        self.revision_mirror.set(revision);
        let snapshot_revision = self.next_snapshot_revision();
        let sync = self.sync_view.get().projection();
        let pool_order = self.pool_order.get();
        let last_sync = self.last_sync.get();
        let uids = profile.uids.clone();
        let last_sync_for = |uid: Option<&str>| -> Value {
            uid.and_then(|uid| last_sync.get(uid))
                .map_or(Value::Null, |stamp| Value::String(stamp.clone()))
        };
        let Some(uid) = profile.active_uid.clone() else {
            return json!({
                "revision": snapshot_revision,
                "dataRevision": revision,
                "activeUid": Value::Null,
                "uids": uids,
                "poolOrder": pool_order,
                "lastSync": Value::Null,
                "error": Value::Null,
                "hasRecords": false,
                "totalRecords": 0,
                "overviewError": Value::Null,
                "overview": Value::Null,
                "poolCounts": [],
                "sync": sync,
            });
        };
        if let Err(error) = &self.db {
            return json!({
                "revision": snapshot_revision,
                "dataRevision": revision,
                "activeUid": uid,
                "uids": uids,
                "poolOrder": pool_order,
                "lastSync": last_sync_for(Some(uid.as_str())),
                "error": error,
                "hasRecords": false,
                "totalRecords": 0,
                "overviewError": Value::Null,
                "overview": Value::Null,
                "poolCounts": [],
                "sync": sync,
            });
        }
        let loaded = match self.load_records(&uid, revision) {
            Ok(loaded) => loaded,
            Err(error) => {
                return json!({
                    "revision": snapshot_revision,
                    "dataRevision": revision,
                    "activeUid": uid,
                    "uids": uids,
                    "poolOrder": pool_order,
                    "lastSync": last_sync_for(Some(uid.as_str())),
                    "error": danger(error).message(),
                    "hasRecords": false,
                    "totalRecords": 0,
                    "overviewError": Value::Null,
                    "overview": Value::Null,
                    "poolCounts": [],
                    "sync": sync,
                });
            }
        };
        let total = loaded.records.len();
        let counts = statistics::pool_counts(&loaded.records);
        let pool_counts = Pool::ALL
            .into_iter()
            .map(|pool| {
                let meta = pool.meta();
                json!({
                    "key": pool_key(pool),
                    "label": meta.filter_label,
                    "testId": meta.filter_test_id,
                    "count": counts.get(&pool).copied().unwrap_or(0),
                })
            })
            .collect::<Vec<_>>();
        if total == 0 {
            return json!({
                "revision": snapshot_revision,
                "dataRevision": revision,
                "activeUid": uid,
                "uids": uids,
                "poolOrder": pool_order,
                "lastSync": last_sync_for(Some(uid.as_str())),
                "error": Value::Null,
                "hasRecords": false,
                "totalRecords": 0,
                "overviewError": Value::Null,
                "overview": Value::Null,
                "poolCounts": pool_counts,
                "sync": sync,
            });
        }
        let data = self.data();
        let growth = data.as_deref().and_then(Data::growth);
        match statistics::summarize(&loaded.records, growth) {
            Ok(pools) => {
                let cards = Pool::OVERVIEW
                    .into_iter()
                    .map(|pool| pool_card_json(pool, pools.get(&pool), data.as_deref()))
                    .collect::<Vec<_>>();
                json!({
                    "revision": snapshot_revision,
                    "dataRevision": revision,
                    "activeUid": uid,
                    "uids": uids,
                    "poolOrder": pool_order,
                    "lastSync": last_sync_for(Some(uid.as_str())),
                    "error": Value::Null,
                    "hasRecords": true,
                    "totalRecords": total,
                    "overviewError": Value::Null,
                    "overview": {
                        "uid": uid,
                        "total": total,
                        "pools": cards,
                    },
                    "poolCounts": pool_counts,
                    "sync": sync,
                })
            }
            Err(error) => json!({
                "revision": snapshot_revision,
                "dataRevision": revision,
                "activeUid": uid,
                "uids": uids,
                "poolOrder": pool_order,
                "lastSync": last_sync_for(Some(uid.as_str())),
                "error": Value::Null,
                "hasRecords": true,
                "totalRecords": total,
                "overviewError": danger(error).message(),
                "overview": Value::Null,
                "poolCounts": pool_counts,
                "sync": sync,
            }),
        }
    }

    fn detail(&self, request: &Value) -> Value {
        let Some(uid) = self.profile_mirror.borrow().active_uid.clone() else {
            return json!({ "ok": false, "error": "尚未选择游戏 UID" });
        };
        let revision = self.revision_mirror.get();
        let loaded = match self.load_records(&uid, revision) {
            Ok(loaded) => loaded,
            Err(error) => {
                return json!({ "ok": false, "error": danger(error).message() });
            }
        };
        let filter = RecordFilter {
            pool: request
                .get("pool")
                .and_then(Value::as_str)
                .and_then(pool_from_key),
            rarity: request
                .get("rarity")
                .and_then(Value::as_str)
                .and_then(rarity_from_key),
            kind: request
                .get("kind")
                .and_then(Value::as_str)
                .and_then(kind_from_key),
            query: request
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        };
        let filtered = statistics::filter_records(&loaded.records, &filter);
        let total = filtered.len();
        let requested_page = request
            .get("page")
            .and_then(Value::as_u64)
            .and_then(|page| usize::try_from(page).ok())
            .unwrap_or(0);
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
        json!({
            "ok": true,
            "error": Value::Null,
            "total": total,
            "page": window.index,
            "pageCount": window.pages,
            "pageSize": window.per_page,
            "rows": rows,
        })
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one pending-import projection keeps group, target and preview sections together"
    )]
    fn pending_json(&self, pending: &PendingImport) -> Value {
        let profile = self.profile.get_untracked();
        let groups = pending
            .archive
            .groups
            .iter()
            .enumerate()
            .map(|(index, group)| {
                json!({
                    "index": index,
                    "label": group_label(index, group),
                    "selected": index == pending.group,
                    "timezoneLabel": format!("原始时区：{}", group.timezone_label()),
                })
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
                Value::Null,
                "请选择有效的原神记录组".to_owned(),
                Vec::new(),
            ),
            Some(group) => match group.uid.as_deref() {
                Some(uid) if profile.uids.iter().any(|candidate| candidate == uid) => (
                    "fixed",
                    Value::String(uid.to_owned()),
                    format!("目标 UID：{uid}"),
                    Vec::new(),
                ),
                Some(uid) => (
                    "needs-space",
                    Value::String(uid.to_owned()),
                    format!("请先创建 UID {uid} 的数据空间"),
                    Vec::new(),
                ),
                None if profile.uids.is_empty() => (
                    "no-spaces",
                    Value::Null,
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
                        .map(|uid| {
                            json!({
                                "uid": uid,
                                "selected": selected.as_deref() == Some(uid.as_str()),
                            })
                        })
                        .collect::<Vec<_>>();
                    (
                        "choose",
                        selected.map_or(Value::Null, Value::String),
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
            None => json!({
                "hasTarget": false,
                "summary": Value::Null,
                "added": 0,
                "duplicate": 0,
                "conflict": 0,
                "conflicts": false,
                "hasChanges": false,
                "error": Value::Null,
                "note": "请选择目标 UID 后再导入",
            }),
            Some((uid, group)) => match self.db.as_ref() {
                Err(error) => json!({
                    "hasTarget": true,
                    "summary": Value::Null,
                    "added": 0,
                    "duplicate": 0,
                    "conflict": 0,
                    "conflicts": false,
                    "hasChanges": false,
                    "error": danger(error).message(),
                    "note": Value::Null,
                }),
                Ok(db) => match store::preview(db, &uid, group) {
                    Ok(plan) => json!({
                        "hasTarget": true,
                        "summary": plan.summary(),
                        "added": plan.additions_count(),
                        "duplicate": plan.duplicates_count(),
                        "conflict": plan.conflicts_count(),
                        "conflicts": plan.has_conflicts(),
                        "hasChanges": plan.has_changes(),
                        "error": Value::Null,
                        "note": Value::Null,
                    }),
                    Err(error) => json!({
                        "hasTarget": true,
                        "summary": Value::Null,
                        "added": 0,
                        "duplicate": 0,
                        "conflict": 0,
                        "conflicts": false,
                        "hasChanges": false,
                        "error": danger(error).message(),
                        "note": Value::Null,
                    }),
                },
            },
        };
        json!({
            "sourcePath": pending.source_path,
            "skipped": pending.archive.skipped,
            "groups": groups,
            "timezoneLabel": timezone_label,
            "targetMode": target_mode,
            "targetUid": target_uid,
            "targetText": target_text,
            "targetOptions": target_options,
            "plan": plan,
        })
    }

    fn start_import(&self, raw_path: &str) -> Value {
        let path = raw_path.trim().trim_matches('"');
        if path.is_empty() {
            return json!({
                "status": "message",
                "notice": notice_json(&Notice::warning("请先选择 UIGF 文件")),
            });
        }
        let archive = match Archive::read(Path::new(path)) {
            Ok(archive) => archive,
            Err(error) => {
                return json!({
                    "status": "message",
                    "notice": notice_json(&danger(error)),
                });
            }
        };
        if archive.groups.is_empty() {
            return json!({
                "status": "message",
                "notice": notice_json(&Notice::warning("该文件不包含原神祈愿记录")),
            });
        }
        let profile = self.profile.get_untracked();
        let target = default_target(&archive, 0, &profile);
        let pending = PendingImport {
            source_path: path.to_owned(),
            archive: Rc::new(archive),
            group: 0,
            target,
        };
        let view = self.pending_json(&pending);
        *self.pending.borrow_mut() = Some(pending);
        json!({ "status": "pending", "pending": view })
    }

    fn select_group(&self, index: usize) -> Value {
        let profile = self.profile.get_untracked();
        let mut slot = self.pending.borrow_mut();
        let Some(pending) = slot.as_mut() else {
            return json!({ "ok": false, "pending": Value::Null });
        };
        if index >= pending.archive.groups.len() {
            return json!({ "ok": false, "pending": Value::Null });
        }
        pending.group = index;
        pending.target = default_target(&pending.archive, index, &profile);
        json!({ "ok": true, "pending": self.pending_json(pending) })
    }

    fn select_target(&self, uid: String) -> Value {
        let mut slot = self.pending.borrow_mut();
        let Some(pending) = slot.as_mut() else {
            return json!({ "ok": false, "pending": Value::Null });
        };
        pending.target = uid;
        json!({ "ok": true, "pending": self.pending_json(pending) })
    }

    fn confirm_import(&self) -> Value {
        let Some(pending) = self.pending.borrow().as_ref().map(|pending| {
            (
                Rc::clone(&pending.archive),
                pending.group,
                pending.target.clone(),
            )
        }) else {
            return json!({ "status": "none", "notice": Value::Null });
        };
        let (archive, index, target) = pending;
        let profile = self.profile.get_untracked();
        let Some(group) = archive.groups.get(index) else {
            return json!({
                "status": "message",
                "notice": notice_json(&danger("未找到对应的原神记录组")),
            });
        };
        let Some(uid) = effective_target(&archive, index, &profile, &target) else {
            return json!({
                "status": "message",
                "notice": notice_json(&Notice::warning("请选择目标游戏 UID")),
            });
        };
        let db = match &self.db {
            Ok(db) => db,
            Err(error) => {
                return json!({
                    "status": "message",
                    "notice": notice_json(&danger(error)),
                });
            }
        };
        let plan = match store::preview(db, &uid, group) {
            Ok(plan) => plan,
            Err(error) => {
                return json!({
                    "status": "message",
                    "notice": notice_json(&danger(error)),
                });
            }
        };
        if !plan.has_changes() {
            *self.pending.borrow_mut() = None;
            return json!({
                "status": "closed",
                "notice": notice_json(&Notice::info(format!(
                    "{}。没有可导入的新增记录，本机祈愿记录未变更",
                    plan.summary()
                ))),
            });
        }
        match store::import(db, group, &plan) {
            Ok(backup) => {
                *self.pending.borrow_mut() = None;
                self.record_last_sync(&uid);
                self.revision.update(|revision| *revision += 1);
                json!({
                    "status": "imported",
                    "notice": notice_json(&Notice::success(plan.result_summary(&backup))),
                    "snapshot": self.snapshot(),
                })
            }
            Err(error) => json!({
                "status": "message",
                "notice": notice_json(&danger(format!("导入失败：{error}"))),
            }),
        }
    }

    fn cancel_import(&self) -> Value {
        let had_pending = self.pending.borrow_mut().take().is_some();
        if had_pending {
            json!({
                "status": "cancelled",
                "notice": notice_json(&Notice::info("已取消 UIGF 导入，本机祈愿记录未变更")),
            })
        } else {
            json!({ "status": "none", "notice": Value::Null })
        }
    }

    fn clear_import(&self) {
        *self.pending.borrow_mut() = None;
    }

    fn export_default(&self) -> Value {
        let Some(db) = self.db.as_ref().ok() else {
            return json!({
                "notice": notice_json(&danger("本机数据暂不可用，无法导出祈愿记录")),
            });
        };
        let Some(uid) = self.profile.get_untracked().active_uid else {
            return json!({
                "notice": notice_json(&Notice::warning("请先选择游戏 UID")),
            });
        };
        let folder = db.app_data().bucket_dir(ArchiveBucket::WishExports);
        json!({ "notice": export_notice(db, &uid, &folder) })
    }

    fn cancel_sync(&self) -> Value {
        if !self.sync_view.get_untracked().running {
            return json!({ "ok": false });
        }
        if let Some(flag) = self.sync_cancel.borrow().as_ref() {
            flag.set(true);
        }
        self.sync_view.update(|view| view.cancelling = true);
        json!({ "ok": true })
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

    fn set_pool_order(&self, order: &Value) -> Value {
        let Some(values) = order.as_array() else {
            return json!({
                "ok": false,
                "notice": notice_json(&Notice::warning("卡池顺序格式无效")),
                "snapshot": self.snapshot(),
            });
        };
        let requested = values
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let next = normalize_pool_order(&requested);
        match self.settings.update(|settings| {
            settings.wishes_pool_order.clone_from(&next);
        }) {
            Ok(_) => {
                self.pool_order.set(next);
                json!({
                    "ok": true,
                    "notice": Value::Null,
                    "snapshot": self.snapshot(),
                })
            }
            Err(error) => json!({
                "ok": false,
                "notice": notice_json(&danger(format!("保存卡池顺序失败：{error}"))),
                "snapshot": self.snapshot(),
            }),
        }
    }

    fn clear_wishes(&self) -> Value {
        let Some(db) = self.db.as_ref().ok() else {
            return json!({
                "status": "error",
                "notice": notice_json(&danger("本机数据暂不可用，无法清空祈愿记录")),
                "snapshot": self.snapshot(),
            });
        };
        let Some(uid) = self.profile.get_untracked().active_uid else {
            return json!({
                "status": "error",
                "notice": notice_json(&Notice::warning("请先选择游戏 UID")),
                "snapshot": self.snapshot(),
            });
        };
        match store::clear(db, &uid) {
            Ok(cleared) => {
                *self.pending.borrow_mut() = None;
                self.forget_last_sync(&uid);
                self.revision.update(|revision| *revision += 1);
                json!({
                    "status": "cleared",
                    "backup": cleared.backup.display().to_string(),
                    "removed": cleared.removed,
                    "notice": notice_json(&Notice::success(cleared.result_summary(&uid))),
                    "snapshot": self.snapshot(),
                })
            }
            Err(error) => {
                let notice = if error == "没有可清空的祈愿记录" {
                    Notice::info(error)
                } else {
                    danger(format!("清空祈愿记录失败：{error}"))
                };
                json!({
                    "status": "error",
                    "notice": notice_json(&notice),
                    "snapshot": self.snapshot(),
                })
            }
        }
    }

    fn switch_uid(&self, uid: &str) -> Value {
        let Some(db) = self.db.as_ref().ok() else {
            return json!({
                "ok": false,
                "notice": notice_json(&danger("本机数据暂不可用，无法切换 UID")),
                "snapshot": self.snapshot(),
            });
        };
        match db.select_uid(uid, false) {
            Ok(profile) => {
                self.profile.set(profile);
                self.pending.borrow_mut().take();
                json!({
                    "ok": true,
                    "notice": Value::Null,
                    "snapshot": self.snapshot(),
                })
            }
            Err(error) => json!({
                "ok": false,
                "notice": notice_json(&danger(error)),
                "snapshot": self.snapshot(),
            }),
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one sync orchestration keeps progress, UID isolation, storage and notices together"
    )]
    async fn start_sync(&self) -> Value {
        if self.sync_view.get_untracked().running {
            return json!({
                "status": "busy",
                "code": "busy",
                "cachedUid": Value::Null,
                "notice": notice_json(&Notice::warning("正在同步祈愿记录，请稍候")),
                "snapshot": self.snapshot(),
            });
        }
        let db = match &self.db {
            Ok(db) => db.clone(),
            Err(error) => {
                return json!({
                    "status": "error",
                    "code": "local_data",
                    "cachedUid": Value::Null,
                    "notice": notice_json(&danger(error)),
                    "snapshot": self.snapshot(),
                });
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
            return json!({
                "status": "cancelled",
                "code": "cancelled",
                "cachedUid": Value::Null,
                "notice": notice_json(&notice),
                "snapshot": self.snapshot(),
            });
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
                    SyncError::UidMismatch { cached_uid, .. } => Value::String(cached_uid.clone()),
                    _ => Value::Null,
                };
                let notice = super::port::failure_notice(&error);
                return json!({
                    "status": status,
                    "code": code,
                    "cachedUid": cached_uid,
                    "notice": notice_json(&notice),
                    "snapshot": self.snapshot(),
                });
            }
        };
        let Some(uid) = fetched.uid.clone() else {
            self.finish_sync();
            let notice = Notice::info("没有可同步的祈愿记录");
            return json!({
                "status": "completed",
                "code": "empty",
                "cachedUid": Value::Null,
                "added": 0,
                "uid": Value::Null,
                "notice": notice_json(&notice),
                "snapshot": self.snapshot(),
            });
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
            return json!({
                "status": "error",
                "code": "uid_mismatch",
                "cachedUid": uid,
                "notice": notice_json(&notice),
                "snapshot": self.snapshot(),
            });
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
                json!({
                    "status": "completed",
                    "code": "ok",
                    "cachedUid": Value::Null,
                    "added": added,
                    "uid": uid,
                    "notice": notice_json(&notice),
                    "snapshot": self.snapshot(),
                })
            }
            Err(error) => {
                self.finish_sync();
                let mismatch = error.contains("不一致");
                let notice = if mismatch {
                    Notice::danger(error)
                } else {
                    danger(format!("保存祈愿记录失败：{error}"))
                };
                json!({
                    "status": "error",
                    "code": if mismatch { "uid_mismatch" } else { "storage_error" },
                    "cachedUid": Value::Null,
                    "notice": notice_json(&notice),
                    "snapshot": self.snapshot(),
                })
            }
        }
    }
}

fn current_bridge() -> Option<WishesBridge> {
    BRIDGE.with(|slot| slot.borrow().clone())
}

fn default_snapshot() -> Value {
    json!({
        "revision": 0,
        "dataRevision": 0,
        "activeUid": Value::Null,
        "uids": [],
        "poolOrder": default_pool_order(),
        "lastSync": Value::Null,
        "error": Value::Null,
        "hasRecords": false,
        "totalRecords": 0,
        "overviewError": Value::Null,
        "overview": Value::Null,
        "poolCounts": [],
        "sync": SyncView::default().projection(),
    })
}

/// Installs the effect forwarding profile, revision and statistics changes to
/// the subscribed TSX wishes page. Call once while the workbench mounts.
pub(crate) fn mount_notifications() {
    let last = stored(Option::<Value>::None);
    effect(move || {
        let listener = LISTENER.with(|slot| slot.borrow().listener.clone());
        let Some(bridge) = current_bridge() else {
            return;
        };
        let snapshot = bridge.snapshot();
        let changed = last.with(|previous| {
            if previous.as_ref() == Some(&snapshot) {
                false
            } else {
                *previous = Some(snapshot.clone());
                true
            }
        });
        if changed && let Some(listener) = listener {
            listener.post(snapshot);
        }
    });
}

fn notice_json(notice: &Notice) -> Value {
    json!({
        "tone": tone_key(notice.tone()),
        "message": notice.message(),
    })
}

const fn tone_key(tone: Tone) -> &'static str {
    match tone {
        Tone::Neutral => "neutral",
        Tone::Accent => "accent",
        Tone::Warning => "warning",
        Tone::Danger => "danger",
    }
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

fn export_notice(db: &LocalDb, uid: &str, folder: &Path) -> Value {
    let notice = match store::export(db, uid, folder) {
        Ok(path) => Notice::success(format!("UID {uid} 的祈愿记录已导出：{}", path.display())),
        Err(error) => danger(format!("导出失败：{error}")),
    };
    notice_json(&notice)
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

const fn rarity_number(rarity: Rarity) -> u8 {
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

fn resolved_item_json(
    data: Option<&Data>,
    item_id: &str,
    name: Option<&str>,
    kind: ItemKind,
) -> (String, Option<Value>) {
    if let Some(data) = data
        && let Some(entry) = crate::item_icon::resolve_wish_entry(data, item_id, name, kind)
    {
        let resolved_name = data.name(entry).to_owned();
        let target = json!({
            "category": entry.category().key(),
            "slug": data.slug(entry),
            "name": resolved_name,
            "trailName": resolved_name,
        });
        return (resolved_name, Some(target));
    }
    let fallback = name.map_or_else(|| format!("物品 {item_id}"), |name| name.trim().to_owned());
    (fallback, None)
}

fn progress_record_json(
    pool: Pool,
    rarity: Rarity,
    record: &PityRecord,
    data: Option<&Data>,
) -> Value {
    let limit = if rarity == Rarity::Four {
        statistics::FOUR_STAR_LIMIT
    } else {
        pool.meta().five_star_limit.unwrap_or(90)
    };
    let (name, target) = resolved_item_json(
        data,
        record.item_id(),
        Some(record.name()),
        record.item_kind(),
    );
    json!({
        "itemId": record.item_id(),
        "kind": kind_key(record.item_kind()),
        "kindLabel": record.item_kind().label(),
        "name": name,
        "draws": record.draws(),
        "drawsLabel": record.draws_label(),
        "ratio": record_ratio(record.draws(), limit),
        "tier": tier_key(record.draws(), pool, rarity),
        "upLabel": record.up_label(),
        "target": target,
    })
}

fn pool_card_json(pool: Pool, stats: Option<&PoolStatistics>, data: Option<&Data>) -> Value {
    let empty = PoolStatistics::default();
    let stats = stats.unwrap_or(&empty);
    let meta = pool.meta();
    let five_records = stats
        .five_star_records()
        .iter()
        .map(|record| progress_record_json(pool, Rarity::Five, record, data))
        .collect::<Vec<_>>();
    let four_records = stats
        .four_star_records()
        .iter()
        .map(|record| progress_record_json(pool, Rarity::Four, record, data))
        .collect::<Vec<_>>();
    let five_draws = stats.five_pity_draws();
    let four_draws = stats.four_pity_draws();
    json!({
        "key": pool_key(pool),
        "label": meta.label,
        "cardTestId": meta.card_test_id,
        "filterLabel": meta.filter_label,
        "filterTestId": meta.filter_test_id,
        "fiveToggleTestId": meta.five_toggle_test_id,
        "fourToggleTestId": meta.four_toggle_test_id,
        "progressTestId": meta.progress_test_id,
        "total": stats.total(),
        "stats": {
            "dateRange": format!("起止日期：{}", stats.date_range_label()),
            "averageTitle": if pool == Pool::Character { "5 星 平均 / UP" } else { "5 星 平均" },
            "averageLabel": if pool == Pool::Character {
                stats.up_summary_label()
            } else {
                stats.five_average_label()
            },
            "fiveLabel": stats.stat_label(Rarity::Five),
            "fourLabel": stats.stat_label(Rarity::Four),
            "threeLabel": stats.stat_label(Rarity::Three),
            "unknownLabel": (stats.rarity_count(Rarity::Unknown) > 0)
                .then(|| stats.stat_label(Rarity::Unknown)),
            "smallPityRate": (pool == Pool::Character)
                .then(|| stats.small_pity_rate_label()),
            "smallPityWins": stats.small_pity_wins(),
            "smallPityAttempts": stats.small_pity_attempts(),
            "guaranteeState": stats.character_guarantee().key(),
            "guaranteeLabel": stats.character_guarantee().label(),
        },
        "pity": {
            "five": {
                "label": stats.five_pity_label(pool),
                "short": stats.five_pity_short(pool),
                "ratio": stats.five_pity_ratio(pool),
                "tier": tier_key(five_draws, pool, Rarity::Five),
            },
            "four": {
                "label": stats.four_pity_label(),
                "short": stats.four_pity_short(),
                "ratio": stats.four_pity_ratio(),
                "tier": tier_key(four_draws, pool, Rarity::Four),
            },
        },
        "fiveRecords": five_records,
        "fourRecords": four_records,
    })
}

fn detail_row_json(wish: &Wish, watermark: &str, data: Option<&Data>) -> Value {
    let rarity = wish.rarity();
    let display_name = wish.display_name();
    let pool = wish.pool();
    let (name, target) = resolved_item_json(
        data,
        wish.item_id(),
        Some(display_name.as_str()),
        wish.item_kind(),
    );
    json!({
        "id": wish.id.as_str(),
        "itemId": wish.item_id(),
        "name": name,
        "kind": kind_key(wish.item_kind()),
        "kindLabel": wish.item_kind().label(),
        "poolKey": pool.map_or("unknown", pool_key),
        "poolLabel": pool.map_or("未知卡池", |pool| pool.meta().filter_label),
        "rarityKey": rarity_key(rarity),
        "rarityLabel": rarity_label(rarity),
        "rarity": rarity_number(rarity),
        "watermark": watermark,
        "timeUtc8": wish.display_time_utc8(),
        "target": target,
    })
}

fn category_from_key(key: &str) -> Option<Category> {
    match key {
        "characters" => Some(Category::Characters),
        "weapons" => Some(Category::Weapons),
        "artifact-sets" => Some(Category::ArtifactSets),
        "materials" => Some(Category::Materials),
        "domains" => Some(Category::Domains),
        "enemies" => Some(Category::Enemies),
        "achievements" => Some(Category::Achievements),
        "achievement-groups" => Some(Category::AchievementGroups),
        "foods" => Some(Category::Foods),
        "crafts" => Some(Category::Crafts),
        _ => None,
    }
}

/// TSX-facing wishes statistics, chapter import/export and detail bridge.
#[module]
pub struct NativeWishes;

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module actions receive values from TSX"
)]
impl NativeWishes {
    /// Subscribes to profile, revision, sync and statistics changes, returning
    /// the subscription token and current snapshot.
    pub(crate) fn subscribe(listener: Callback<Value>, _cx: &mut ModuleCx) -> Value {
        let token = NEXT_TOKEN.with(|next| {
            let token = next.get();
            next.set(token.wrapping_add(1).max(1));
            token
        });
        LISTENER.with(|slot| {
            *slot.borrow_mut() = ListenerSlot {
                token,
                listener: Some(listener),
            };
        });
        let snapshot = current_bridge().map_or_else(default_snapshot, |bridge| bridge.snapshot());
        json!({"token": token, "snapshot": snapshot})
    }

    /// Releases the listener registered under `token`.
    pub(crate) fn unsubscribe(token: u32, _cx: &mut ModuleCx) {
        LISTENER.with(|slot| {
            let mut current = slot.borrow_mut();
            if current.token == token {
                *current = ListenerSlot::default();
            }
        });
    }

    /// Returns the current overview snapshot.
    pub(crate) fn get_snapshot(_cx: &mut ModuleCx) -> Value {
        current_bridge().map_or_else(default_snapshot, |bridge| bridge.snapshot())
    }

    /// Returns one filtered detail page projected from the cached history.
    #[must_use]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "native module functions take JSON arguments by value"
    )]
    pub fn detail(request: Value) -> Value {
        current_bridge().map_or_else(
            || json!({ "ok": false, "error": "本机祈愿数据暂不可用" }),
            |bridge| bridge.detail(&request),
        )
    }

    /// Loads and caches one wish item icon by encyclopedia category and slug.
    #[must_use]
    pub async fn icon(category: String, slug: String) -> Option<String> {
        let bridge = current_bridge()?;
        let encyclopedia = bridge.encyclopedia?;
        let data = encyclopedia.data().ok()?;
        let category = category_from_key(&category)?;
        let entry = data.by_slug(category, &slug)?;
        let url = crate::item_icon::entry_icon_url(&data, entry)?;
        let placeholder = crate::item_icon::placeholder_for_entry(&data, entry);
        let cache = bridge.image_cache?;
        cache
            .load(&url, placeholder)
            .await
            .cached_path()
            .map(|path| path.to_string_lossy().into_owned())
    }

    /// Opens the native UIGF file picker and returns the chosen path or error.
    pub(crate) async fn pick_import_file() -> Value {
        let request = pick_paths(
            OpenDialog::files()
                .title("选择 UIGF JSON 文件")
                .filter(FileFilter::new("UIGF JSON", ["json"])),
        );
        match request.await {
            Ok(Some(paths)) => match paths.into_iter().next() {
                Some(path) => json!({
                    "path": path.to_string_lossy(),
                    "error": Value::Null,
                }),
                None => json!({ "path": Value::Null, "error": Value::Null }),
            },
            Ok(None) => json!({ "path": Value::Null, "error": Value::Null }),
            Err(error) => {
                log::warn!("选择 UIGF 文件失败：{error}");
                json!({
                    "path": Value::Null,
                    "error": danger(error).message(),
                })
            }
        }
    }

    /// Reads and imports one UIGF file path, returning a message or pending
    /// ownership dialog projection.
    pub(crate) fn start_import(path: String, _cx: &mut ModuleCx) -> Value {
        current_bridge().map_or_else(
            || {
                json!({
                    "status": "message",
                    "notice": notice_json(&danger("本机祈愿数据暂不可用")),
                })
            },
            |bridge| bridge.start_import(&path),
        )
    }

    /// Selects one archive group in the pending import dialog.
    pub(crate) fn select_import_group(index: u32, _cx: &mut ModuleCx) -> Value {
        let Ok(index) = usize::try_from(index) else {
            return json!({ "ok": false, "pending": Value::Null });
        };
        current_bridge().map_or_else(
            || json!({ "ok": false, "pending": Value::Null }),
            |bridge| bridge.select_group(index),
        )
    }

    /// Selects an explicit target UID in the pending import dialog.
    pub(crate) fn select_import_target(uid: String, _cx: &mut ModuleCx) -> Value {
        current_bridge().map_or_else(
            || json!({ "ok": false, "pending": Value::Null }),
            |bridge| bridge.select_target(uid),
        )
    }

    /// Confirms the pending import after backing up the target UID's history.
    pub(crate) fn confirm_import(_cx: &mut ModuleCx) -> Value {
        current_bridge().map_or_else(
            || json!({ "status": "none", "notice": Value::Null }),
            |bridge| bridge.confirm_import(),
        )
    }

    /// Cancels the pending import dialog and reports the cancellation notice.
    pub(crate) fn cancel_import(_cx: &mut ModuleCx) -> Value {
        current_bridge().map_or_else(
            || json!({ "status": "none", "notice": Value::Null }),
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
    pub(crate) fn export_default(_cx: &mut ModuleCx) -> Value {
        current_bridge().map_or_else(
            || json!({ "notice": Value::Null }),
            |bridge| bridge.export_default(),
        )
    }

    /// Opens the folder picker and exports the active UID's wish history there.
    pub(crate) async fn export_with_picker() -> Value {
        let Some(bridge) = current_bridge() else {
            return json!({ "cancelled": false, "notice": Value::Null });
        };
        let Some(uid) = bridge.profile_mirror.borrow().active_uid.clone() else {
            return json!({
                "cancelled": false,
                "notice": notice_json(&Notice::warning("请先选择游戏 UID")),
            });
        };
        let db = match &bridge.db {
            Ok(db) => db.clone(),
            Err(error) => {
                return json!({
                    "cancelled": false,
                    "notice": notice_json(&danger(error)),
                });
            }
        };
        let request = pick_paths(OpenDialog::folders().title("选择 UIGF 导出目录"));
        match request.await {
            Ok(Some(paths)) => match paths.first() {
                Some(folder) => json!({
                    "cancelled": false,
                    "notice": export_notice(&db, &uid, folder),
                }),
                None => json!({ "cancelled": true, "notice": Value::Null }),
            },
            Ok(None) => json!({ "cancelled": true, "notice": Value::Null }),
            Err(error) => {
                log::warn!("选择 UIGF 导出目录失败：{error}");
                json!({
                    "cancelled": false,
                    "notice": notice_json(&danger("无法打开目录选择窗口，请稍后重试。")),
                })
            }
        }
    }

    /// Starts an incremental wish-history sync from the game web cache and
    /// returns the terminal outcome plus refreshed snapshot.
    pub(crate) async fn start_sync() -> Value {
        let Some(bridge) = current_bridge() else {
            return json!({
                "status": "error",
                "code": "local_data",
                "cachedUid": Value::Null,
                "notice": notice_json(&danger("本机祈愿数据暂不可用")),
                "snapshot": default_snapshot(),
            });
        };
        bridge.start_sync().await
    }

    /// Requests cancellation of the active wish-history sync.
    pub(crate) fn cancel_sync(_cx: &mut ModuleCx) -> Value {
        current_bridge().map_or_else(|| json!({ "ok": false }), |bridge| bridge.cancel_sync())
    }

    /// Persists the user-ordered pool overview card keys and returns the new snapshot.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "native module actions receive JSON arguments by value from TSX"
    )]
    pub(crate) fn set_pool_order(order: Value, _cx: &mut ModuleCx) -> Value {
        current_bridge().map_or_else(
            || {
                json!({
                    "ok": false,
                    "notice": notice_json(&danger("本机祈愿数据暂不可用")),
                    "snapshot": default_snapshot(),
                })
            },
            |bridge| bridge.set_pool_order(&order),
        )
    }

    /// Clears only the active UID's wish records after writing a backup file.
    pub(crate) fn clear_wishes(_cx: &mut ModuleCx) -> Value {
        current_bridge().map_or_else(
            || {
                json!({
                    "status": "error",
                    "notice": notice_json(&danger("本机祈愿数据暂不可用")),
                    "snapshot": default_snapshot(),
                })
            },
            |bridge| bridge.clear_wishes(),
        )
    }

    /// Switches the active UID space in place for one-step sync error repair.
    pub(crate) fn switch_uid(uid: String, _cx: &mut ModuleCx) -> Value {
        current_bridge().map_or_else(
            || {
                json!({
                    "ok": false,
                    "notice": notice_json(&danger("本机祈愿数据暂不可用")),
                    "snapshot": default_snapshot(),
                })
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
        let card = pool_card_json(Pool::Character, pools.get(&Pool::Character), None);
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
        let row = detail_row_json(
            &records[1],
            marks.get("3").map_or("?", String::as_str),
            None,
        );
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
