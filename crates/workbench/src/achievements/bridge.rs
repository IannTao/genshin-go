//! Strongly typed projection bridge for the TSX achievement management page.
//!
//! Notice, tone and page-window projections follow
//! `docs/architecture/reactive-bridge.md`.
//!
//! The offline catalog, record merge, filters, group search and paging all run
//! in Rust. TSX receives one lightweight page projection plus toggles, UIAF
//! import/export actions and small dialog metadata.

use super::{
    archive::{Archive, Record},
    store,
};
use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Data},
    error_text::{Notice, NoticeSnapshot, danger},
    page_window::PageWindow,
};
use genshin_go_core::local_db::{ArchiveBucket, LocalDb};
use nsh_core::prelude::*;

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    path::Path,
    rc::Rc,
};

const PAGE_SIZE: usize = 30;
const MAX_PAGE_SIZE: usize = 60;
const PRIMOGEM_MATERIAL_ID: u32 = 201;
const PRIMOGEM_PER_PULL: u32 = 160;

/// Tab key accepted by the achievements browse filter.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementBrowseFilters {
    /// Category key: `all`, `outside` or a numeric collection id.
    #[prop(default)]
    pub category: String,
    /// Version filter value.
    pub version: Option<String>,
    /// Completion filter value.
    pub completed: Option<bool>,
    /// Whether to show hidden achievements only.
    #[prop(default)]
    pub hidden_only: bool,
    /// Whether to show commissions only.
    #[prop(default)]
    pub commission_only: bool,
    /// Sort key.
    #[prop(default)]
    pub sort: String,
}

/// Request for one achievements browse page.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementBrowseRequest {
    /// Search query text.
    #[prop(default)]
    pub query: String,
    /// Active filters.
    #[prop(default)]
    pub filters: AchievementBrowseFilters,
    /// Zero-based page index.
    #[prop(default)]
    pub page: usize,
    /// Optional page size.
    pub page_size: Option<usize>,
}

/// One achievement completion toggle change.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementToggleChange {
    /// Achievement id.
    pub id: u32,
    /// Target completion state.
    pub completed: bool,
}

/// Request for toggling achievement completion.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementToggleRequest {
    /// Completion changes.
    pub changes: Vec<AchievementToggleChange>,
}

/// Response for toggle and standard-page actions.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementActionResponse {
    /// Whether the action succeeded.
    pub ok: bool,
    /// Optional notice message.
    pub message: Option<NoticeSnapshot>,
}

/// Request for reading one UIAF file.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementReadImportRequest {
    /// UIAF file path.
    pub path: String,
}

/// Request carrying the pending import token and target UID.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementImportTargetRequest {
    /// Pending import token.
    pub token: u64,
    /// Target UID.
    pub uid: String,
}

/// Request for exporting one UID's achievements.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementExportRequest {
    /// Target UID.
    pub uid: String,
}

/// Link to the matching encyclopedia achievement entry.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementLinkRef {
    /// Encyclopedia category key.
    pub category: String,
    /// Encyclopedia slug.
    pub slug: String,
    /// Achievement display name.
    pub name: String,
    /// Trail label.
    pub trail_name: String,
    /// Link test id.
    pub test_id: String,
}

/// One achievement row projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementRowProjection {
    /// Achievement id.
    pub id: u32,
    /// Catalog title.
    pub title: String,
    /// Player-facing display name.
    pub display_name: String,
    /// Catalog description, when known.
    pub description: Option<String>,
    /// Completion state.
    pub completed: bool,
    /// Completion badge label.
    pub badge_label: Option<String>,
    /// Progress label.
    pub progress_label: Option<String>,
    /// Meta line.
    pub meta_line: Option<String>,
    /// Completion detail text.
    pub completion_details: Option<String>,
    /// Completion timestamp label.
    pub completion_time: Option<String>,
    /// Completion source label.
    pub completion_source: Option<String>,
    /// Stage number for multi-stage achievements.
    pub stage_number: Option<u32>,
    /// Roman stage badge.
    pub stage_badge: Option<String>,
    /// Whether hidden.
    pub hidden: bool,
    /// Whether a commission achievement.
    pub commission: bool,
    /// Reward primogem count.
    pub reward: Option<u32>,
    /// Game version.
    pub version: Option<String>,
    /// Toggle test id.
    pub toggle_test_id: String,
    /// Toggle accessibility label.
    pub toggle_label: String,
    /// Affected achievement ids.
    pub toggle_ids: Vec<u32>,
    /// Row test id.
    pub row_test_id: String,
    /// Encyclopedia link.
    pub link: Option<AchievementLinkRef>,
    /// Missing-entry fallback text.
    pub missing_text: Option<String>,
}

/// One achievement group projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementGroupProjection {
    /// Group id.
    pub id: u32,
    /// Whether the group has multiple stages.
    pub multi_stage: bool,
    /// Group title.
    pub title: Option<String>,
    /// Multi-stage header text.
    pub header_text: Option<String>,
    /// Completed stage count.
    pub completed: Option<usize>,
    /// Total stage count.
    pub total: Option<usize>,
    /// Total reward primogems.
    pub total_reward: Option<u32>,
    /// Whether every stage is completed.
    pub all_completed: Option<bool>,
    /// Whether hidden.
    pub hidden: Option<bool>,
    /// Whether a commission.
    pub commission: Option<bool>,
    /// Tri-state checkbox value.
    pub checked: Option<String>,
    /// Group toggle label.
    pub toggle_label: Option<String>,
    /// Group toggle test id.
    pub toggle_test_id: Option<String>,
    /// Group toggle target ids.
    pub toggle_ids: Option<Vec<u32>>,
    /// Target completion state for the group toggle.
    pub toggle_completed: Option<bool>,
    /// Group test id.
    pub group_test_id: Option<String>,
    /// Matching rows.
    pub rows: Vec<AchievementRowProjection>,
    /// Complete stage rows for multi-stage groups.
    pub stage_rows: Option<Vec<AchievementRowProjection>>,
}

/// Filter counts for the browse response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementFilterCounts {
    /// Total count.
    pub total: usize,
    /// Completed count.
    pub completed: usize,
    /// Incomplete count.
    pub incomplete: usize,
}

/// One version filter option.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementVersionOption {
    /// Version value.
    pub value: String,
    /// Version label.
    pub label: String,
}

/// Filter projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementFilterProjection {
    /// Selected completion filter.
    pub selected: String,
    /// Filter counts.
    pub counts: AchievementFilterCounts,
    /// Hidden-only flag.
    pub hidden_only: bool,
    /// Commission-only flag.
    pub commission_only: bool,
    /// Selected version.
    pub version: Option<String>,
    /// Selected version label.
    pub version_label: String,
    /// Available versions.
    pub versions: Vec<AchievementVersionOption>,
    /// Selected sort key.
    pub sort: String,
}

/// Overview projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementOverviewProjection {
    /// Category key.
    pub category: String,
    /// Category name.
    pub category_name: String,
    /// Completed count.
    pub completed: usize,
    /// Total count.
    pub total: usize,
    /// Completion percentage.
    pub percent: usize,
    /// Earned reward primogems.
    pub earned_reward: u32,
    /// Total reward primogems.
    pub total_reward: u32,
    /// Remaining reward primogems.
    pub remaining_reward: u32,
    /// Remaining pulls.
    pub pulls: u32,
    /// Completed hidden count.
    pub hidden_completed: usize,
    /// Total hidden count.
    pub hidden_total: usize,
    /// Hidden completion percent.
    pub hidden_percent: usize,
    /// Whether all completed.
    pub all_completed: bool,
}

/// Filtered totals projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementFilteredProjection {
    /// Total matched.
    pub total: usize,
    /// Completed matched.
    pub completed: usize,
    /// Total reward.
    pub total_reward: u32,
    /// Earned reward.
    pub earned_reward: u32,
    /// Remaining reward.
    pub remaining_reward: u32,
    /// Remaining pulls.
    pub pulls: u32,
}

/// Catalog metadata projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementCatalogProjection {
    /// Game version.
    pub version: String,
    /// Total catalog achievements.
    pub total_achievements: usize,
    /// Total catalog groups.
    pub total_groups: usize,
    /// Last sync label.
    pub last_sync: Option<String>,
}

/// Batch toggle projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementBatchProjection {
    /// Batch label.
    pub label: String,
    /// Category name.
    pub name: String,
    /// Target completion state.
    pub completed: bool,
    /// Target achievement ids.
    pub targets: Vec<u32>,
    /// Target count.
    pub count: usize,
    /// Toggle test id.
    pub toggle_test_id: String,
}

/// Page projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementPageProjection {
    /// Current page index.
    pub page: usize,
    /// Page count.
    pub page_count: usize,
    /// Page size.
    pub page_size: usize,
    /// Total groups.
    pub total_groups: usize,
    /// Status line.
    pub status: Option<String>,
    /// Whether a previous page exists.
    pub has_prev: bool,
    /// Whether a next page exists.
    pub has_next: bool,
    /// Previous button test id.
    pub prev_test_id: String,
    /// Next button test id.
    pub next_test_id: String,
    /// Status test id.
    pub status_test_id: String,
    /// Whether groups exist.
    pub has_groups: bool,
}

/// List stats projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementListStats {
    /// Completed count.
    pub completed: usize,
    /// Total count.
    pub total: usize,
}

/// Primogem reward icon projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementPrimogemProjection {
    /// Material id.
    pub id: u32,
    /// Icon name.
    pub icon_name: String,
}

/// Collection reward icon projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementCollectionReward {
    /// Reward id.
    pub id: u32,
    /// Reward name.
    pub name: String,
    /// Reward key.
    pub key: String,
    /// Icon name.
    pub icon_name: String,
}

