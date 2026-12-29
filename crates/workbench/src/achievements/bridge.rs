//! Strongly typed projection bridge for the TSX achievement management page.
//!
//! The offline catalog, record merge, filters, group search and paging all run
//! in Rust. TSX receives one lightweight page projection plus toggles, UIAF
//! import/export actions and small dialog metadata.

use super::{
    archive::{Archive, Record},
    store,
};
use crate::image_cache::ImageCache;
use crate::tone::Tone;
use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Data},
    error_text::{Notice, danger},
    local_db::{ArchiveBucket, LocalDb},
};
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
const PRIMOGEM_MATERIAL_ID: u32 = 201;
const PRIMOGEM_PER_PULL: u32 = 160;

/// Runtime services shared by the TSX achievements page and the Rust bridge.
#[derive(Clone)]
pub(crate) struct BridgeServices {
    pub(crate) db: Result<LocalDb, String>,
    pub(crate) revision: Signal<u64>,
    pub(crate) encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    pub(crate) image_cache: Option<ImageCache>,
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
    image_cache: Option<ImageCache>,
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
        image_cache: services.image_cache,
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
            image_cache: None,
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
    filters.commission_only = object
        .get("commissionOnly")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    filters.sort = Sort::parse(object.get("sort").and_then(Value::as_str));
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

fn row_json(entries: &Entries, row: Row, stages: Option<&[Row]>, data: Option<&Data>) -> Value {
    let completed = row.completed();
    let entry = row.entry(&entries.catalog);
    let (title, name, meta_line) = row_display(entries, row);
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
    json!({
        "id": row.id,
        "title": title,
        "displayName": name,
        "description": entry.map(|entry| entry.description.clone()),
        "completed": completed,
        "badgeLabel": badge_label,
        "progressLabel": progress_label,
        "metaLine": meta_line,
        "completionDetails": completion_details,
        "completionTime": completion_time,
        "completionSource": completion_source,
        "stageNumber": stage_number,
        "stageBadge": stage_number.map(stage_badge),
        "hidden": entry.is_some_and(|entry| entry.hidden),
        "commission": entry.is_some_and(|entry| entry.commission),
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

fn collections_json(entries: &Entries, filters: &Filters) -> Value {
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
            json!({
                "key": category.id.to_string(),
                "id": category.id,
                "name": category.name.clone(),
                "meta": collection_meta(entries, category_key),
                "completed": stats.completed,
                "total": stats.total,
                "percent": stats.percentage(),
                "earnedReward": stats.earned_reward,
                "totalReward": stats.total_reward,
                "remainingReward": stats.remaining_reward(),
                "iconName": category.icon_name.clone(),
                "reward": category.reward.as_ref().map(|reward| json!({
                    "id": reward.id,
                    "name": reward.name.clone(),
                    "key": reward.key.clone(),
                    "iconName": reward.icon_name.clone(),
                })),
                "kind": kind,
                "selected": filters.category == category_key,
                "testId": format!("achievement-collection-{}", category.id),
            })
        })
        .collect::<Vec<_>>();
    let outside = entries.stats(Category::Outside);
    let all_stats = entries.stats(Category::All);
    json!({
        "total": items.len(),
        "all": {
            "key": "all",
            "name": "全部成就",
            "meta": collection_meta(entries, Category::All),
            "completed": all_stats.completed,
            "total": all_stats.total,
            "percent": all_stats.percentage(),
            "earnedReward": all_stats.earned_reward,
            "totalReward": all_stats.total_reward,
            "remainingReward": all_stats.remaining_reward(),
            "selected": filters.category == Category::All,
            "testId": "achievement-collection-all",
        },
        "items": items,
        "outside": (outside.total > 0).then(|| json!({
            "key": "outside",
            "name": "目录外成就",
            "meta": collection_meta(entries, Category::Outside),
            "completed": outside.completed,
            "total": outside.total,
            "percent": outside.percentage(),
            "earnedReward": outside.earned_reward,
            "totalReward": outside.total_reward,
            "remainingReward": outside.remaining_reward(),
            "selected": filters.category == Category::Outside,
            "testId": "achievement-collection-outside",
        })),
        "quickGroups": [
            { "key": "all", "count": quick.get("all").copied().unwrap_or(0) },
            { "key": "incomplete", "count": quick.get("incomplete").copied().unwrap_or(0) },
            { "key": "region", "count": quick.get("region").copied().unwrap_or(0) },
            { "key": "challenge", "count": quick.get("challenge").copied().unwrap_or(0) },
        ],
    })
}

fn group_json(entries: &Entries, id: u32, matching: &[Row], data: Option<&Data>) -> Value {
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
                .map(|&row| row_json(entries, row, None, data))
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
        "commission": commission,
        "checked": checked,
        "toggleLabel": toggle_label,
        "toggleTestId": format!("achievement-group-toggle-{id}"),
        "toggleIds": all_rows.iter().map(|row| row.id).collect::<Vec<_>>(),
        "toggleCompleted": !all_completed,
        "groupTestId": format!("achievement-group-{id}"),
        "rows": matching
            .iter()
            .map(|&row| row_json(entries, row, Some(all_rows), data))
            .collect::<Vec<_>>(),
        "stageRows": all_rows
            .iter()
            .map(|&row| row_json(entries, row, Some(all_rows), data))
            .collect::<Vec<_>>(),
    })
}

fn page_window(total: usize, per_page: usize, page: usize) -> (usize, usize) {
    let pages = total.div_ceil(per_page).max(1);
    let page = page.min(pages - 1);
    (page, pages)
}

