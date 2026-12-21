//! Strongly typed projection bridge for the TSX achievement management page.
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
    error_text::{Notice, danger},
    local_db::{ArchiveBucket, LocalDb},
};
use genshin_go_ui::tokens::Tone;
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    path::Path,
    rc::Rc,
};

const PAGE_SIZE: usize = 30;
const MAX_PAGE_SIZE: usize = 60;
const COLLECTION_PAGE_SIZE: usize = 20;

/// Runtime services shared by the TSX achievements page and the Rust bridge.
#[derive(Clone)]
pub(crate) struct BridgeServices {
    pub(crate) db: Result<LocalDb, String>,
    pub(crate) revision: Signal<u64>,
    pub(crate) encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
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
        })
}

fn notice_json(notice: &Notice) -> Value {
    let tone = match notice.tone() {
        Tone::Neutral => "neutral",
        Tone::Accent => "accent",
        Tone::Warning => "warning",
        Tone::Danger => "danger",
    };
    json!({ "tone": tone, "message": notice.message() })
}

fn danger_json(message: impl AsRef<str>) -> Value {
    let notice = danger(message);
    notice_json(&notice)
}

#[derive(Clone)]
struct Catalog {
    version: String,
    categories: Vec<CatalogCategory>,
    entries: Vec<CatalogEntry>,
    versions: BTreeSet<String>,
}

#[derive(Clone)]
struct CatalogCategory {
    id: u32,
    name: String,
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
    stage: Option<Stage>,
}

#[derive(Clone, Copy)]
struct Stage {
    first_id: u32,
    number: u32,
    target: u32,
}