/// One collection card item.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementCollectionItem {
    /// Category key.
    pub key: String,
    /// Numeric category id.
    pub id: Option<u32>,
    /// Display name.
    pub name: String,
    /// Meta summary.
    pub meta: String,
    /// Whether selected.
    pub selected: bool,
    /// Test id.
    pub test_id: String,
    /// Completed count.
    pub completed: Option<usize>,
    /// Total count.
    pub total: Option<usize>,
    /// Completion percent.
    pub percent: Option<usize>,
    /// Earned reward.
    pub earned_reward: Option<u32>,
    /// Total reward.
    pub total_reward: Option<u32>,
    /// Remaining reward.
    pub remaining_reward: Option<u32>,
    /// Icon name.
    pub icon_name: Option<String>,
    /// Reward icon.
    pub reward: Option<AchievementCollectionReward>,
    /// Collection kind.
    pub kind: Option<String>,
}

/// Quick collection filter group.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementQuickGroup {
    /// Group key.
    pub key: String,
    /// Item count.
    pub count: usize,
}

/// Collections projection.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementCollectionsProjection {
    /// Total collection count.
    pub total: usize,
    /// All-achievements collection card.
    pub all: AchievementCollectionItem,
    /// Collection cards.
    pub items: Vec<AchievementCollectionItem>,
    /// Outside-catalog collection card.
    pub outside: Option<AchievementCollectionItem>,
    /// Quick filter groups.
    pub quick_groups: Vec<AchievementQuickGroup>,
}

/// Complete browse response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementBrowseResponse {
    /// Whether the service is available.
    pub available: bool,
    /// Active UID.
    pub uid: Option<String>,
    /// Error text.
    pub error: Option<String>,
    /// Warning text.
    pub warning: Option<String>,
    /// Catalog metadata.
    pub catalog: Option<AchievementCatalogProjection>,
    /// Whether records exist.
    pub has_records: bool,
    /// Overview projection.
    pub overview: Option<AchievementOverviewProjection>,
    /// Filter projection.
    pub filters: Option<AchievementFilterProjection>,
    /// Filtered totals.
    pub filtered: Option<AchievementFilteredProjection>,
    /// Batch toggle.
    pub batch: Option<AchievementBatchProjection>,
    /// Page projection.
    pub page: Option<AchievementPageProjection>,
    /// Group projections.
    pub groups: Vec<AchievementGroupProjection>,
    /// List stats.
    pub list_stats: Option<AchievementListStats>,
    /// Collections projection.
    pub collections: Option<AchievementCollectionsProjection>,
    /// Primogem reward projection.
    pub primogem: Option<AchievementPrimogemProjection>,
}

/// Read-import response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementReadImportResponse {
    /// Whether reading succeeded.
    pub ok: bool,
    /// Pending token.
    pub token: Option<u64>,
    /// Declared UID.
    pub uid: Option<String>,
    /// Record count.
    pub record_count: Option<usize>,
    /// Known UIDs.
    pub uids: Option<Vec<String>>,
    /// Whether the declared UID has no local space.
    pub declared_missing: Option<bool>,
    /// Auto-selected target UID.
    pub auto_target: Option<String>,
    /// Notice message.
    pub message: Option<NoticeSnapshot>,
}

/// Preview-import response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementPreviewImportResponse {
    /// Whether preview succeeded.
    pub ok: bool,
    /// Target UID.
    pub uid: Option<String>,
    /// Summary text.
    pub summary: Option<String>,
    /// Overlap text.
    pub overlap: Option<String>,
    /// Whether changes exist.
    pub has_changes: Option<bool>,
    /// Added count.
    pub added: Option<usize>,
    /// Updated count.
    pub updated: Option<usize>,
    /// Unchanged count.
    pub unchanged: Option<usize>,
    /// Duplicate count.
    pub duplicates: Option<usize>,
    /// Conflict count.
    pub conflicts: Option<usize>,
    /// Notice message.
    pub message: Option<NoticeSnapshot>,
}

/// Commit-import response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementCommitImportResponse {
    /// Whether commit succeeded.
    pub ok: bool,
    /// Whether records changed.
    pub changed: Option<bool>,
    /// Backup file path.
    pub backup_path: Option<String>,
    /// Summary text.
    pub summary: Option<String>,
    /// Overlap text.
    pub overlap: Option<String>,
    /// Notice message.
    pub message: Option<NoticeSnapshot>,
}

/// Export response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementExportResponse {
    /// Whether export succeeded.
    pub ok: bool,
    /// Exported file path.
    pub path: Option<String>,
    /// Notice message.
    pub message: Option<NoticeSnapshot>,
}

/// File picker response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementPickResponse {
    /// Selected path.
    pub path: Option<String>,
    /// Picker error.
    pub error: Option<String>,
}

/// Cancel-import response.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub(crate) struct AchievementCancelImportResponse {
    /// Whether cancel completed.
    pub ok: bool,
}
/// Runtime services shared by the TSX achievements page and the Rust bridge.
#[derive(Clone)]
pub(crate) struct BridgeServices {
    pub(crate) db: Result<LocalDb, String>,
    pub(crate) revision: Signal<u64>,
    pub(crate) encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    #[cfg(feature = "fixture")]
    pub(crate) observers: crate::bridge_observers::BridgeObservers,
}

struct PendingUiaf {
    token: u64,
    archive: Rc<Archive>,
}

#[derive(Clone)]
struct AchievementsState {
    db: Result<LocalDb, String>,
    revision: Option<Signal<u64>>,
    encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    next_token: Rc<Cell<u64>>,
    pending: Rc<RefCell<Option<PendingUiaf>>>,
    #[cfg(feature = "fixture")]
    observers: crate::bridge_observers::BridgeObservers,
}

thread_local! {
    static BRIDGE: RefCell<Option<AchievementsState>> = const { RefCell::new(None) };
}

/// Installs the shared achievement services for the TSX page.
pub(crate) fn install(services: BridgeServices) {
    let bridge = AchievementsState {
        db: services.db,
        revision: Some(services.revision),
        encyclopedia: services.encyclopedia,
        next_token: Rc::new(Cell::new(1)),
        pending: Rc::new(RefCell::new(None)),
        #[cfg(feature = "fixture")]
        observers: services.observers,
    };
    BRIDGE.with(|slot| {
        *slot.borrow_mut() = Some(bridge);
    });
}

fn bridge() -> AchievementsState {
    BRIDGE
        .with(|slot| slot.borrow().clone())
        .unwrap_or_else(|| AchievementsState {
            db: Err("成就数据服务尚未就绪".to_owned()),
            revision: None,
            encyclopedia: None,
            next_token: Rc::new(Cell::new(1)),
            pending: Rc::new(RefCell::new(None)),
            #[cfg(feature = "fixture")]
            observers: crate::bridge_observers::BridgeObservers::default(),
        })
}

fn danger_snapshot(message: impl AsRef<str>) -> NoticeSnapshot {
    danger(message).snapshot()
}

#[derive(Clone)]
struct Catalog {
    version: String,
    categories: Vec<CatalogCategory>,
    entries: Vec<CatalogEntry>,
    versions: BTreeSet<String>,
}

#[derive(Clone)]
struct CatalogReward {
    id: u32,
    name: String,
    key: String,
    icon_name: String,
}

#[derive(Clone)]
struct CatalogCategory {
    id: u32,
    name: String,
    icon_name: String,
    reward: Option<CatalogReward>,
}

#[derive(Clone)]
struct CatalogEntry {
    id: u32,
    title: String,
    description: String,
    category: u32,
    version: String,
    reward: u32,
    hidden: bool,
    commission: bool,
    stage: Option<Stage>,
}

#[derive(Clone, Copy)]
struct Stage {
    first_id: u32,
    number: u32,
    target: u32,
}