fn catalog_json(
    version: &str,
    total_achievements: usize,
    total_groups: usize,
    last_sync: Option<&str>,
) -> Value {
    json!({
        "version": version,
        "totalAchievements": total_achievements,
        "totalGroups": total_groups,
        "lastSync": last_sync,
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
        #[cfg(feature = "fixture")]
        crate::fixture::record_achievements_browse();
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
            .map(|(id, matching)| group_json(&entries, *id, matching, Some(data.as_ref())))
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
        let versions = entries
            .catalog
            .versions
            .iter()
            .map(|version| json!({ "value": version, "label": format!("v{version}") }))
            .collect::<Vec<_>>();
        let hidden_percent = (overview_stats.hidden_completed * 100)
            .checked_div(overview_stats.hidden_total)
            .unwrap_or(0);
        json!({
            "available": true,
            "uid": uid,
            "catalog": catalog_json(
                &catalog_version,
                entries.catalog.entries.len(),
                entries.catalog.categories.len(),
                last_sync.as_deref(),
            ),
            "hasRecords": has_records,
            "overview": {
                "category": match category { Category::All => "all".to_owned(), Category::Outside => "outside".to_owned(), Category::Catalog(id) => id.to_string() },
                "categoryName": category_name(&entries, category),
                "completed": overview_stats.completed,
                "total": overview_stats.total,
                "percent": overview_stats.percentage(),
                "earnedReward": overview_stats.earned_reward,
                "totalReward": overview_stats.total_reward,
                "remainingReward": overview_stats.remaining_reward(),
                "pulls": overview_stats.remaining_reward() / PRIMOGEM_PER_PULL,
                "hiddenCompleted": overview_stats.hidden_completed,
                "hiddenTotal": overview_stats.hidden_total,
                "hiddenPercent": hidden_percent,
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
                "commissionOnly": filters.commission_only,
                "version": filters.version,
                "versionLabel": version_label(filters.version.as_deref()),
                "versions": versions,
                "sort": filters.sort.as_str(),
            },
            "filtered": {
                "total": shown_stats.total,
                "completed": shown_stats.completed,
                "totalReward": shown_stats.total_reward,
                "earnedReward": shown_stats.earned_reward,
                "remainingReward": shown_stats.remaining_reward(),
                "pulls": shown_stats.remaining_reward() / PRIMOGEM_PER_PULL,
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
            "collections": collections_json(&entries, &filters),
            "primogem": {
                "id": PRIMOGEM_MATERIAL_ID,
                "iconName": "UI_ItemIcon_201",
            },
        })
    }

    /// Loads and caches one official achievement group or reward item icon.
    pub async fn icon(request: Value) -> Option<String> {
        let state = bridge();
        let data = state.encyclopedia.as_ref()?.data().ok()?;
        let cache = state.image_cache.as_ref()?.clone();
        let kind = request.get("kind").and_then(Value::as_str)?;
        let id = i64::try_from(request.get("id").and_then(Value::as_u64)?).ok()?;
        let category = match kind {
            "group" => EncyclopediaCategory::AchievementGroups,
            "item" => EncyclopediaCategory::Materials,
            _ => return None,
        };
        let entry = data.by_internal_id(category, id)?;
        let url = crate::item_icon::entry_icon_url(&data, entry)?;
        let placeholder = crate::item_icon::placeholder_for_entry(&data, entry);
        cache
            .load(&url, placeholder)
            .await
            .cached_path()
            .map(|path| path.to_string_lossy().into_owned())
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
                "added": preview.additions(),
                "updated": preview.updates(),
                "unchanged": preview.unchanged(),
                "duplicates": preview.duplicates(),
                "conflicts": preview.conflicts(),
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

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "bridge projection tests fail fast with their fixture context"
)]
mod tests {
    use super::*;
    use crate::encyclopedia::Encyclopedia;
    use crate::local_db::TempDb;
    use nsh_core::prelude::signal;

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
                image_cache: None,
            });
            let result = test();
            BRIDGE.with(|slot| *slot.borrow_mut() = None);
            result
        });
        owner.dispose();
        result
    }

    fn browse(filters: &Value, query: &str, page: u64) -> Value {
        AchievementsBridge::browse(json!({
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

        let filters = parse_filters(Some(&json!({
            "category": "all",
            "commissionOnly": true,
            "hiddenOnly": false,
            "sort": "catalog"
        })));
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

        let hidden_filters = parse_filters(Some(&json!({
            "commissionOnly": true,
            "hiddenOnly": true
        })));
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
        let json = row_json(&entries, row, None, None);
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
            row_json(&entries, false_positive, None, None)["commission"],
            false
        );
    }

    #[test]
    fn collections_expose_all_75_icons_rewards_and_no_paging() {
        let entries = fixture_entries();
        let filters = parse_filters(Some(&json!({ "category": "all" })));
        let collections = collections_json(&entries, &filters);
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
        let group = group_json(&entries, group_id, &matching, None);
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
        let reward_filters = parse_filters(Some(&json!({
            "category": "all",
            "sort": "rewardDesc"
        })));
        let reward_scope = Scope::build(&entries, &reward_filters, &search);
        let rewards: Vec<u32> = reward_scope
            .groups
            .iter()
            .map(|(_, rows)| rows.iter().map(|row| row.reward(&entries.catalog)).sum())
            .collect();
        assert!(rewards.windows(2).all(|pair| pair[0] >= pair[1]));

        let version_filters = parse_filters(Some(&json!({
            "category": "all",
            "sort": "versionDesc"
        })));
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
            let first = AchievementsBridge::browse(json!({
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
                let response = AchievementsBridge::browse(json!({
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