impl Catalog {
    fn from_encyclopedia(data: &Data) -> Result<Self, String> {
        let catalog = data.catalog();
        let mut groups = BTreeMap::<u32, usize>::new();
        for achievement in &catalog.achievements {
            *groups.entry(achievement.stage.first_id).or_default() += 1;
        }
        let mut categories = catalog
            .achievement_groups
            .iter()
            .map(|group| {
                Ok((
                    u64::from(group.sort_order),
                    CatalogCategory {
                        id: group.id.get(),
                        name: group.name.clone(),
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

#[derive(Clone, Default, PartialEq, Eq)]
struct Filters {
    category: Category,
    version: Option<String>,
    completed: Option<bool>,
    hidden_only: bool,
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
}

struct Entries {
    catalog: Rc<Catalog>,
    groups: BTreeMap<u32, Vec<Row>>,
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
        for (&id, rows) in &entries.groups {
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
                groups.push((id, matching));
            }
        }
        Self {
            stats,
            shown,
            groups,
        }
    }
}

fn parse_filters(value: Option<&Value>) -> Filters {
    let mut filters = Filters::default();
    let Some(object) = value.and_then(Value::as_object) else {
        return filters;
    };
    filters.category = match object.get("category") {
        Some(Value::String(text)) if text == "outside" => Category::Outside,
        Some(Value::String(text)) => text.parse::<u32>().map_or(Category::All, Category::Catalog),
        Some(Value::Number(number)) => number
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .map_or(Category::All, Category::Catalog),
        _ => Category::All,
    };
    filters.version = object
        .get("version")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    filters.completed = object.get("completed").and_then(Value::as_bool);
    filters.hidden_only = object
        .get("hiddenOnly")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    filters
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

fn collection_label(entries: &Entries, category: Category) -> String {
    let stats = entries.stats(category);
    format!(
        "{} · 已完成 {}/{} · 原石 {}/{}",
        category_name(entries, category),
        stats.completed,
        stats.total,
        stats.earned_reward,
        stats.total_reward,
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

fn link_json(data: Option<&Data>, id: u32, prefix: &str) -> Option<Value> {
    let data = data?;
    let entry = data.by_internal_id(EncyclopediaCategory::Achievements, i64::from(id))?;
    let slug = data.slug(entry);
    let name = data.name(entry).to_owned();
    Some(json!({
        "category": "achievements",
        "slug": slug,
        "name": name,
        "trailName": name,
        "testId": format!("{prefix}{id}"),
    }))
}

fn row_display(
    entries: &Entries,
    row: Row,
    show_version: bool,
) -> (String, String, Option<String>) {
    match row.entry(&entries.catalog) {
        Some(entry) => {
            let title = entry.title.clone();
            let name = entry.stage.map_or_else(
                || title.clone(),
                |stage| format!("{title} · 第 {} 阶段", stage.number),
            );
            let mut parts = Vec::new();
            if let Some(stage) = entry.stage {
                parts.push(format!("第 {} 阶段 · 目标 {}", stage.number, stage.target));
            }
            if show_version {
                parts.push(format!("v{}", entry.version));
            }
            if let Some(record) = row.record {
                parts.push(record.progress_label());
            }
            let meta_line = (!parts.is_empty()).then(|| parts.join(" · "));
            (title, name, meta_line)
        }
        None => (
            "未识别的成就".to_owned(),
            "未识别的成就".to_owned(),
            row.record.map(Record::progress_label),
        ),
    }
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

fn row_json(
    entries: &Entries,
    row: Row,
    stages: Option<&[Row]>,
    show_version: bool,
    data: Option<&Data>,
) -> Value {
    let completed = row.completed();
    let entry = row.entry(&entries.catalog);
    let (title, name, meta_line) = row_display(entries, row, show_version);
    let action = if completed {
        "取消完成"
    } else {
        "标记完成"
    };
    let badge_label = if completed {
        Some(row.record.map_or("已领取", Record::status_label))
    } else {
        None
    };
    let stage_number = entry
        .and_then(|entry| entry.stage)
        .map(|stage| stage.number);
    let link = link_json(data, row.id, "achievement-row-link-");
    json!({
        "id": row.id,
        "title": title,
        "displayName": name,
        "description": entry.map(|entry| entry.description.clone()),
        "completed": completed,
        "badgeLabel": badge_label,
        "progressLabel": row.record.map(Record::progress_label),
        "metaLine": meta_line,
        "completionDetails": row.record.and_then(Record::completion_details),
        "stageNumber": stage_number,
        "stageBadge": stage_number.map(stage_badge),
        "hidden": entry.is_some_and(|entry| entry.hidden),
        "reward": entry.map(|entry| entry.reward),
        "version": entry.map(|entry| entry.version.clone()),
        "toggleTestId": format!("achievement-row-toggle-{}", row.id),
        "toggleLabel": format!("{action}：{name}"),
        "toggleIds": toggle_ids(entries, row, stages),
        "rowTestId": format!("achievement-row-{}", row.id),
        "link": link,
        "missingText": link.is_none().then_some("暂无对应资料"),
    })
}

fn collections_json(entries: &Entries, filters: &Filters, page: usize, prefix: &str) -> Value {
    let listed = entries
        .catalog
        .categories
        .iter()
        .map(|category| (Category::Catalog(category.id), category.id))
        .collect::<Vec<_>>();
    let page_count = listed.len().div_ceil(COLLECTION_PAGE_SIZE).max(1);
    let page = page.min(page_count - 1);
    let start = page * COLLECTION_PAGE_SIZE;
    let end = (start + COLLECTION_PAGE_SIZE).min(listed.len());
    let items = listed
        .get(start..end)
        .unwrap_or(&[])
        .iter()
        .map(|&(category, id)| {
            json!({
                "key": id.to_string(),
                "id": id,
                "name": category_name(entries, category),
                "label": collection_label(entries, category),
                "selected": filters.category == category,
                "testId": format!("achievement-collection-{id}"),
            })
        })
        .collect::<Vec<_>>();
    let outside = entries.stats(Category::Outside);
    json!({
        "page": page,
        "pageCount": page_count,
        "pageSize": COLLECTION_PAGE_SIZE,
        "total": listed.len(),
        "status": format!("第 {} / {} 页", page + 1, page_count),
        "statusTestId": format!("{prefix}-page-status"),
        "prevTestId": format!("{prefix}-prev"),
        "nextTestId": format!("{prefix}-next"),
        "all": {
            "key": "all",
            "name": "全部成就",
            "label": collection_label(entries, Category::All),
            "selected": filters.category == Category::All,
            "testId": "achievement-collection-all",
        },
        "items": items,
        "outside": (outside.total > 0).then(|| json!({
            "key": "outside",
            "name": "目录外成就",
            "label": collection_label(entries, Category::Outside),
            "selected": filters.category == Category::Outside,
            "testId": "achievement-collection-outside",
        })),
    })
}

fn group_json(
    entries: &Entries,
    id: u32,
    matching: &[Row],
    show_version: bool,
    data: Option<&Data>,
) -> Value {
    let all_rows = entries.groups.get(&id).map_or(&[][..], Vec::as_slice);
    let multi_stage = all_rows
        .first()
        .and_then(|row| row.entry(&entries.catalog))
        .and_then(|entry| entry.stage)
        .is_some();
    if !multi_stage {
        return json!({
            "id": id,
            "multiStage": false,
            "rows": matching
                .iter()
                .map(|&row| row_json(entries, row, None, show_version, data))
                .collect::<Vec<_>>(),
        });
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
    json!({
        "id": id,
        "multiStage": true,
        "title": title,
        "headerText": format!(
            "{title} · 共 {total_reward} 原石 · 已完成 {completed}/{} 阶段",
            all_rows.len()
        ),
        "completed": completed,
        "total": all_rows.len(),
        "totalReward": total_reward,
        "allCompleted": all_completed,
        "hidden": hidden,
        "checked": checked,
        "toggleLabel": toggle_label,
        "toggleTestId": format!("achievement-group-toggle-{id}"),
        "toggleIds": all_rows.iter().map(|row| row.id).collect::<Vec<_>>(),
        "toggleCompleted": !all_completed,
        "groupTestId": format!("achievement-group-{id}"),
        "rows": matching
            .iter()
            .map(|&row| row_json(entries, row, Some(all_rows), show_version, data))
            .collect::<Vec<_>>(),
    })
}

fn page_window(total: usize, per_page: usize, page: usize) -> (usize, usize) {
    let pages = total.div_ceil(per_page).max(1);
    let page = page.min(pages - 1);
    (page, pages)
}

fn heading_json(uid: &str, version: &str) -> Value {
    json!({
        "uid": uid,
        "title": format!("UID {uid} 的成就合辑"),
        "catalogText": format!("成就目录 · 原神 {version}"),
    })
}

/// TSX-facing achievement catalog, toggle and UIAF bridge.
#[module]
pub struct AchievementsBridge;

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module functions take JsValue arguments by value"
)]
impl AchievementsBridge {
    /// Projects the current achievement overview, filter counts, collection pages and list page.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one projection keeps catalog loading, filters, grouping, paging and UIAF metadata together"
    )]
    pub fn browse(request: Value) -> Value {
        let state = bridge();
        let Ok(db) = state.db.clone() else {
            return json!({ "available": false, "error": "成就数据服务尚未就绪" });
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return json!({
                    "available": false,
                    "error": format!("无法读取本机数据：{error}"),
                });
            }
        };
        let Some(uid) = profile.active_uid.clone() else {
            return json!({ "available": true, "uid": Value::Null });
        };
        let Some(encyclopedia) = state.encyclopedia.as_ref() else {
            return json!({
                "available": false,
                "uid": uid,
                "warning": "游戏资料包暂不可用，无法读取成就数据",
            });
        };
        let data = match encyclopedia.data() {
            Ok(data) => data,
            Err(error) => {
                return json!({
                    "available": false,
                    "uid": uid,
                    "error": format!("无法读取成就数据：{error}"),
                });
            }
        };
        let catalog = match Catalog::from_encyclopedia(&data) {
            Ok(catalog) => Rc::new(catalog),
            Err(error) => {
                return json!({
                    "available": false,
                    "uid": uid,
                    "error": format!("无法读取成就数据：{error}"),
                });
            }
        };
        let records = match store::records(&db, &uid) {
            Ok(records) => records,
            Err(error) => {
                return json!({
                    "available": false,
                    "uid": uid,
                    "error": error,
                });
            }
        };
        let has_records = !records.is_empty();
        let entries = Entries::new(catalog, records);
        let filters = parse_filters(request.get("filters"));
        let query_text = request
            .get("query")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned();
        let search = SearchQuery {
            id: query_text.parse::<u32>().ok(),
            text: query_text.clone(),
        };
        let scope = Scope::build(&entries, &filters, &search);
        let category = filters.category;
        let overview_stats = entries.stats(category);
        let scope_stats = scope.stats;
        let shown_stats = scope.shown;
        let show_version = filters.version.is_some();
        let catalog_version = entries.catalog.version.clone();
        let requested_page = request
            .get("page")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(0);
        let page_size = request
            .get("pageSize")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(PAGE_SIZE)
            .clamp(1, MAX_PAGE_SIZE);
        let (page, page_count) = page_window(scope.groups.len(), page_size, requested_page);
        let start = page * page_size;
        let end = (start + page_size).min(scope.groups.len());
        let groups = scope
            .groups
            .get(start..end)
            .unwrap_or(&[])
            .iter()
            .map(|(id, matching)| {
                group_json(&entries, *id, matching, show_version, Some(data.as_ref()))
            })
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
            json!({
                "label": if all_completed { "取消全选本合辑" } else { "全选本合辑" },
                "name": category_name(&entries, category),
                "completed": target_completed,
                "targets": batch_targets,
                "count": count,
                "toggleTestId": "achievement-batch-toggle",
            })
        });
        let collection_page = request
            .get("collectionPage")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(0);
        let selector_page = request
            .get("selectorPage")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(0);
        let versions = entries
            .catalog
            .versions
            .iter()
            .map(|version| json!({ "value": version, "label": format!("v{version}") }))
            .collect::<Vec<_>>();
        json!({
            "available": true,
            "uid": uid,
            "heading": heading_json(&uid, &catalog_version),
            "hasRecords": has_records,
            "overview": {
                "category": match category { Category::All => "all".to_owned(), Category::Outside => "outside".to_owned(), Category::Catalog(id) => id.to_string() },
                "categoryName": category_name(&entries, category),
                "completed": overview_stats.completed,
                "total": overview_stats.total,
                "percent": overview_stats.percentage(),
                "earnedReward": overview_stats.earned_reward,
                "totalReward": overview_stats.total_reward,
                "hiddenCompleted": overview_stats.hidden_completed,
                "hiddenTotal": overview_stats.hidden_total,
                "allCompleted": all_completed,
            },
            "filters": {
                "selected": if filters.completed.is_none() { "all" } else if filters.completed == Some(true) { "complete" } else { "incomplete" },
                "counts": {
                    "total": scope_stats.total,
                    "completed": scope_stats.completed,
                    "incomplete": incomplete,
                },
                "hiddenOnly": filters.hidden_only,
                "version": filters.version,
                "versionLabel": version_label(filters.version.as_deref()),
                "versions": versions,
            },
            "batch": batch,
            "page": {
                "page": page,
                "pageCount": page_count,
                "pageSize": page_size,
                "totalGroups": scope.groups.len(),
                "status": page_status,
                "hasPrev": page > 0,
                "hasNext": page + 1 < page_count,
                "prevTestId": "achievement-page-prev",
                "nextTestId": "achievement-page-next",
                "statusTestId": "achievement-page-status",
                "hasGroups": has_groups,
            },
            "groups": groups,
            "listStats": {
                "completed": shown_stats.completed,
                "total": shown_stats.total,
            },
            "collections": collections_json(&entries, &filters, collection_page, "achievement-collection"),
            "selector": collections_json(&entries, &filters, selector_page, "achievement-selector"),
        })
    }

    /// Applies one manual or cascaded achievement completion change.
    #[must_use]
    pub fn toggle(request: Value, _cx: &mut ModuleCx) -> Value {
        let state = bridge();
        let Ok(db) = state.db.clone() else {
            return json!({ "ok": false, "message": danger_json("成就数据服务尚未就绪") });
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return json!({ "ok": false, "message": danger_json(format!("无法读取本机账号数据：{error}")) });
            }
        };
        let Some(uid) = profile.active_uid else {
            return json!({ "ok": false, "message": danger_json("请先选择游戏 UID") });
        };
        let Some(changes) = request.get("changes").and_then(Value::as_array) else {
            return json!({ "ok": false, "message": danger_json("成就变更无效") });
        };
        let reads = changes
            .iter()
            .filter_map(|change| {
                let id = u32::try_from(change.get("id")?.as_u64()?).ok()?;
                let completed = change.get("completed")?.as_bool()?;
                Some((id, completed))
            })
            .collect::<Vec<_>>();
        if reads.is_empty() {
            return json!({ "ok": false, "message": danger_json("成就变更无效") });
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
                json!({ "ok": true })
            }
            Err(error) => json!({
                "ok": false,
                "message": danger_json(format!("保存成就失败：{error}")),
            }),
        }
    }

    /// Shows the system file picker for a UIAF file.
    #[must_use]
    pub async fn pick_file() -> Value {
        match crate::archive_json::pick_json_path("UIAF").await {
            Ok(Some(path)) => json!({ "path": path.to_string_lossy().into_owned() }),
            Ok(None) => json!({ "path": Value::Null }),
            Err(error) => json!({ "path": Value::Null, "error": error }),
        }
    }

    /// Reads one UIAF file into a pending import token.
    #[must_use]
    pub fn read_import(request: Value) -> Value {
        let state = bridge();
        *state.pending.borrow_mut() = None;
        let path = request
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .trim_matches('"');
        if path.is_empty() {
            let notice = Notice::warning("请先选择 UIAF 文件");
            return json!({ "ok": false, "message": notice_json(&notice) });
        }
        let archive = match Archive::read(Path::new(path)) {
            Ok(archive) => Rc::new(archive),
            Err(error) => return json!({ "ok": false, "message": danger_json(error) }),
        };
        let token = state.next_token.get();
        state.next_token.set(token.saturating_add(1));
        let uid = archive.uid.clone();
        let uids = match state.db.as_ref() {
            Ok(db) => match db.load_profile() {
                Ok(profile) => profile.uids,
                Err(error) => return json!({ "ok": false, "message": danger_json(error) }),
            },
            Err(error) => return json!({ "ok": false, "message": danger_json(error) }),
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
        json!({
            "ok": true,
            "token": token,
            "uid": uid,
            "recordCount": record_count,
            "uids": uids,
            "declaredMissing": declared_missing,
            "autoTarget": auto_target,
        })
    }

    /// Computes one UIAF import diff preview without writing anything.
    #[must_use]
    pub fn preview_import(request: Value) -> Value {
        let state = bridge();
        let Ok(db) = state.db.clone() else {
            return json!({ "ok": false, "message": danger_json("成就数据服务尚未就绪") });
        };
        let token = request
            .get("token")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let uid = request
            .get("uid")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let pending = state.pending.borrow();
        let Some(pending) = pending.as_ref().filter(|pending| pending.token == token) else {
            return json!({ "ok": false, "message": danger_json("UIAF 文件已变化，请重新选择") });
        };
        match store::preview(&db, uid, &pending.archive) {
            Ok(preview) => json!({
                "ok": true,
                "uid": uid,
                "summary": preview.summary(),
                "overlap": preview.overlap(),
                "hasChanges": preview.has_changes(),
            }),
            Err(error) => json!({
                "ok": false,
                "message": danger_json(format!("导入失败：{error}")),
            }),
        }
    }

    /// Previews, backs up and imports the pending UIAF file into one UID space.
    #[must_use]
    pub fn commit_import(request: Value, _cx: &mut ModuleCx) -> Value {
        let state = bridge();
        let Ok(db) = state.db.clone() else {
            return json!({ "ok": false, "message": danger_json("成就数据服务尚未就绪") });
        };
        let token = request
            .get("token")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let uid = request
            .get("uid")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let pending = state.pending.borrow_mut().take();
        let Some(pending) = pending.filter(|pending| pending.token == token) else {
            return json!({ "ok": false, "message": danger_json("UIAF 文件已变化，请重新选择") });
        };
        let Some(uid) = uid.filter(|uid| !uid.trim().is_empty()) else {
            let notice = danger("导入失败：请选择导入目标 UID");
            return json!({ "ok": false, "message": notice_json(&notice) });
        };
        let preview = match store::preview(&db, &uid, &pending.archive) {
            Ok(preview) => preview,
            Err(error) => {
                let notice = danger(format!("导入失败：{error}"));
                return json!({ "ok": false, "message": notice_json(&notice) });
            }
        };
        if !preview.has_changes() {
            let notice = Notice::info(format!(
                "已检查 UID {uid} 的成就进度：{}\n{}",
                preview.summary(),
                preview.overlap(),
            ));
            return json!({
                "ok": true,
                "changed": false,
                "summary": preview.summary(),
                "overlap": preview.overlap(),
                "message": notice_json(&notice),
            });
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
                json!({
                    "ok": true,
                    "changed": true,
                    "backupPath": backup.display().to_string(),
                    "summary": preview.summary(),
                    "overlap": preview.overlap(),
                    "message": notice_json(&notice),
                })
            }
            Err(error) => {
                let notice = danger(format!("导入失败：{error}"));
                json!({ "ok": false, "message": notice_json(&notice) })
            }
        }
    }

    /// Clears a pending UIAF import after cancel.
    #[must_use]
    pub fn cancel_import() -> Value {
        bridge().pending.borrow_mut().take();
        json!({ "ok": true })
    }

    /// Exports the selected UID's achievement records as UIAF v1.1.
    #[must_use]
    pub fn export_uiaf(request: Value) -> Value {
        let state = bridge();
        let Ok(db) = state.db.clone() else {
            return json!({ "ok": false, "message": danger_json("成就数据服务尚未就绪") });
        };
        let uid = request
            .get("uid")
            .and_then(Value::as_str)
            .map(str::to_owned)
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
            return json!({ "ok": false, "message": notice_json(&notice) });
        };
        let folder = db.app_data().bucket_dir(ArchiveBucket::AchievementExports);
        match store::export(&db, &uid, &folder) {
            Ok(path) => {
                let notice =
                    Notice::success(format!("UID {uid} 的 UIAF 已导出：{}", path.display()));
                json!({ "ok": true, "path": path.display().to_string(), "message": notice_json(&notice) })
            }
            Err(error) => {
                let notice = danger(format!("导出失败：{error}"));
                json!({ "ok": false, "message": notice_json(&notice) })
            }
        }
    }

    /// Opens the UIAF standard page in the default browser.
    #[must_use]
    pub async fn open_spec() -> Value {
        let opened = nsh_core::element::open_url("https://uigf.org/zh/standards/uiaf.html").await;
        if opened {
            json!({ "ok": true })
        } else {
            let notice = Notice::warning("无法打开浏览器，请检查默认浏览器设置后重试。");
            json!({ "ok": false, "message": notice_json(&notice) })
        }
    }
}