impl Catalog {
    #[expect(
        clippy::too_many_lines,
        reason = "one catalog projection keeps categories, entries, versions and capability checks together"
    )]
    fn from_encyclopedia(data: &Data) -> Result<Self, String> {
        let catalog = data.catalog();
        catalog
            .validate_achievement_commissions()
            .map_err(|error| {
                format!("当前游戏资料包缺少成就委托标记，无法筛选委托任务：{error}")
            })?;
        let materials = catalog
            .materials
            .iter()
            .map(|material| {
                (
                    material.id.get(),
                    (
                        material.key.as_str().to_owned(),
                        material.name.clone(),
                        material.icon.icon_name.clone(),
                    ),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let mut groups = BTreeMap::<u32, usize>::new();
        for achievement in &catalog.achievements {
            *groups.entry(achievement.stage.first_id).or_default() += 1;
        }
        let mut categories = catalog
            .achievement_groups
            .iter()
            .map(|group| {
                let reward = group.reward.as_ref().and_then(|item| {
                    let id = item.id.get();
                    let (key, material_name, icon_name) = materials.get(&id)?;
                    Some(CatalogReward {
                        id,
                        name: if item.name.trim().is_empty() {
                            material_name.clone()
                        } else {
                            item.name.clone()
                        },
                        key: key.clone(),
                        icon_name: icon_name.clone(),
                    })
                });
                Ok((
                    u64::from(group.sort_order),
                    CatalogCategory {
                        id: group.id.get(),
                        name: group.name.clone(),
                        icon_name: group.icon.icon_name.clone(),
                        reward,
                    },
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        categories.sort_by_key(|(order, category)| (*order, category.id));
        let mut entries = catalog
            .achievements
            .iter()
            .map(|achievement| {
                let multi_stage = groups
                    .get(&achievement.stage.first_id)
                    .is_some_and(|count| *count > 1);
                Ok((
                    u64::from(achievement.sort_order),
                    CatalogEntry {
                        id: achievement.id.get(),
                        title: achievement.title.clone(),
                        description: achievement
                            .description
                            .replace("{param0}", &achievement.stage.target.to_string()),
                        category: achievement.group.get(),
                        version: achievement.version.clone(),
                        reward: achievement.reward,
                        hidden: achievement.hidden,
                        commission: achievement.commission,
                        stage: multi_stage.then_some(Stage {
                            first_id: achievement.stage.first_id,
                            number: achievement.stage.number,
                            target: achievement.stage.target,
                        }),
                    },
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        entries.sort_by_key(|(order, entry)| {
            (
                *order,
                entry.stage.map_or(0, |stage| stage.number),
                entry.id,
            )
        });
        let versions = entries
            .iter()
            .map(|(_, entry)| entry.version.clone())
            .collect();
        Ok(Self {
            version: data.game_version().to_owned(),
            categories: categories
                .into_iter()
                .map(|(_, category)| category)
                .collect(),
            entries: entries.into_iter().map(|(_, entry)| entry).collect(),
            versions,
        })
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Category {
    #[default]
    All,
    Catalog(u32),
    Outside,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Sort {
    #[default]
    Catalog,
    IncompleteFirst,
    RewardDesc,
    VersionDesc,
}

impl Sort {
    fn parse(value: Option<&str>) -> Self {
        match value {
            Some("incomplete") => Self::IncompleteFirst,
            Some("rewardDesc") => Self::RewardDesc,
            Some("versionDesc") => Self::VersionDesc,
            _ => Self::Catalog,
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::Catalog => "catalog",
            Self::IncompleteFirst => "incomplete",
            Self::RewardDesc => "rewardDesc",
            Self::VersionDesc => "versionDesc",
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Filters {
    category: Category,
    version: Option<String>,
    completed: Option<bool>,
    hidden_only: bool,
    commission_only: bool,
    sort: Sort,
}

struct SearchQuery {
    text: String,
    id: Option<u32>,
}

#[derive(Clone, Copy)]
struct Row {
    entry: Option<usize>,
    id: u32,
    record: Option<Record>,
}

impl Row {
    fn entry(self, catalog: &Catalog) -> Option<&CatalogEntry> {
        self.entry.and_then(|index| catalog.entries.get(index))
    }

    fn completed(self) -> bool {
        self.record.is_some_and(Record::completed)
    }

    fn category(self, catalog: &Catalog) -> Category {
        self.entry(catalog)
            .map_or(Category::Outside, |entry| Category::Catalog(entry.category))
    }

    fn reward(self, catalog: &Catalog) -> u32 {
        self.entry(catalog).map_or(0, |entry| entry.reward)
    }

    fn hidden(self, catalog: &Catalog) -> bool {
        self.entry(catalog).is_some_and(|entry| entry.hidden)
    }

    fn commission(self, catalog: &Catalog) -> bool {
        self.entry(catalog).is_some_and(|entry| entry.commission)
    }

    fn stage_number(self, catalog: &Catalog) -> u32 {
        self.entry(catalog)
            .and_then(|entry| entry.stage)
            .map_or(1, |stage| stage.number)
    }

    fn matches_filters(self, catalog: &Catalog, filters: &Filters) -> bool {
        let entry = self.entry(catalog);
        let in_category = match filters.category {
            Category::All => entry.is_some(),
            category => self.category(catalog) == category,
        };
        in_category
            && filters
                .version
                .as_deref()
                .is_none_or(|version| entry.is_some_and(|entry| entry.version == version))
            && (!filters.hidden_only || self.hidden(catalog))
            && (!filters.commission_only || self.commission(catalog))
    }

    fn matches_search(self, catalog: &Catalog, search: &SearchQuery) -> bool {
        search.text.is_empty()
            || search.id == Some(self.id)
            || self.entry(catalog).is_some_and(|entry| {
                entry.title.contains(&search.text) || entry.description.contains(&search.text)
            })
    }

    fn matches_scope(self, catalog: &Catalog, filters: &Filters, search: &SearchQuery) -> bool {
        self.matches_search(catalog, search) && self.matches_filters(catalog, filters)
    }
}

#[derive(Clone, Copy, Default)]
struct Stats {
    completed: usize,
    total: usize,
    earned_reward: u32,
    total_reward: u32,
    hidden_completed: usize,
    hidden_total: usize,
}

impl Stats {
    fn add(&mut self, row: Row, catalog: &Catalog) {
        let reward = row.reward(catalog);
        let hidden = row.hidden(catalog);
        self.total += 1;
        self.completed += usize::from(row.completed());
        self.total_reward += reward;
        self.earned_reward += if row.completed() { reward } else { 0 };
        if hidden {
            self.hidden_total += 1;
            self.hidden_completed += usize::from(row.completed());
        }
    }

    fn percentage(self) -> usize {
        self.completed
            .checked_mul(100)
            .and_then(|value| value.checked_div(self.total))
            .unwrap_or(0)
    }

    const fn remaining_reward(self) -> u32 {
        self.total_reward.saturating_sub(self.earned_reward)
    }
}

struct Entries {
    catalog: Rc<Catalog>,
    groups: BTreeMap<u32, Vec<Row>>,
    group_order: Vec<u32>,
    counts: BTreeMap<Category, Stats>,
}

impl Entries {
    fn new(catalog: Rc<Catalog>, records: Vec<Record>) -> Self {
        let mut saved: BTreeMap<_, _> = records
            .into_iter()
            .map(|record| (record.id(), record))
            .collect();
        let mut entries = Self {
            groups: BTreeMap::new(),
            group_order: Vec::new(),
            counts: BTreeMap::new(),
            catalog,
        };
        let catalog = entries.catalog.clone();
        for (index, entry) in catalog.entries.iter().enumerate() {
            let row = Row {
                entry: Some(index),
                id: entry.id,
                record: saved.remove(&entry.id),
            };
            let group = entry.stage.map_or(entry.id, |stage| stage.first_id);
            entries.add(group, row);
        }
        for (id, record) in saved {
            let row = Row {
                entry: None,
                id,
                record: Some(record),
            };
            entries.add(id, row);
        }
        entries
    }

    fn add(&mut self, group: u32, row: Row) {
        if !self.groups.contains_key(&group) {
            self.group_order.push(group);
        }
        self.groups.entry(group).or_default().push(row);
        let category = row.category(&self.catalog);
        self.counts
            .entry(category)
            .or_default()
            .add(row, &self.catalog);
        if row.entry.is_some() {
            self.counts
                .entry(Category::All)
                .or_default()
                .add(row, &self.catalog);
        }
    }

    fn stats(&self, category: Category) -> Stats {
        self.counts.get(&category).copied().unwrap_or_default()
    }

    fn all_completed(&self, category: Category) -> bool {
        let stats = self.stats(category);
        stats.total > 0 && stats.completed == stats.total
    }

    fn completion_targets(&self, category: Category, target_completed: bool) -> Vec<u32> {
        self.groups
            .values()
            .flatten()
            .filter(|row| row.entry.is_some())
            .filter(|row| category == Category::All || row.category(&self.catalog) == category)
            .filter(|row| row.completed() != target_completed)
            .map(|row| row.id)
            .collect()
    }
}

struct Scope {
    stats: Stats,
    shown: Stats,
    groups: Vec<(u32, Vec<Row>)>,
}

impl Scope {
    fn build(entries: &Entries, filters: &Filters, search: &SearchQuery) -> Self {
        let mut stats = Stats::default();
        let mut shown = Stats::default();
        let mut groups = Vec::new();
        for id in &entries.group_order {
            let Some(rows) = entries.groups.get(id) else {
                continue;
            };
            let mut matching = Vec::new();
            for &row in rows {
                if !row.matches_scope(&entries.catalog, filters, search) {
                    continue;
                }
                stats.add(row, &entries.catalog);
                if filters
                    .completed
                    .is_none_or(|completed| row.completed() == completed)
                {
                    shown.add(row, &entries.catalog);
                    matching.push(row);
                }
            }
            if !matching.is_empty() {
                groups.push((*id, matching));
            }
        }
        let catalog = &entries.catalog;
        match filters.sort {
            Sort::Catalog => {}
            Sort::IncompleteFirst => {
                groups.sort_by_key(|(_, rows)| rows.iter().all(|row| row.completed()));
            }
            Sort::RewardDesc => {
                groups.sort_by(|left, right| {
                    let left_reward: u32 = left.1.iter().map(|row| row.reward(catalog)).sum();
                    let right_reward: u32 = right.1.iter().map(|row| row.reward(catalog)).sum();
                    right_reward.cmp(&left_reward)
                });
            }
            Sort::VersionDesc => {
                groups.sort_by(|left, right| {
                    let left_version = left
                        .1
                        .iter()
                        .filter_map(|row| row.entry(catalog).map(|entry| entry.version.as_str()))
                        .max_by(|a, b| compare_versions(a, b))
                        .unwrap_or("");
                    let right_version = right
                        .1
                        .iter()
                        .filter_map(|row| row.entry(catalog).map(|entry| entry.version.as_str()))
                        .max_by(|a, b| compare_versions(a, b))
                        .unwrap_or("");
                    compare_versions(right_version, left_version)
                });
            }
        }
        Self {
            stats,
            shown,
            groups,
        }
    }
}

fn version_key(version: &str) -> Vec<u32> {
    version
        .split('.')
        .filter_map(|part| part.parse::<u32>().ok())
        .collect()
}

fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    version_key(left).cmp(&version_key(right))
}

fn parse_filters(input: &AchievementBrowseFilters) -> Filters {
    Filters {
        category: if input.category == "outside" {
            Category::Outside
        } else if let Ok(id) = input.category.parse::<u32>() {
            Category::Catalog(id)
        } else {
            Category::All
        },
        version: input
            .version
            .as_deref()
            .filter(|value| !value.is_empty())
            .map(str::to_owned),
        completed: input.completed,
        hidden_only: input.hidden_only,
        commission_only: input.commission_only,
        sort: Sort::parse(Some(input.sort.as_str())),
    }
}
fn category_name(entries: &Entries, category: Category) -> String {
    match category {
        Category::All => "全部成就".to_owned(),
        Category::Outside => "目录外成就".to_owned(),
        Category::Catalog(id) => entries
            .catalog
            .categories
            .iter()
            .find(|item| item.id == id)
            .map_or_else(|| "成就合辑".to_owned(), |item| item.name.clone()),
    }
}

fn collection_meta(entries: &Entries, category: Category) -> String {
    let stats = entries.stats(category);
    format!(
        "已完成 {}/{} · 原石 {}/{}",
        stats.completed, stats.total, stats.earned_reward, stats.total_reward,
    )
}

fn version_label(version: Option<&str>) -> String {
    version.map_or_else(|| "全部版本".into(), |value| format!("v{value}"))
}

fn stage_badge(number: u32) -> &'static str {
    match number {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        _ => "…",
    }
}

fn link_projection(data: Option<&Data>, id: u32, prefix: &str) -> Option<AchievementLinkRef> {
    let data = data?;
    let entry = data.by_internal_id(EncyclopediaCategory::Achievements, i64::from(id))?;
    let name = data.name(entry).to_owned();
    Some(AchievementLinkRef {
        category: "achievements".to_owned(),
        slug: data.slug(entry).clone(),
        name: name.clone(),
        trail_name: name,
        test_id: format!("{prefix}{id}"),
    })
}
fn row_display(entries: &Entries, row: Row) -> (String, String, Option<String>) {
    let Some(entry) = row.entry(&entries.catalog) else {
        let progress = row.record.and_then(|record| {
            (record.current() > 0).then(|| format!("进度 {}", record.current()))
        });
        return (
            "未识别的成就".to_owned(),
            "未识别的成就".to_owned(),
            progress,
        );
    };
    let title = entry.title.clone();
    let name = entry.stage.map_or_else(
        || title.clone(),
        |stage| format!("{title} · 第 {} 阶段", stage.number),
    );
    let mut parts = Vec::new();
    if let Some(stage) = entry.stage {
        parts.push(format!("第 {} 阶段 · 目标 {}", stage.number, stage.target));
    }
    if let Some(record) = row.record
        && record.current() > 0
    {
        parts.push(format!("进度 {}", record.current()));
    }
    let meta_line = (!parts.is_empty()).then(|| parts.join(" · "));
    (title, name, meta_line)
}

fn toggle_ids(entries: &Entries, row: Row, stages: Option<&[Row]>) -> Vec<u32> {
    let completed = row.completed();
    stages.map_or_else(
        || vec![row.id],
        |stages| {
            stages
                .iter()
                .filter(|candidate| {
                    if completed {
                        candidate.stage_number(&entries.catalog)
                            >= row.stage_number(&entries.catalog)
                    } else {
                        candidate.stage_number(&entries.catalog)
                            <= row.stage_number(&entries.catalog)
                    }
                })
                .map(|candidate| candidate.id)
                .collect()
        },
    )
}

fn row_projection(
    entries: &Entries,
    row: Row,
    stages: Option<&[Row]>,
    data: Option<&Data>,
) -> AchievementRowProjection {
    let completed = row.completed();
    let entry = row.entry(&entries.catalog);
    let (title, name, meta_line) = row_display(entries, row);
    let action = if completed {
        "取消完成"
    } else {
        "标记完成"
    };
    let badge_label = if completed {
        Some(row.record.map_or("已领取", Record::status_label).to_owned())
    } else {
        None
    };
    let stage_number = entry
        .and_then(|entry| entry.stage)
        .map(|stage| stage.number);
    let link = link_projection(data, row.id, "achievement-row-link-");
    let completion_details = row.record.and_then(Record::completion_details);
    let completion_time = row.record.and_then(Record::completion_time_label);
    let completion_source = if completed {
        Some(
            row.record
                .and_then(Record::completion_source_label)
                .unwrap_or("未知")
                .to_owned(),
        )
    } else {
        None
    };
    let progress_label = row
        .record
        .and_then(|record| (record.current() > 0).then(|| format!("进度 {}", record.current())));
    let missing_text = link.is_none().then(|| "暂无对应资料".to_owned());
    AchievementRowProjection {
        id: row.id,
        title,
        display_name: name.clone(),
        description: entry.map(|entry| entry.description.clone()),
        completed,
        badge_label,
        progress_label,
        meta_line,
        completion_details,
        completion_time,
        completion_source,
        stage_number,
        stage_badge: stage_number.map(|number| stage_badge(number).to_owned()),
        hidden: entry.is_some_and(|entry| entry.hidden),
        commission: entry.is_some_and(|entry| entry.commission),
        reward: entry.map(|entry| entry.reward),
        version: entry.map(|entry| entry.version.clone()),
        toggle_test_id: format!("achievement-row-toggle-{}", row.id),
        toggle_label: format!("{action}：{name}"),
        toggle_ids: toggle_ids(entries, row, stages),
        row_test_id: format!("achievement-row-{}", row.id),
        link,
        missing_text,
    }
}
fn collection_kind(name: &str) -> &'static str {
    if [
        "挑战者",
        "对决者",
        "秘境与深境螺旋",
        "幻想真境剧诗",
        "神射手",
        "元素专家",
        "七圣召唤",
        "千音雅集",
    ]
    .iter()
    .any(|keyword| name.contains(keyword))
    {
        "challenge"
    } else if [
        "蒙德",
        "璃月",
        "稻妻",
        "须弥",
        "枫丹",
        "纳塔",
        "挪德卡莱",
        "至冬",
        "雪山",
        "沉玉",
        "古海",
        "岩窟",
        "白昼",
        "佑灵",
        "圣山",
        "岩灰",
        "魔山",
        "无束",
        "浮涌",
        "洞天",
        "雾海纪行",
        "岩港往事",
    ]
    .iter()
    .any(|keyword| name.contains(keyword))
    {
        "region"
    } else {
        "other"
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one collection projection keeps all-category and outside-category cards together"
)]
fn collections_projection(
    entries: &Entries,
    filters: &Filters,
) -> AchievementCollectionsProjection {
    let mut quick = BTreeMap::<&'static str, usize>::new();
    let items = entries
        .catalog
        .categories
        .iter()
        .map(|category| {
            let category_key = Category::Catalog(category.id);
            let stats = entries.stats(category_key);
            let kind = collection_kind(&category.name);
            *quick.entry("all").or_default() += 1;
            if stats.completed < stats.total {
                *quick.entry("incomplete").or_default() += 1;
            }
            if kind != "other" {
                *quick.entry(kind).or_default() += 1;
            }
            AchievementCollectionItem {
                key: category.id.to_string(),
                id: Some(category.id),
                name: category.name.clone(),
                meta: collection_meta(entries, category_key),
                selected: filters.category == category_key,
                test_id: format!("achievement-collection-{}", category.id),
                completed: Some(stats.completed),
                total: Some(stats.total),
                percent: Some(stats.percentage()),
                earned_reward: Some(stats.earned_reward),
                total_reward: Some(stats.total_reward),
                remaining_reward: Some(stats.remaining_reward()),
                icon_name: Some(category.icon_name.clone()),
                reward: category
                    .reward
                    .as_ref()
                    .map(|reward| AchievementCollectionReward {
                        id: reward.id,
                        name: reward.name.clone(),
                        key: reward.key.clone(),
                        icon_name: reward.icon_name.clone(),
                    }),
                kind: Some(kind.to_owned()),
            }
        })
        .collect::<Vec<_>>();
    let outside = entries.stats(Category::Outside);
    let all_stats = entries.stats(Category::All);
    let all = AchievementCollectionItem {
        key: "all".to_owned(),
        id: None,
        name: "全部成就".to_owned(),
        meta: collection_meta(entries, Category::All),
        selected: filters.category == Category::All,
        test_id: "achievement-collection-all".to_owned(),
        completed: Some(all_stats.completed),
        total: Some(all_stats.total),
        percent: Some(all_stats.percentage()),
        earned_reward: Some(all_stats.earned_reward),
        total_reward: Some(all_stats.total_reward),
        remaining_reward: Some(all_stats.remaining_reward()),
        icon_name: None,
        reward: None,
        kind: None,
    };
    let outside = (outside.total > 0).then(|| AchievementCollectionItem {
        key: "outside".to_owned(),
        id: None,
        name: "目录外成就".to_owned(),
        meta: collection_meta(entries, Category::Outside),
        selected: filters.category == Category::Outside,
        test_id: "achievement-collection-outside".to_owned(),
        completed: Some(outside.completed),
        total: Some(outside.total),
        percent: Some(outside.percentage()),
        earned_reward: Some(outside.earned_reward),
        total_reward: Some(outside.total_reward),
        remaining_reward: Some(outside.remaining_reward()),
        icon_name: None,
        reward: None,
        kind: None,
    });
    AchievementCollectionsProjection {
        total: items.len(),
        all,
        items,
        outside,
        quick_groups: vec![
            AchievementQuickGroup {
                key: "all".to_owned(),
                count: quick.get("all").copied().unwrap_or(0),
            },
            AchievementQuickGroup {
                key: "incomplete".to_owned(),
                count: quick.get("incomplete").copied().unwrap_or(0),
            },
            AchievementQuickGroup {
                key: "region".to_owned(),
                count: quick.get("region").copied().unwrap_or(0),
            },
            AchievementQuickGroup {
                key: "challenge".to_owned(),
                count: quick.get("challenge").copied().unwrap_or(0),
            },
        ],
    }
}
fn group_projection(
    entries: &Entries,
    id: u32,
    matching: &[Row],
    data: Option<&Data>,
) -> AchievementGroupProjection {
    let all_rows = entries.groups.get(&id).map_or(&[][..], Vec::as_slice);
    let multi_stage = all_rows
        .first()
        .and_then(|row| row.entry(&entries.catalog))
        .and_then(|entry| entry.stage)
        .is_some();
    if !multi_stage {
        return AchievementGroupProjection {
            id,
            multi_stage: false,
            rows: matching
                .iter()
                .map(|&row| row_projection(entries, row, None, data))
                .collect::<Vec<_>>(),
            ..AchievementGroupProjection::default()
        };
    }
    let title = all_rows
        .first()
        .and_then(|row| row.entry(&entries.catalog))
        .map_or_else(|| "未识别的成就".to_owned(), |entry| entry.title.clone());
    let completed = all_rows.iter().filter(|row| row.completed()).count();
    let all_completed = completed == all_rows.len();
    let some_completed = completed > 0;
    let total_reward: u32 = all_rows
        .iter()
        .map(|row| row.reward(&entries.catalog))
        .sum();
    let hidden = all_rows.iter().any(|row| row.hidden(&entries.catalog));
    let commission = all_rows.iter().any(|row| row.commission(&entries.catalog));
    let toggle_label = if all_completed {
        format!("取消整组完成：{title}")
    } else {
        format!("标记整组完成：{title}")
    };
    let checked = if all_completed {
        "true"
    } else if some_completed {
        "mixed"
    } else {
        "false"
    };
    AchievementGroupProjection {
        id,
        multi_stage: true,
        title: Some(title.clone()),
        header_text: Some(format!(
            "{title} · 共 {total_reward} 原石 · 已完成 {completed}/{} 阶段",
            all_rows.len()
        )),
        completed: Some(completed),
        total: Some(all_rows.len()),
        total_reward: Some(total_reward),
        all_completed: Some(all_completed),
        hidden: Some(hidden),
        commission: Some(commission),
        checked: Some(checked.to_owned()),
        toggle_label: Some(toggle_label),
        toggle_test_id: Some(format!("achievement-group-toggle-{id}")),
        toggle_ids: Some(all_rows.iter().map(|row| row.id).collect::<Vec<_>>()),
        toggle_completed: Some(!all_completed),
        group_test_id: Some(format!("achievement-group-{id}")),
        rows: matching
            .iter()
            .map(|&row| row_projection(entries, row, Some(all_rows), data))
            .collect::<Vec<_>>(),
        stage_rows: Some(
            all_rows
                .iter()
                .map(|&row| row_projection(entries, row, Some(all_rows), data))
                .collect::<Vec<_>>(),
        ),
    }
}
fn catalog_projection(
    version: &str,
    total_achievements: usize,
    total_groups: usize,
    last_sync: Option<&str>,
) -> AchievementCatalogProjection {
    AchievementCatalogProjection {
        version: version.to_owned(),
        total_achievements,
        total_groups,
        last_sync: last_sync.map(str::to_owned),
    }
}
/// TSX-facing achievement catalog, toggle and UIAF bridge.
#[module]
pub struct AchievementsBridge;

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module contract methods receive typed request structures by value from TSX"
)]
impl AchievementsBridge {
    /// Projects the current achievement overview, filter counts, collection pages and list page.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one projection keeps catalog loading, filters, grouping, paging and UIAF metadata together"
    )]
    pub(crate) fn browse(request: AchievementBrowseRequest) -> AchievementBrowseResponse {
        let state = bridge();
        #[cfg(feature = "fixture")]
        state.observers.achievements_browse();
        let Ok(db) = state.db.clone() else {
            return AchievementBrowseResponse {
                error: Some("成就数据服务尚未就绪".to_owned()),
                ..AchievementBrowseResponse::default()
            };
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return AchievementBrowseResponse {
                    error: Some(format!("无法读取本机数据：{error}")),
                    ..AchievementBrowseResponse::default()
                };
            }
        };
        let Some(uid) = profile.active_uid.clone() else {
            return AchievementBrowseResponse {
                available: true,
                uid: None,
                ..AchievementBrowseResponse::default()
            };
        };
        let Some(encyclopedia) = state.encyclopedia.as_ref() else {
            return AchievementBrowseResponse {
                uid: Some(uid),
                warning: Some("游戏资料包暂不可用，无法读取成就数据".to_owned()),
                ..AchievementBrowseResponse::default()
            };
        };
        let data = match encyclopedia.data() {
            Ok(data) => data,
            Err(error) => {
                return AchievementBrowseResponse {
                    uid: Some(uid),
                    error: Some(format!("无法读取成就数据：{error}")),
                    ..AchievementBrowseResponse::default()
                };
            }
        };
        let catalog = match Catalog::from_encyclopedia(&data) {
            Ok(catalog) => Rc::new(catalog),
            Err(error) => {
                return AchievementBrowseResponse {
                    uid: Some(uid),
                    error: Some(format!("无法读取成就数据：{error}")),
                    ..AchievementBrowseResponse::default()
                };
            }
        };
        let records = match store::records(&db, &uid) {
            Ok(records) => records,
            Err(error) => {
                return AchievementBrowseResponse {
                    uid: Some(uid),
                    error: Some(error),
                    ..AchievementBrowseResponse::default()
                };
            }
        };
        let has_records = !records.is_empty();
        let last_sync = records
            .iter()
            .filter_map(|record| record.completion_time_label())
            .max()
            .map(|label| label.replace(" (UTC+8)", ""))
            .map(|label| {
                let mut chars = label.chars();
                let prefix: String = chars.by_ref().take(16).collect();
                prefix
            });
        let entries = Entries::new(catalog, records);
        let filters = parse_filters(&request.filters);
        let query_text = request.query.trim().to_owned();
        let search = SearchQuery {
            id: query_text.parse::<u32>().ok(),
            text: query_text.clone(),
        };
        let scope = Scope::build(&entries, &filters, &search);
        let category = filters.category;
        let overview_stats = entries.stats(category);
        let scope_stats = scope.stats;
        let shown_stats = scope.shown;
        let catalog_version = entries.catalog.version.clone();
        let requested_page = request.page;
        let page_size = request
            .page_size
            .unwrap_or(PAGE_SIZE)
            .clamp(1, MAX_PAGE_SIZE);
        let window = PageWindow::new(scope.groups.len(), page_size, requested_page);
        let page = window.index;
        let page_count = window.pages;
        let groups = scope
            .groups
            .get(window.start..window.end)
            .unwrap_or(&[])
            .iter()
            .map(|(id, matching)| group_projection(&entries, *id, matching, Some(data.as_ref())))
            .collect::<Vec<_>>();
        let has_groups = !scope.groups.is_empty();
        let page_status = has_groups.then(|| {
            format!(
                "已完成 {} 项 · 共 {} 项 · 第 {}/{} 页",
                shown_stats.completed,
                shown_stats.total,
                page + 1,
                page_count
            )
        });
        let incomplete = scope_stats.total.saturating_sub(scope_stats.completed);
        let all_completed = entries.all_completed(category);
        let target_completed = !all_completed;
        let batch_targets = entries.completion_targets(category, target_completed);
        let batch = (category != Category::Outside && !batch_targets.is_empty()).then(|| {
            let count = batch_targets.len();
            AchievementBatchProjection {
                label: if all_completed {
                    "取消全选本合辑".to_owned()
                } else {
                    "全选本合辑".to_owned()
                },
                name: category_name(&entries, category),
                completed: target_completed,
                targets: batch_targets,
                count,
                toggle_test_id: "achievement-batch-toggle".to_owned(),
            }
        });
        let versions = entries
            .catalog
            .versions
            .iter()
            .map(|version| AchievementVersionOption {
                value: version.clone(),
                label: format!("v{version}"),
            })
            .collect::<Vec<_>>();
        let hidden_percent = (overview_stats.hidden_completed * 100)
            .checked_div(overview_stats.hidden_total)
            .unwrap_or(0);
        let overview = AchievementOverviewProjection {
            category: match category {
                Category::All => "all".to_owned(),
                Category::Outside => "outside".to_owned(),
                Category::Catalog(id) => id.to_string(),
            },
            category_name: category_name(&entries, category),
            completed: overview_stats.completed,
            total: overview_stats.total,
            percent: overview_stats.percentage(),
            earned_reward: overview_stats.earned_reward,
            total_reward: overview_stats.total_reward,
            remaining_reward: overview_stats.remaining_reward(),
            pulls: overview_stats.remaining_reward() / PRIMOGEM_PER_PULL,
            hidden_completed: overview_stats.hidden_completed,
            hidden_total: overview_stats.hidden_total,
            hidden_percent,
            all_completed,
        };
        let filters_projection = AchievementFilterProjection {
            selected: if filters.completed.is_none() {
                "all".to_owned()
            } else if filters.completed == Some(true) {
                "complete".to_owned()
            } else {
                "incomplete".to_owned()
            },
            counts: AchievementFilterCounts {
                total: scope_stats.total,
                completed: scope_stats.completed,
                incomplete,
            },
            hidden_only: filters.hidden_only,
            commission_only: filters.commission_only,
            version: filters.version.clone(),
            version_label: version_label(filters.version.as_deref()),
            versions,
            sort: filters.sort.as_str().to_owned(),
        };
        let filtered = AchievementFilteredProjection {
            total: shown_stats.total,
            completed: shown_stats.completed,
            total_reward: shown_stats.total_reward,
            earned_reward: shown_stats.earned_reward,
            remaining_reward: shown_stats.remaining_reward(),
            pulls: shown_stats.remaining_reward() / PRIMOGEM_PER_PULL,
        };
        let page_projection = AchievementPageProjection {
            page,
            page_count,
            page_size,
            total_groups: scope.groups.len(),
            status: page_status,
            has_prev: page > 0,
            has_next: page + 1 < page_count,
            prev_test_id: "achievement-page-prev".to_owned(),
            next_test_id: "achievement-page-next".to_owned(),
            status_test_id: "achievement-page-status".to_owned(),
            has_groups,
        };
        let list_stats = AchievementListStats {
            completed: shown_stats.completed,
            total: shown_stats.total,
        };
        AchievementBrowseResponse {
            available: true,
            uid: Some(uid),
            error: None,
            warning: None,
            catalog: Some(catalog_projection(
                &catalog_version,
                entries.catalog.entries.len(),
                entries.catalog.categories.len(),
                last_sync.as_deref(),
            )),
            has_records,
            overview: Some(overview),
            filters: Some(filters_projection),
            filtered: Some(filtered),
            batch,
            page: Some(page_projection),
            groups,
            list_stats: Some(list_stats),
            collections: Some(collections_projection(&entries, &filters)),
            primogem: Some(AchievementPrimogemProjection {
                id: PRIMOGEM_MATERIAL_ID,
                icon_name: "UI_ItemIcon_201".to_owned(),
            }),
        }
    }

    /// Applies one manual or cascaded achievement completion change.
    #[must_use]
    pub(crate) fn toggle(
        request: AchievementToggleRequest,
        _cx: &mut ModuleCx,
    ) -> AchievementActionResponse {
        let state = bridge();
        let Ok(db) = state.db.clone() else {
            return AchievementActionResponse {
                ok: false,
                message: Some(danger_snapshot("成就数据服务尚未就绪")),
            };
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return AchievementActionResponse {
                    ok: false,
                    message: Some(danger_snapshot(format!("无法读取本机账号数据：{error}"))),
                };
            }
        };
        let Some(uid) = profile.active_uid else {
            return AchievementActionResponse {
                ok: false,
                message: Some(danger_snapshot("请先选择游戏 UID")),
            };
        };
        let reads = request
            .changes
            .iter()
            .map(|change| (change.id, change.completed))
            .collect::<Vec<_>>();
        if reads.is_empty() {
            return AchievementActionResponse {
                ok: false,
                message: Some(danger_snapshot("成就变更无效")),
            };
        }
        let result = match reads.as_slice() {
            [(id, completed)] => store::set_completion(&db, &uid, *id, *completed),
            _ => store::set_completions(&db, &uid, &reads),
        };
        match result {
            Ok(()) => {
                if let Some(revision) = state.revision {
                    revision.update(|revision| *revision += 1);
                }
                AchievementActionResponse {
                    ok: true,
                    message: None,
                }
            }
            Err(error) => AchievementActionResponse {
                ok: false,
                message: Some(danger_snapshot(format!("保存成就失败：{error}"))),
            },
        }
    }

    /// Shows the system file picker for a UIAF file.
    #[must_use]
    pub(crate) async fn pick_file() -> AchievementPickResponse {
        match crate::archive_json::pick_json_path("UIAF").await {
            Ok(Some(path)) => AchievementPickResponse {
                path: Some(path.to_string_lossy().into_owned()),
                error: None,
            },
            Ok(None) => AchievementPickResponse::default(),
            Err(error) => AchievementPickResponse {
                path: None,
                error: Some(error.clone()),
            },
        }
    }

    /// Reads one UIAF file into a pending import token.
    #[must_use]
    pub(crate) fn read_import(
        request: AchievementReadImportRequest,
    ) -> AchievementReadImportResponse {
        let state = bridge();
        *state.pending.borrow_mut() = None;
        let path = request.path.trim().trim_matches('"');
        if path.is_empty() {
            let notice = Notice::warning("请先选择 UIAF 文件");
            return AchievementReadImportResponse {
                ok: false,
                message: Some(notice.snapshot()),
                ..AchievementReadImportResponse::default()
            };
        }
        let archive = match Archive::read(Path::new(path)) {
            Ok(archive) => Rc::new(archive),
            Err(error) => {
                return AchievementReadImportResponse {
                    ok: false,
                    message: Some(danger_snapshot(error)),
                    ..AchievementReadImportResponse::default()
                };
            }
        };
        let token = state.next_token.get();
        state.next_token.set(token.saturating_add(1));
        let uid = archive.uid.clone();
        let uids = match state.db.as_ref() {
            Ok(db) => match db.load_profile() {
                Ok(profile) => profile.uids,
                Err(error) => {
                    return AchievementReadImportResponse {
                        ok: false,
                        message: Some(danger_snapshot(error)),
                        ..AchievementReadImportResponse::default()
                    };
                }
            },
            Err(error) => {
                return AchievementReadImportResponse {
                    ok: false,
                    message: Some(danger_snapshot(error)),
                    ..AchievementReadImportResponse::default()
                };
            }
        };
        let record_count = archive.records.len();
        let declared_missing = uid
            .as_deref()
            .is_some_and(|declared| !uids.iter().any(|candidate| candidate == declared));
        let auto_target = uid
            .as_deref()
            .filter(|declared| uids.iter().any(|candidate| candidate == *declared))
            .map(str::to_owned);
        *state.pending.borrow_mut() = Some(PendingUiaf { token, archive });
        AchievementReadImportResponse {
            ok: true,
            token: Some(token),
            uid,
            record_count: Some(record_count),
            uids: Some(uids),
            declared_missing: Some(declared_missing),
            auto_target,
            message: None,
        }
    }

    /// Computes one UIAF import diff preview without writing anything.
    #[must_use]
    pub(crate) fn preview_import(
        request: AchievementImportTargetRequest,
    ) -> AchievementPreviewImportResponse {
        let state = bridge();
        let Ok(db) = state.db.clone() else {
            return AchievementPreviewImportResponse {
                ok: false,
                message: Some(danger_snapshot("成就数据服务尚未就绪")),
                ..AchievementPreviewImportResponse::default()
            };
        };
        let pending = state.pending.borrow();
        let Some(pending) = pending
            .as_ref()
            .filter(|pending| pending.token == request.token)
        else {
            return AchievementPreviewImportResponse {
                ok: false,
                message: Some(danger_snapshot("UIAF 文件已变化，请重新选择")),
                ..AchievementPreviewImportResponse::default()
            };
        };
        match store::preview(&db, &request.uid, &pending.archive) {
            Ok(preview) => AchievementPreviewImportResponse {
                ok: true,
                uid: Some(request.uid),
                summary: Some(preview.summary()),
                overlap: Some(preview.overlap()),
                has_changes: Some(preview.has_changes()),
                added: Some(preview.additions()),
                updated: Some(preview.updates()),
                unchanged: Some(preview.unchanged()),
                duplicates: Some(preview.duplicates()),
                conflicts: Some(preview.conflicts()),
                message: None,
            },
            Err(error) => AchievementPreviewImportResponse {
                ok: false,
                message: Some(danger_snapshot(format!("导入失败：{error}"))),
                ..AchievementPreviewImportResponse::default()
            },
        }
    }

    /// Previews, backs up and imports the pending UIAF file into one UID space.
    #[must_use]
    pub(crate) fn commit_import(
        request: AchievementImportTargetRequest,
        _cx: &mut ModuleCx,
    ) -> AchievementCommitImportResponse {
        let state = bridge();
        let Ok(db) = state.db.clone() else {
            return AchievementCommitImportResponse {
                ok: false,
                message: Some(danger_snapshot("成就数据服务尚未就绪")),
                ..AchievementCommitImportResponse::default()
            };
        };
        let uid = (!request.uid.trim().is_empty()).then_some(request.uid);
        let pending = state.pending.borrow_mut().take();
        let Some(pending) = pending.filter(|pending| pending.token == request.token) else {
            return AchievementCommitImportResponse {
                ok: false,
                message: Some(danger_snapshot("UIAF 文件已变化，请重新选择")),
                ..AchievementCommitImportResponse::default()
            };
        };
        let Some(uid) = uid else {
            let notice = danger("导入失败：请选择导入目标 UID");
            return AchievementCommitImportResponse {
                ok: false,
                message: Some(notice.snapshot()),
                ..AchievementCommitImportResponse::default()
            };
        };
        let preview = match store::preview(&db, &uid, &pending.archive) {
            Ok(preview) => preview,
            Err(error) => {
                let notice = danger(format!("导入失败：{error}"));
                return AchievementCommitImportResponse {
                    ok: false,
                    message: Some(notice.snapshot()),
                    ..AchievementCommitImportResponse::default()
                };
            }
        };
        if !preview.has_changes() {
            let notice = Notice::info(format!(
                "已检查 UID {uid} 的成就进度：{}\n{}",
                preview.summary(),
                preview.overlap(),
            ));
            return AchievementCommitImportResponse {
                ok: true,
                changed: Some(false),
                backup_path: None,
                summary: Some(preview.summary()),
                overlap: Some(preview.overlap()),
                message: Some(notice.snapshot()),
            };
        }
        match store::import(&db, &preview) {
            Ok(backup) => {
                if let Some(revision) = state.revision {
                    revision.update(|revision| *revision += 1);
                }
                let notice = Notice::success(format!(
                    "已导入 UID {uid} 的成就进度。导入前备份：{}\n{}\n{}",
                    backup.display(),
                    preview.summary(),
                    preview.overlap(),
                ));
                AchievementCommitImportResponse {
                    ok: true,
                    changed: Some(true),
                    backup_path: Some(backup.display().to_string()),
                    summary: Some(preview.summary()),
                    overlap: Some(preview.overlap()),
                    message: Some(notice.snapshot()),
                }
            }
            Err(error) => {
                let notice = danger(format!("导入失败：{error}"));
                AchievementCommitImportResponse {
                    ok: false,
                    message: Some(notice.snapshot()),
                    ..AchievementCommitImportResponse::default()
                }
            }
        }
    }

    /// Clears a pending UIAF import after cancel.
    #[must_use]
    pub(crate) fn cancel_import() -> AchievementCancelImportResponse {
        bridge().pending.borrow_mut().take();
        AchievementCancelImportResponse { ok: true }
    }

    /// Exports the selected UID's achievement records as UIAF v1.1.
    #[must_use]
    pub(crate) fn export_uiaf(request: AchievementExportRequest) -> AchievementExportResponse {
        let state = bridge();
        let Ok(db) = state.db.clone() else {
            return AchievementExportResponse {
                ok: false,
                message: Some(danger_snapshot("成就数据服务尚未就绪")),
                ..AchievementExportResponse::default()
            };
        };
        let uid = (!request.uid.trim().is_empty())
            .then_some(request.uid)
            .or_else(|| {
                state
                    .db
                    .as_ref()
                    .ok()
                    .and_then(|db| db.load_profile().ok())
                    .and_then(|profile| profile.active_uid)
            });
        let Some(uid) = uid else {
            let notice = danger("请先选择游戏 UID");
            return AchievementExportResponse {
                ok: false,
                message: Some(notice.snapshot()),
                ..AchievementExportResponse::default()
            };
        };
        let folder = db.app_data().bucket_dir(ArchiveBucket::AchievementExports);
        match store::export(&db, &uid, &folder) {
            Ok(path) => {
                let notice =
                    Notice::success(format!("UID {uid} 的 UIAF 已导出：{}", path.display()));
                AchievementExportResponse {
                    ok: true,
                    path: Some(path.display().to_string()),
                    message: Some(notice.snapshot()),
                }
            }
            Err(error) => {
                let notice = danger(format!("导出失败：{error}"));
                AchievementExportResponse {
                    ok: false,
                    message: Some(notice.snapshot()),
                    ..AchievementExportResponse::default()
                }
            }
        }
    }

    /// Opens the UIAF standard page in the default browser.
    #[must_use]
    pub(crate) async fn open_spec() -> AchievementActionResponse {
        let opened = nsh_core::element::open_url("https://uigf.org/zh/standards/uiaf.html").await;
        if opened {
            AchievementActionResponse {
                ok: true,
                message: None,
            }
        } else {
            let notice = Notice::warning("无法打开浏览器，请检查默认浏览器设置后重试。");
            AchievementActionResponse {
                ok: false,
                message: Some(notice.snapshot()),
            }
        }
    }
}
#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "bridge projection tests fail fast with their fixture context"
)]
mod tests {
    use super::*;
    use crate::encyclopedia::Encyclopedia;
    use genshin_go_core::local_db::TempDb;
    use nsh_core::prelude::signal;
    use serde_json::{Value, json};

    const UID: &str = "123450329";

    fn fixture_entries() -> Entries {
        let bytes = crate::encyclopedia::bundled_bytes().expect("bundled pack bytes");
        let data = Data::parse(&bytes).expect("bundled pack parses");
        let catalog = Rc::new(Catalog::from_encyclopedia(&data).expect("catalog builds"));
        Entries::new(catalog, Vec::new())
    }

    fn bundled_json() -> Value {
        serde_json::from_slice(&crate::encyclopedia::bundled_bytes().expect("bundled pack bytes"))
            .expect("bundled pack is JSON")
    }

    fn resign(mut value: Value) -> Vec<u8> {
        use sha2::{Digest, Sha256};

        let object = value.as_object_mut().expect("pack is an object");
        object.remove("checksum");
        let payload = serde_json::to_vec(&value).expect("serializes pack");
        let checksum = crate::hex::encode_lower(&Sha256::digest(&payload));
        let mut signed = payload;
        signed.pop();
        signed.extend_from_slice(format!(",\"checksum\":\"{checksum}\"}}").as_bytes());
        signed
    }

    fn with_browse_bridge<T>(
        temp: &TempDb,
        test: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let encyclopedia = Encyclopedia::open(temp.app_data())?;
        let database = (*temp).clone();
        let (owner, result) = nsh_core::element::create_root(|| {
            install(BridgeServices {
                db: Ok(database),
                revision: signal(0),
                encyclopedia: Some(encyclopedia),
                #[cfg(feature = "fixture")]
                observers: crate::bridge_observers::BridgeObservers::default(),
            });
            let result = test();
            BRIDGE.with(|slot| *slot.borrow_mut() = None);
            result
        });
        owner.dispose();
        result
    }

    fn to_value<T: nsh_core::element::JsValue>(value: &T) -> Value {
        nsh_core::element::to_json(value).expect("typed json")
    }

    fn parse_filters_value(value: &Value) -> Filters {
        let parsed: AchievementBrowseFilters =
            nsh_core::element::from_json(value).expect("filters request");
        parse_filters(&parsed)
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "test helper parses a JSON request mirror"
    )]
    fn browse_value(request: Value) -> Value {
        let parsed: AchievementBrowseRequest =
            nsh_core::element::from_json(&request).expect("browse request");
        to_value(&AchievementsBridge::browse(parsed))
    }

    fn browse(filters: &Value, query: &str, page: u64) -> Value {
        browse_value(json!({
            "filters": filters,
            "query": query,
            "page": page,
            "pageSize": 60,
        }))
    }

    fn browse_row_ids(response: &Value) -> Vec<u32> {
        response["groups"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|group| group["rows"].as_array().into_iter().flatten())
            .filter_map(|row| row["id"].as_u64())
            .filter_map(|id| u32::try_from(id).ok())
            .collect()
    }

    fn browse_all_row_ids(filters: &Value, query: &str) -> Vec<u32> {
        let first = browse(filters, query, 0);
        let pages = first["page"]["pageCount"].as_u64().unwrap_or(0);
        let mut ids = browse_row_ids(&first);
        for page in 1..pages {
            ids.extend(browse_row_ids(&browse(filters, query, page)));
        }
        ids
    }

    #[test]
    fn catalog_marks_explicit_commission_ids_without_description_heuristics() {
        let entries = fixture_entries();
        let catalog = &entries.catalog;
        let commission: BTreeSet<u32> = catalog
            .entries
            .iter()
            .filter(|entry| entry.commission)
            .map(|entry| entry.id)
            .collect();
        assert_eq!(commission.len(), 81);
        for id in [
            8_400, 8_450, 8_454, 8_484, 8_501, 8_507, 8_508, 8_584, 8_585, 80_126, 80_141, 80_159,
            81_213, 84_000, 84_015, 84_053,
        ] {
            // Determine expected membership from the maintained structured ID list.
            let expected = (84_501..=84_584).contains(&id) || id == 84_054;
            let entry = catalog.entries.iter().find(|entry| entry.id == id);
            if let Some(entry) = entry {
                assert_eq!(entry.commission, expected, "{id}");
            }
        }
        assert!(commission.contains(&84_054), "84054 安娜冒险记");
        assert!(commission.contains(&84_501));
        assert!(commission.contains(&84_584));
        assert!(!commission.contains(&80_126), "description false positive");
        assert!(!commission.contains(&80_141), "description false positive");
        assert!(!commission.contains(&80_159), "description false positive");
        assert!(!commission.contains(&81_213), "description false positive");
        assert!(!commission.contains(&84_015), "description false positive");
        assert!(!commission.contains(&84_053));
        assert!(!commission.contains(&84_055));
        assert!(!commission.contains(&84_585));
    }

    #[test]
    fn commission_and_hidden_filters_stack_and_expose_structured_rows() {
        let entries = fixture_entries();
        let catalog = &entries.catalog;
        let commission_entries: Vec<&CatalogEntry> = catalog
            .entries
            .iter()
            .filter(|entry| entry.commission)
            .collect();
        let group_counts =
            commission_entries
                .iter()
                .fold(BTreeMap::<u32, usize>::new(), |mut counts, entry| {
                    *counts.entry(entry.category).or_default() += 1;
                    counts
                });
        assert_eq!(
            group_counts.get(&0),
            Some(&74),
            "73 main-range 天地万象 commissions plus 84054"
        );
        assert_eq!(group_counts.get(&10), Some(&2));
        assert_eq!(group_counts.get(&11), Some(&2));
        assert_eq!(group_counts.get(&12), Some(&3));
        assert_eq!(group_counts.values().sum::<usize>(), 81);

        let filters = parse_filters_value(&json!({
            "category": "all",
            "commissionOnly": true,
            "hiddenOnly": false,
            "sort": "catalog"
        }));
        assert_eq!(filters.sort, Sort::Catalog);
        assert!(filters.commission_only);
        let search = SearchQuery {
            id: None,
            text: String::new(),
        };
        let commission_scope = Scope::build(&entries, &filters, &search);
        assert_eq!(commission_scope.stats.total, 81);
        assert_eq!(commission_scope.shown.total, 81);
        assert_eq!(group_counts.len(), 4);

        let hidden_filters = parse_filters_value(&json!({
            "commissionOnly": true,
            "hiddenOnly": true
        }));
        let hidden_scope = Scope::build(&entries, &hidden_filters, &search);
        let expected_hidden = commission_entries
            .iter()
            .filter(|entry| entry.hidden)
            .count();
        assert_eq!(hidden_scope.stats.total, expected_hidden);
        assert!(hidden_scope.stats.total > 0);
        assert!(hidden_scope.stats.total < 81);
        for (_, rows) in &hidden_scope.groups {
            for &row in rows {
                assert!(row.commission(catalog));
                assert!(row.hidden(catalog));
            }
        }

        let row = Row {
            entry: catalog.entries.iter().position(|entry| entry.id == 84_054),
            id: 84_054,
            record: None,
        };
        let json = to_value(&row_projection(&entries, row, None, None));
        assert_eq!(json["commission"], true);
        assert_eq!(json["hidden"], true);
        assert_eq!(json["version"], "2.4");
        assert!(json.get("progressLabel").is_some_and(Value::is_null));
        let false_positive = Row {
            entry: catalog.entries.iter().position(|entry| entry.id == 80_126),
            id: 80_126,
            record: None,
        };
        assert!(!false_positive.matches_filters(catalog, &filters));
        assert_eq!(
            to_value(&row_projection(&entries, false_positive, None, None))["commission"],
            false
        );
    }

    #[test]
    fn collections_expose_all_75_icons_rewards_and_no_paging() {
        let entries = fixture_entries();
        let filters = parse_filters_value(&json!({ "category": "all" }));
        let collections = to_value(&collections_projection(&entries, &filters));
        assert!(collections.get("page").is_none());
        assert!(collections.get("pageCount").is_none());
        assert_eq!(collections["total"], 75);
        let items = collections["items"].as_array().expect("items");
        assert_eq!(items.len(), 75);
        assert!(items.iter().all(|item| {
            item["iconName"]
                .as_str()
                .is_some_and(|name| name.starts_with("UI_AchievementIcon_"))
        }));
        let first = items
            .iter()
            .find(|item| item["id"] == 1)
            .expect("collection 1");
        assert_eq!(first["iconName"], "UI_AchievementIcon_A001");
        assert_eq!(first["reward"]["name"], "成就·游遍");
        assert_eq!(first["reward"]["key"], "AchievementExplorer");
        assert_eq!(first["reward"]["iconName"], "UI_NameCardIcon_Csxy1");
        assert_eq!(first["meta"], "已完成 0/6 · 原石 0/30");
        let rewarded = items
            .iter()
            .filter(|item| !item["reward"].is_null())
            .count();
        assert_eq!(rewarded, 73);
        let quick = collections["quickGroups"].as_array().expect("quick groups");
        assert_eq!(quick.len(), 4);
        assert_eq!(quick[0]["key"], "all");
        assert_eq!(quick[0]["count"], 75);
        assert_eq!(quick[1]["count"], 75);
        assert!(quick[2]["count"].as_u64().expect("region count") > 0);
        assert!(quick[3]["count"].as_u64().expect("challenge count") > 0);
    }

    #[test]
    fn group_stage_rows_stay_complete_for_drawer_stage_linkage() {
        let entries = fixture_entries();
        let catalog = &entries.catalog;
        let group_id = catalog
            .entries
            .iter()
            .find(|entry| entry.stage.is_some_and(|stage| stage.number == 1))
            .and_then(|entry| entry.stage)
            .map(|stage| stage.first_id)
            .expect("multi-stage fixture");
        let id = catalog
            .entries
            .iter()
            .find(|entry| entry.stage.is_some_and(|stage| stage.first_id == group_id))
            .map(|entry| entry.id)
            .expect("stage id");
        let rows = entries.groups.get(&group_id).expect("group rows");
        let matching = vec![rows[0]];
        let group = to_value(&group_projection(&entries, group_id, &matching, None));
        assert_eq!(group["multiStage"], true);
        assert_eq!(group["rows"].as_array().expect("matching rows").len(), 1);
        let stage_rows = group["stageRows"].as_array().expect("stage rows");
        assert_eq!(stage_rows.len(), rows.len());
        assert!(stage_rows.iter().any(|row| row["id"] == id));
        assert!(stage_rows.iter().all(|row| row.get("commission").is_some()));
    }

    #[test]
    fn sorting_reorders_groups_by_reward_and_version() {
        let entries = fixture_entries();
        let search = SearchQuery {
            id: None,
            text: String::new(),
        };
        let reward_filters = parse_filters_value(&json!({
            "category": "all",
            "sort": "rewardDesc"
        }));
        let reward_scope = Scope::build(&entries, &reward_filters, &search);
        let rewards: Vec<u32> = reward_scope
            .groups
            .iter()
            .map(|(_, rows)| rows.iter().map(|row| row.reward(&entries.catalog)).sum())
            .collect();
        assert!(rewards.windows(2).all(|pair| pair[0] >= pair[1]));

        let version_filters = parse_filters_value(&json!({
            "category": "all",
            "sort": "versionDesc"
        }));
        let version_scope = Scope::build(&entries, &version_filters, &search);
        let versions: Vec<String> = version_scope
            .groups
            .iter()
            .map(|(_, rows)| {
                rows.iter()
                    .filter_map(|row| {
                        row.entry(&entries.catalog)
                            .map(|entry| entry.version.clone())
                    })
                    .max_by(|a, b| compare_versions(a, b))
                    .unwrap_or_default()
            })
            .collect();
        assert!(
            versions
                .windows(2)
                .all(|pair| compare_versions(&pair[0], &pair[1]) != std::cmp::Ordering::Less),
            "versions should be descending"
        );
    }

    #[test]
    fn commission_browse_pages_return_81_expected_rows_and_exclude_false_positives()
    -> Result<(), String> {
        let temp = TempDb::with_uids("genshin-go-achievements-commission-pages", &[UID])?;
        with_browse_bridge(&temp, || {
            let filters = json!({
                "category": "all",
                "commissionOnly": true,
                "hiddenOnly": false,
                "sort": "catalog"
            });
            let first = browse_value(json!({
                "filters": filters,
                "page": 0,
                "pageSize": 30
            }));
            assert_eq!(first["available"], true);
            assert_eq!(first["filters"]["commissionOnly"], true);
            assert_eq!(first["filtered"]["total"], 81);
            assert_eq!(first["filters"]["counts"]["total"], 81);
            assert_eq!(first["listStats"]["total"], 81);
            assert_eq!(first["page"]["totalGroups"], 81);
            assert_eq!(first["page"]["pageCount"], 3);
            assert_eq!(first["groups"].as_array().map(Vec::len), Some(30));

            let mut ids = Vec::new();
            for page in 0..3_u64 {
                let response = browse_value(json!({
                    "filters": filters,
                    "page": page,
                    "pageSize": 30
                }));
                let groups = response["groups"].as_array().expect("page groups");
                assert_eq!(groups.len(), if page < 2 { 30 } else { 21 });
                for group in groups {
                    for row in group["rows"].as_array().expect("group rows") {
                        assert_eq!(row["commission"], true);
                    }
                }
                ids.extend(browse_row_ids(&response));
            }
            assert_eq!(ids.len(), 81);
            assert_eq!(ids.iter().copied().collect::<BTreeSet<_>>().len(), 81);
            for id in [84_054, 84_501, 84_584] {
                assert!(ids.contains(&id), "missing commission achievement {id}");
            }
            for id in [
                80_126, 80_141, 80_159, 81_213, 84_015, 84_053, 84_055, 84_585,
            ] {
                assert!(
                    !ids.contains(&id),
                    "false positive {id} leaked into commission rows"
                );
            }
            Ok(())
        })
    }

    #[test]
    fn commission_browse_stacks_status_version_hidden_and_search() -> Result<(), String> {
        let temp = TempDb::with_uids("genshin-go-achievements-commission-stack", &[UID])?;
        store::set_completion(&temp, UID, 84_503, true)?;
        with_browse_bridge(&temp, || {
            let completed = browse(&json!({ "commissionOnly": true, "completed": true }), "", 0);
            assert_eq!(completed["filtered"]["total"], 1);
            assert_eq!(browse_row_ids(&completed), vec![84_503]);

            let incomplete = browse(
                &json!({ "commissionOnly": true, "completed": false }),
                "",
                0,
            );
            assert_eq!(incomplete["filtered"]["total"], 80);
            let incomplete_ids =
                browse_all_row_ids(&json!({ "commissionOnly": true, "completed": false }), "");
            assert_eq!(incomplete_ids.len(), 80);
            assert!(!incomplete_ids.contains(&84_503));

            let hidden_filters = json!({ "commissionOnly": true, "hiddenOnly": true });
            let hidden = browse(&hidden_filters, "", 0);
            assert_eq!(hidden["filtered"]["total"], 69);
            assert!(
                hidden["groups"]
                    .as_array()
                    .expect("hidden groups")
                    .iter()
                    .flat_map(|group| group["rows"].as_array().into_iter().flatten())
                    .all(|row| row["commission"] == true && row["hidden"] == true)
            );
            let hidden_ids = browse_all_row_ids(&hidden_filters, "");
            assert_eq!(hidden_ids.len(), 69);
            assert!(hidden_ids.contains(&84_054));
            assert!(hidden_ids.contains(&84_584));
            assert!(!hidden_ids.contains(&84_501));

            let version = browse(&json!({ "commissionOnly": true, "version": "1.0" }), "", 0);
            assert_eq!(version["filtered"]["total"], 24);
            assert!(
                version["groups"]
                    .as_array()
                    .expect("version groups")
                    .iter()
                    .flat_map(|group| group["rows"].as_array().into_iter().flatten())
                    .all(|row| row["version"] == "1.0")
            );
            let version_ids =
                browse_all_row_ids(&json!({ "commissionOnly": true, "version": "1.0" }), "");
            assert_eq!(version_ids.len(), 24);
            assert!(version_ids.contains(&84_503));
            assert!(!version_ids.contains(&84_054));

            let searched = browse(&json!({ "commissionOnly": true }), "委托", 0);
            assert_eq!(searched["filtered"]["total"], 1);
            assert_eq!(browse_row_ids(&searched), vec![84_503]);

            let by_id = browse(&json!({ "commissionOnly": true }), "84054", 0);
            assert_eq!(by_id["filtered"]["total"], 1);
            assert_eq!(browse_row_ids(&by_id), vec![84_054]);

            let false_positive = browse(&json!({ "commissionOnly": true }), "80126", 0);
            assert_eq!(false_positive["filtered"]["total"], 0);
            assert_eq!(false_positive["page"]["hasGroups"], false);
            assert_eq!(browse_row_ids(&false_positive), Vec::<u32>::new());

            let combined = browse(
                &json!({
                    "commissionOnly": true,
                    "completed": true,
                    "version": "1.0"
                }),
                "追求极致",
                0,
            );
            assert_eq!(combined["filtered"]["total"], 1);
            assert_eq!(browse_row_ids(&combined), vec![84_503]);
            Ok(())
        })
    }

    #[test]
    fn missing_or_all_false_commission_metadata_fails_explicitly() {
        let mut missing = bundled_json();
        let achievements = missing["achievements"]
            .as_array_mut()
            .expect("achievements array");
        let commission = achievements
            .iter_mut()
            .find(|entry| entry["id"] == 84_054)
            .and_then(Value::as_object_mut)
            .expect("achievement 84054");
        assert_eq!(commission.remove("commission"), Some(Value::Bool(true)));
        let error = Data::parse(&resign(missing))
            .err()
            .expect("missing commission field must be rejected");
        assert!(
            !error.is_empty(),
            "missing commission error should be explicit"
        );

        let mut all_false = bundled_json();
        let mut flipped = 0_usize;
        for achievement in all_false["achievements"]
            .as_array_mut()
            .expect("achievements array")
        {
            let object = achievement.as_object_mut().expect("achievement object");
            if object.get("commission") == Some(&Value::Bool(true)) {
                flipped += 1;
            }
            object.insert("commission".into(), Value::Bool(false));
        }
        assert_eq!(flipped, 81);
        let data = Data::parse(&resign(all_false))
            .expect("field is present, so typed parsing still succeeds");
        let error = Catalog::from_encyclopedia(&data)
            .err()
            .expect("all-false catalog must fail capability check");
        assert!(error.contains("委托标记"), "{error}");
        assert!(error.contains("commission"), "{error}");
    }
}
