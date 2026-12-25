//! Strongly typed projection bridge for the TSX game library page.
//!
//! Every browse query, filter, page window, Chinese search and character or
//! weapon calculation runs in Rust over the shared validated snapshot. Only
//! the current page, grouped search hits and one detail projection cross into
//! `QuickJS`; the raw pack is never handed to TSX.

use super::{
    Category, Data, Encyclopedia, EntryRef, calc,
    entities::{Character, Craft},
    keys::StatKey,
};
use crate::image_cache::ImageCache;
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::{cell::RefCell, collections::BTreeSet, sync::Arc};

const PAGE_SIZE_DEFAULT: usize = 8;
const SEARCH_PAGE_SIZE: usize = 8;
const LINK_PAGE_SIZE: usize = 48;
const MAX_PAGE_SIZE: usize = 48;

const ELEMENT_ORDER: [&str; 9] = ["火", "水", "风", "雷", "草", "冰", "岩", "物理", "无"];
const WEAPON_ORDER: [&str; 5] = ["单手剑", "双手剑", "长柄武器", "法器", "弓"];

#[derive(Clone)]
struct BridgeState {
    encyclopedia: Option<Encyclopedia>,
    image_cache: Option<ImageCache>,
}

thread_local! {
    static BRIDGE: RefCell<Option<BridgeState>> = const { RefCell::new(None) };
}

/// Shares the workbench's active encyclopedia snapshot and image cache with
/// the bridge module functions.
pub(crate) fn install(encyclopedia: Option<Encyclopedia>, image_cache: Option<ImageCache>) {
    BRIDGE.with(|slot| {
        *slot.borrow_mut() = Some(BridgeState {
            encyclopedia,
            image_cache,
        });
    });
}

fn bridge() -> BridgeState {
    BRIDGE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let (encyclopedia, image_cache) = match crate::local_db::AppDataDir::resolve_default() {
                Ok(directory) => (
                    Encyclopedia::open(&directory).ok(),
                    Some(ImageCache::open(&directory)),
                ),
                Err(_) => (None, None),
            };
            *slot = Some(BridgeState {
                encyclopedia,
                image_cache,
            });
        }
        slot.as_ref().cloned().unwrap_or(BridgeState {
            encyclopedia: None,
            image_cache: None,
        })
    })
}

fn active_data() -> Result<Arc<Data>, String> {
    let state = bridge();
    let encyclopedia = state
        .encyclopedia
        .ok_or_else(|| "游戏资料暂时不可用".to_owned())?;
    encyclopedia.data()
}

/// TSX-facing read-only game library bridge.
#[module]
pub struct EncyclopediaBridge;

#[module]
impl EncyclopediaBridge {
    /// Returns whether the encyclopedia pack is available, its game version
    /// and the nine player-facing catalog tabs.
    #[must_use]
    pub fn status() -> Value {
        match active_data() {
            Ok(data) => json!({
                "available": true,
                "gameVersion": data.game_version(),
                "tabs": tabs_json(),
            }),
            Err(error) => json!({
                "available": false,
                "error": error,
                "gameVersion": "",
                "tabs": tabs_json(),
            }),
        }
    }

    /// Re-opens the local encyclopedia pack and returns the refreshed status.
    #[must_use]
    pub fn retry() -> Value {
        let opened = match crate::local_db::AppDataDir::resolve_default() {
            Ok(directory) => (
                Encyclopedia::open(&directory).ok(),
                Some(ImageCache::open(&directory)),
            ),
            Err(_) => (None, None),
        };
        BRIDGE.with(|slot| {
            let mut slot = slot.borrow_mut();
            if let Some(state) = slot.as_mut() {
                state.encyclopedia = opened.0;
            } else {
                *slot = Some(BridgeState {
                    encyclopedia: opened.0,
                    image_cache: opened.1,
                });
            }
        });
        Self::status()
    }

    /// Returns one browse page with its active filter groups, summary and cards.
    #[must_use]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "native module functions take JsValue arguments by value"
    )]
    pub fn browse(request: Value) -> Value {
        let Ok(data) = active_data() else {
            return json!({ "available": false });
        };
        let Some(tab) = request
            .get("tab")
            .and_then(Value::as_str)
            .and_then(tab_from_key)
        else {
            return json!({ "available": true, "error": "未知资料分类" });
        };
        let filters = parse_filters(request.get("filters"));
        let requested_page = request
            .get("page")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            .try_into()
            .unwrap_or(0_usize);
        let page_size = request
            .get("pageSize")
            .and_then(Value::as_u64)
            .map_or(PAGE_SIZE_DEFAULT, |value| {
                usize::try_from(value).unwrap_or(PAGE_SIZE_DEFAULT)
            })
            .clamp(1, MAX_PAGE_SIZE);
        let entries = filtered_entries(&data, tab, &filters);
        let total = entries.len();
        let page_count = total.div_ceil(page_size);
        let page = if page_count == 0 {
            0
        } else {
            requested_page.min(page_count - 1)
        };
        let start = page.saturating_mul(page_size);
        let end = (start + page_size).min(total);
        let cards = entries
            .get(start..end)
            .unwrap_or(&[])
            .iter()
            .map(|&entry| card_json(&data, entry))
            .collect::<Vec<_>>();
        let groups = filter_groups(&data, tab)
            .into_iter()
            .map(|group| {
                json!({
                    "field": group.field.key(),
                    "label": group.label,
                    "testId": group.test_id,
                    "options": group.options.into_iter().map(|option| json!({
                        "value": option.value,
                        "label": option.label,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect::<Vec<_>>();
        let summary = selected_filter_summary(&data, tab, &filters);
        json!({
            "available": true,
            "tab": tab.key(),
            "label": tab.label(),
            "unit": tab.unit(),
            "total": total,
            "page": page,
            "pageCount": page_count,
            "pageSize": page_size,
            "cards": cards,
            "filterGroups": groups,
            "hasFilters": !groups.is_empty(),
            "summary": summary,
        })
    }

    /// Searches every category by player-facing Chinese text and returns
    /// grouped first-page hits.
    #[must_use]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "native module functions take JsValue arguments by value"
    )]
    pub fn search(request: Value) -> Value {
        let Ok(data) = active_data() else {
            return json!({ "available": false });
        };
        let query = request
            .get("query")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned();
        if query.is_empty() {
            return json!({
                "available": true,
                "query": "",
                "total": 0,
                "summary": "",
                "groups": [],
            });
        }
        let groups = grouped_search(&data, &query);
        let total = groups.iter().map(Vec::len).sum::<usize>();
        let summary_parts = groups
            .iter()
            .enumerate()
            .filter(|(_, entries)| !entries.is_empty())
            .map(|(index, entries)| format!("{} {}", Tab::ALL[index].label(), entries.len()))
            .collect::<Vec<_>>()
            .join(" · ");
        let summary = format!("跨类别命中 {total} 条（{summary_parts}）");
        let groups_json = groups
            .iter()
            .enumerate()
            .filter(|(_, entries)| !entries.is_empty())
            .map(|(index, entries)| {
                let tab = Tab::ALL[index];
                json!({
                    "key": tab.key(),
                    "label": tab.label(),
                    "total": entries.len(),
                    "entries": entries
                        .iter()
                        .take(SEARCH_PAGE_SIZE)
                        .map(|&entry| search_entry_json(&data, entry))
                        .collect::<Vec<_>>(),
                })
            })
            .collect::<Vec<_>>();
        json!({
            "available": true,
            "query": query,
            "total": total,
            "summary": summary,
            "groups": groups_json,
        })
    }

    /// Returns every hit of one search group after the user expands it.
    #[must_use]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "native module functions take JsValue arguments by value"
    )]
    pub fn search_group(request: Value) -> Value {
        let Ok(data) = active_data() else {
            return json!({ "available": false });
        };
        let query = request
            .get("query")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let Some(tab) = request
            .get("key")
            .and_then(Value::as_str)
            .and_then(tab_from_key)
        else {
            return json!({ "available": true, "error": "未知搜索分组", "entries": [] });
        };
        let groups = grouped_search(&data, query);
        let entries = &groups[tab.index()];
        json!({
            "available": true,
            "key": tab.key(),
            "label": tab.label(),
            "total": entries.len(),
            "entries": entries
                .iter()
                .map(|&entry| search_entry_json(&data, entry))
                .collect::<Vec<_>>(),
        })
    }

    /// Builds one detail projection for the requested category, stable slug
    /// and calculation/paging state.
    #[must_use]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "native module functions take JsValue arguments by value"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "one dispatch keeps every category's detail projection visible together"
    )]
    pub fn detail(request: Value) -> Value {
        let Ok(data) = active_data() else {
            return json!({ "available": false });
        };
        let category_key = request
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let slug = request
            .get("slug")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let Some(category) = category_from_key(category_key) else {
            return detail_error(None, category_key, "未知资料分类");
        };
        let Some(entry) = data.by_slug(category, slug) else {
            return detail_error(Some(category), slug, "未找到对应资料");
        };
        let state = request.get("state");
        let level = state_u8(state, "level").unwrap_or(1);
        let phase = state_u8(state, "phase").unwrap_or(0);
        let rank = state_u8(state, "rank").unwrap_or(1);
        let talent_level = state_u8(state, "talentLevel").unwrap_or(1);
        let member_page = state_u32(state, "memberPage").unwrap_or(0);
        let character_page = state_u32(state, "characterPage").unwrap_or(0);
        let weapon_page = state_u32(state, "weaponPage").unwrap_or(0);
        let archive = archive_json(&data, entry);
        let mut response = json!({
            "available": true,
            "ok": true,
            "category": entry.category().key(),
            "categoryLabel": entry.category().label(),
            "slug": data.slug(entry),
            "plainName": data.name(entry),
            "trailText": format!("{} {}", entry.category().label(), data.name(entry)),
            "archive": archive,
        });
        let Some(object) = response.as_object_mut() else {
            return response;
        };
        match entry.category() {
            Category::Characters => {
                let Some(character) = data.character(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该角色");
                };
                object.insert(
                    "character".into(),
                    character_detail(
                        &data,
                        character,
                        DetailState {
                            level,
                            phase,
                            rank,
                            talent_level,
                            member_page,
                            character_page,
                            weapon_page,
                        },
                    ),
                );
            }
            Category::Weapons => {
                let Some(weapon) = data.weapon(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该武器");
                };
                object.insert(
                    "weapon".into(),
                    weapon_detail(
                        &data,
                        weapon,
                        DetailState {
                            level,
                            phase,
                            rank,
                            talent_level,
                            member_page,
                            character_page,
                            weapon_page,
                        },
                    ),
                );
            }
            Category::ArtifactSets => {
                let Some(item) = data.artifact_set(entry) else {
                    return detail_error(
                        Some(entry.category()),
                        slug,
                        "游戏资料包未收录该圣遗物套装",
                    );
                };
                object.insert("artifact".into(), artifact_detail(&data, entry, item));
            }
            Category::Materials => {
                let Some(item) = data.material(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该材料");
                };
                object.insert(
                    "material".into(),
                    material_detail(&data, entry, item, character_page, weapon_page),
                );
            }
            Category::Domains => {
                let Some(item) = data.domain(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该秘境");
                };
                object.insert("domain".into(), domain_detail(&data, item));
            }
            Category::Enemies => {
                let Some(item) = data.enemy(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该敌人");
                };
                object.insert("enemy".into(), enemy_detail(&data, item));
            }
            Category::Achievements => {
                let Some(item) = data.achievement(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该成就");
                };
                object.insert("achievement".into(), achievement_detail(&data, item));
            }
            Category::AchievementGroups => {
                let Some(item) = data.achievement_group(entry) else {
                    return detail_error(
                        Some(entry.category()),
                        slug,
                        "游戏资料包未收录该成就合辑",
                    );
                };
                object.insert(
                    "achievementGroup".into(),
                    achievement_group_detail(&data, entry, item, member_page),
                );
            }
            Category::Foods => {
                let Some(item) = data.food(entry) else {
                    return detail_error(Some(entry.category()), slug, "游戏资料包未收录该食物");
                };
                object.insert("food".into(), food_detail(&data, item));
            }
            Category::Crafts => {
                let Some(item) = data.craft(entry) else {
                    return detail_error(
                        Some(entry.category()),
                        slug,
                        "游戏资料包未收录该合成配方",
                    );
                };
                object.insert("craft".into(), craft_detail(&data, item));
            }
        }
        response
    }

    /// Loads and caches one official entry icon, resolving to its cached file
    /// path, or `null` when unavailable (the UI shows a neutral placeholder).
    #[must_use]
    pub async fn icon(category: String, slug: String) -> Option<String> {
        let state = bridge();
        let encyclopedia = state.encyclopedia?;
        let data = encyclopedia.data().ok()?;
        let category = category_from_key(&category)?;
        let entry = data.by_slug(category, &slug)?;
        let url = crate::item_icon::entry_icon_url(&data, entry)?;
        let placeholder = crate::item_icon::placeholder_for_entry(&data, entry);
        let cache = state.image_cache?;
        let outcome = cache.load(&url, placeholder).await;
        outcome
            .cached_path()
            .map(|path| path.to_string_lossy().into_owned())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct DetailState {
    level: u8,
    phase: u8,
    rank: u8,
    talent_level: u8,
    member_page: u32,
    character_page: u32,
    weapon_page: u32,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Tab {
    Characters,
    Weapons,
    Artifacts,
    Materials,
    Domains,
    Enemies,
    Foods,
    Crafts,
    Achievements,
}

impl Tab {
    const ALL: [Self; 9] = [
        Self::Characters,
        Self::Weapons,
        Self::Artifacts,
        Self::Materials,
        Self::Domains,
        Self::Enemies,
        Self::Foods,
        Self::Crafts,
        Self::Achievements,
    ];

    const fn index(self) -> usize {
        self as usize
    }

    const fn meta(self) -> TabMeta {
        TAB_META[self as usize]
    }

    const fn key(self) -> &'static str {
        self.meta().key
    }

    const fn label(self) -> &'static str {
        self.meta().label
    }

    const fn unit(self) -> &'static str {
        self.meta().unit
    }

    const fn category(self) -> Category {
        self.meta().category
    }
}

#[derive(Clone, Copy)]
struct TabMeta {
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    category: Category,
}

const TAB_META: [TabMeta; 9] = [
    TabMeta {
        key: "characters",
        label: "角色",
        unit: "名角色",
        category: Category::Characters,
    },
    TabMeta {
        key: "weapons",
        label: "武器",
        unit: "把武器",
        category: Category::Weapons,
    },
    TabMeta {
        key: "artifacts",
        label: "圣遗物",
        unit: "套圣遗物",
        category: Category::ArtifactSets,
    },
    TabMeta {
        key: "materials",
        label: "材料",
        unit: "种材料",
        category: Category::Materials,
    },
    TabMeta {
        key: "domains",
        label: "秘境",
        unit: "处秘境",
        category: Category::Domains,
    },
    TabMeta {
        key: "enemies",
        label: "敌人",
        unit: "种敌人",
        category: Category::Enemies,
    },
    TabMeta {
        key: "foods",
        label: "食物",
        unit: "道食物",
        category: Category::Foods,
    },
    TabMeta {
        key: "crafts",
        label: "合成",
        unit: "份合成",
        category: Category::Crafts,
    },
    TabMeta {
        key: "achievements",
        label: "成就",
        unit: "项成就",
        category: Category::Achievements,
    },
];

fn tabs_json() -> Vec<Value> {
    Tab::ALL
        .into_iter()
        .map(|tab| {
            json!({
                "key": tab.key(),
                "label": tab.label(),
                "unit": tab.unit(),
                "category": tab.category().key(),
            })
        })
        .collect()
}

fn tab_from_key(key: &str) -> Option<Tab> {
    match key {
        "characters" => Some(Tab::Characters),
        "weapons" => Some(Tab::Weapons),
        "artifacts" => Some(Tab::Artifacts),
        "materials" => Some(Tab::Materials),
        "domains" => Some(Tab::Domains),
        "enemies" => Some(Tab::Enemies),
        "foods" => Some(Tab::Foods),
        "crafts" => Some(Tab::Crafts),
        "achievements" => Some(Tab::Achievements),
        _ => None,
    }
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

const fn tab_for_category(category: Category) -> Tab {
    match category {
        Category::Characters => Tab::Characters,
        Category::Weapons => Tab::Weapons,
        Category::ArtifactSets => Tab::Artifacts,
        Category::Materials => Tab::Materials,
        Category::Domains => Tab::Domains,
        Category::Enemies => Tab::Enemies,
        Category::Foods => Tab::Foods,
        Category::Crafts => Tab::Crafts,
        Category::Achievements | Category::AchievementGroups => Tab::Achievements,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
enum Field {
    Element,
    Weapon,
    Rarity,
    Kind,
}

impl Field {
    const fn key(self) -> &'static str {
        match self {
            Self::Element => "element",
            Self::Weapon => "weapon",
            Self::Rarity => "rarity",
            Self::Kind => "kind",
        }
    }
}

#[derive(Clone, Default)]
struct Filters {
    values: [Option<String>; 4],
}

impl Filters {
    fn get(&self, field: Field) -> Option<&str> {
        self.values[field as usize].as_deref()
    }

    fn set(&mut self, field: Field, value: Option<String>) {
        self.values[field as usize] = value;
    }

    fn is_active(&self) -> bool {
        self.values.iter().any(Option::is_some)
    }
}

struct FilterOption {
    value: String,
    label: String,
}

struct FilterGroup {
    field: Field,
    label: &'static str,
    test_id: &'static str,
    options: Vec<FilterOption>,
}

fn parse_filters(value: Option<&Value>) -> Filters {
    let mut filters = Filters::default();
    let Some(object) = value.and_then(Value::as_object) else {
        return filters;
    };
    for (name, field) in [
        ("element", Field::Element),
        ("weapon", Field::Weapon),
        ("rarity", Field::Rarity),
        ("kind", Field::Kind),
    ] {
        let value = match object.get(name) {
            Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
            Some(Value::Number(number)) => Some(number.to_string()),
            _ => None,
        };
        filters.set(field, value);
    }
    filters
}

fn state_u8(state: Option<&Value>, key: &str) -> Option<u8> {
    state
        .and_then(|value| value.get(key))
        .and_then(Value::as_u64)
        .and_then(|value| u8::try_from(value).ok())
}

fn state_u32(state: Option<&Value>, key: &str) -> Option<u32> {
    state
        .and_then(|value| value.get(key))
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
}

fn detail_error(category: Option<Category>, slug: &str, error: &str) -> Value {
    json!({
        "available": true,
        "ok": false,
        "category": category.map_or("", Category::key),
        "categoryLabel": category.map_or("资料", Category::label),
        "slug": slug,
        "plainName": "",
        "error": error,
    })
}

fn card_json(data: &Data, entry: EntryRef) -> Value {
    let full = player_blurb(&blurb(data, entry));
    let excerpt = excerpt(&full, 52);
    json!({
        "category": entry.category().key(),
        "categoryLabel": entry.category().label(),
        "slug": data.slug(entry),
        "name": display_name(data, entry),
        "plainName": data.name(entry),
        "facts": entry_facts(data, entry),
        "rarity": max_rarity(data, entry),
        "blurb": excerpt,
        "blurbFull": full,
    })
}

fn search_entry_json(data: &Data, entry: EntryRef) -> Value {
    json!({
        "category": entry.category().key(),
        "categoryLabel": entry.category().label(),
        "slug": data.slug(entry),
        "name": display_name(data, entry),
        "plainName": data.name(entry),
        "facts": entry_facts(data, entry),
        "rarity": max_rarity(data, entry),
    })
}

fn archive_json(data: &Data, entry: EntryRef) -> Value {
    json!({
        "name": display_name(data, entry),
        "rarity": max_rarity(data, entry),
        "facts": entry_facts(data, entry),
        "blurb": player_blurb(&blurb(data, entry)),
        "category": entry.category().key(),
        "slug": data.slug(entry),
    })
}

fn max_rarity(data: &Data, entry: EntryRef) -> Option<u8> {
    entry_rarities(data, entry).into_iter().max()
}

fn filtered_entries(data: &Data, tab: Tab, filters: &Filters) -> Vec<EntryRef> {
    let mut entries = data
        .entries(tab.category())
        .iter()
        .copied()
        .filter(|&entry| entry_matches(data, entry, tab, filters))
        .collect::<Vec<_>>();
    entries.sort_by_key(|&entry| data.slug(entry));
    entries
}

fn entry_matches(data: &Data, entry: EntryRef, tab: Tab, filters: &Filters) -> bool {
    let rarity = || rarity_matches(data, entry, filters.get(Field::Rarity));
    match tab {
        Tab::Characters => data.character(entry).is_some_and(|character| {
            element_matches(character, filters.get(Field::Element))
                && weapon_matches(character.weapon_type, filters.get(Field::Weapon))
                && rarity()
        }),
        Tab::Weapons => data.weapon(entry).is_some_and(|weapon| {
            weapon_matches(weapon.weapon_type, filters.get(Field::Weapon)) && rarity()
        }),
        Tab::Artifacts | Tab::Materials => rarity(),
        Tab::Domains => data.domain(entry).is_some_and(|domain| {
            text_matches(
                Some(domain_type_label(domain.domain_type)),
                filters.get(Field::Kind),
            )
        }),
        Tab::Enemies => data.enemy(entry).is_some_and(|enemy| {
            text_matches(Some(enemy.category.as_str()), filters.get(Field::Kind))
        }),
        Tab::Foods => data.food(entry).is_some_and(|food| {
            rarity() && text_matches(Some(food.filter_text.as_str()), filters.get(Field::Kind))
        }),
        Tab::Crafts | Tab::Achievements => true,
    }
}

fn element_matches(character: &Character, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| {
        character
            .element
            .map(element_label)
            .is_some_and(|label| label == wanted)
    })
}

fn weapon_matches(weapon_type: super::entities::WeaponType, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| weapon_type_label(weapon_type) == wanted)
}

fn text_matches(actual: Option<&str>, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| actual == Some(wanted))
}

fn rarity_matches(data: &Data, entry: EntryRef, wanted: Option<&str>) -> bool {
    let wanted = wanted.and_then(|value| value.parse::<u8>().ok());
    wanted.is_none_or(|wanted| entry_rarities(data, entry).contains(&wanted))
}

fn grouped_search(data: &Data, query: &str) -> [Vec<EntryRef>; 9] {
    let mut groups: [Vec<EntryRef>; 9] = std::array::from_fn(|_| Vec::new());
    for entry in data.search(query) {
        groups[tab_for_category(entry.category()).index()].push(entry);
    }
    groups
}

fn selected_filter_summary(data: &Data, tab: Tab, selected: &Filters) -> Vec<String> {
    filter_groups(data, tab)
        .into_iter()
        .filter_map(|group| {
            let value = selected.get(group.field)?;
            let label = group
                .options
                .iter()
                .find(|option| option.value == value)
                .map_or(value, |option| option.label.as_str());
            Some(format!("{} · {}", group.label, label))
        })
        .collect()
}

fn filter_groups(data: &Data, tab: Tab) -> Vec<FilterGroup> {
    match tab {
        Tab::Characters => vec![
            text_group(
                Field::Element,
                "元素",
                "encyclopedia-filter-element",
                ordered(
                    data.catalog()
                        .characters
                        .iter()
                        .filter_map(|character| character.element.map(element_label))
                        .map(str::to_owned)
                        .collect(),
                    &ELEMENT_ORDER,
                ),
            ),
            text_group(
                Field::Weapon,
                "武器",
                "encyclopedia-filter-weapon",
                ordered(
                    data.catalog()
                        .characters
                        .iter()
                        .map(|character| weapon_type_label(character.weapon_type).to_owned())
                        .collect(),
                    &WEAPON_ORDER,
                ),
            ),
            rarity_group(data, tab.category(), "encyclopedia-filter-rarity"),
        ],
        Tab::Weapons => vec![
            text_group(
                Field::Weapon,
                "武器",
                "encyclopedia-filter-weapon",
                ordered(
                    data.catalog()
                        .weapons
                        .iter()
                        .map(|weapon| weapon_type_label(weapon.weapon_type).to_owned())
                        .collect(),
                    &WEAPON_ORDER,
                ),
            ),
            rarity_group(data, tab.category(), "encyclopedia-filter-rarity"),
        ],
        Tab::Artifacts | Tab::Materials => vec![rarity_group(
            data,
            tab.category(),
            "encyclopedia-filter-rarity",
        )],
        Tab::Domains => vec![text_group(
            Field::Kind,
            "类型",
            "encyclopedia-filter-kind",
            data.catalog()
                .domains
                .iter()
                .map(|domain| domain_type_label(domain.domain_type).to_owned())
                .collect::<Vec<_>>(),
        )],
        Tab::Enemies => vec![text_group(
            Field::Kind,
            "分类",
            "encyclopedia-filter-kind",
            data.catalog()
                .enemies
                .iter()
                .map(|enemy| enemy.category.clone())
                .collect::<Vec<_>>(),
        )],
        Tab::Foods => vec![
            rarity_group(data, tab.category(), "encyclopedia-filter-rarity"),
            text_group(
                Field::Kind,
                "类型",
                "encyclopedia-filter-kind",
                data.catalog()
                    .foods
                    .iter()
                    .map(|food| food.filter_text.clone())
                    .collect::<Vec<_>>(),
            ),
        ],
        Tab::Crafts | Tab::Achievements => Vec::new(),
    }
}

fn text_group(
    field: Field,
    label: &'static str,
    test_id: &'static str,
    values: impl IntoIterator<Item = String>,
) -> FilterGroup {
    let mut seen = BTreeSet::new();
    let mut options = Vec::new();
    for value in values {
        if value.trim().is_empty() || !seen.insert(value.clone()) {
            continue;
        }
        options.push(FilterOption {
            label: value.clone(),
            value,
        });
    }
    FilterGroup {
        field,
        label,
        test_id,
        options,
    }
}

fn rarity_group(data: &Data, category: Category, test_id: &'static str) -> FilterGroup {
    FilterGroup {
        field: Field::Rarity,
        label: "星级",
        test_id,
        options: unique_rarities(data, category)
            .into_iter()
            .map(|rarity| FilterOption {
                value: rarity.to_string(),
                label: format!("{rarity} 星"),
            })
            .collect(),
    }
}

fn ordered(values: BTreeSet<String>, order: &[&str]) -> Vec<String> {
    let mut values = values;
    let mut result = Vec::new();
    for value in order {
        if values.remove(*value) {
            result.push((*value).to_owned());
        }
    }
    result.extend(values);
    result
}

fn unique_rarities(data: &Data, category: Category) -> Vec<u8> {
    let mut rarities = BTreeSet::new();
    for entry in data.entries(category) {
        rarities.extend(entry_rarities(data, *entry));
    }
    rarities.into_iter().rev().collect()
}

fn entry_rarities(data: &Data, entry: EntryRef) -> Vec<u8> {
    match entry.category() {
        Category::ArtifactSets => data
            .artifact_set(entry)
            .map_or_default(|set| set.rarities.iter().map(|rarity| rarity.value()).collect()),
        _ => data
            .rarity(entry)
            .map_or_default(|rarity| vec![rarity.value()]),
    }
}

fn display_name(data: &Data, entry: EntryRef) -> String {
    let name = data.name(entry);
    let title = data
        .character(entry)
        .map_or_default(|character| character.title.trim());
    if title.is_empty() || title == name {
        name.to_owned()
    } else {
        format!("{name} · {title}")
    }
}

fn entry_facts(data: &Data, entry: EntryRef) -> String {
    let mut parts = Vec::new();
    match entry.category() {
        Category::Characters => {
            if let Some(character) = data.character(entry) {
                push_rarity(&mut parts, &[character.rarity.value()]);
                if let Some(element) = character.element {
                    parts.push(element_label(element).to_owned());
                }
                parts.push(weapon_type_label(character.weapon_type).to_owned());
                push_readable(&mut parts, character.region.as_str());
            }
        }
        Category::Weapons => {
            if let Some(weapon) = data.weapon(entry) {
                push_rarity(&mut parts, &[weapon.rarity.value()]);
                parts.push(weapon_type_label(weapon.weapon_type).to_owned());
                if let Some(stat) = weapon.secondary_stat {
                    let value = weapon.secondary_stat_text.as_deref().unwrap_or_default();
                    if readable(value) {
                        parts.push(format!("{} {value}", stat_label(stat)));
                    } else {
                        parts.push(stat_label(stat).to_owned());
                    }
                }
            }
        }
        Category::ArtifactSets => {
            if let Some(set) = data.artifact_set(entry) {
                push_rarity(
                    &mut parts,
                    &set.rarities
                        .iter()
                        .map(|rarity| rarity.value())
                        .collect::<Vec<_>>(),
                );
            }
            parts.push("圣遗物套装".into());
        }
        Category::Materials => {
            if let Some(material) = data.material(entry) {
                push_rarity(&mut parts, &[material.rarity.value()]);
                push_readable(&mut parts, material.category_text.as_str());
            }
        }
        Category::Domains => {
            if let Some(domain) = data.domain(entry) {
                push_readable(&mut parts, domain.region.as_str());
                parts.push(domain_type_label(domain.domain_type).to_owned());
                parts.push(format!("推荐等级 {}", domain.recommended_level));
            }
        }
        Category::Enemies => {
            if let Some(enemy) = data.enemy(entry) {
                push_readable(&mut parts, enemy.category.as_str());
                parts.push(enemy_type_label(enemy.enemy_type).to_owned());
            }
        }
        Category::Foods => {
            if let Some(food) = data.food(entry) {
                push_rarity(&mut parts, &[food.rarity.value()]);
                push_readable(&mut parts, food.filter_text.as_str());
            }
        }
        Category::Crafts => {
            if let Some(craft) = data.craft(entry) {
                push_readable(&mut parts, craft.filter.as_str());
                parts.push(format!("消耗 {} 摩拉", craft.mora_cost));
            }
        }
        Category::Achievements => {
            if let Some(achievement) = data.achievement(entry) {
                if let Some(group) = data.by_internal_id(
                    Category::AchievementGroups,
                    i64::from(achievement.group.get()),
                ) {
                    parts.push(data.name(group).to_owned());
                }
                parts.push(format!("{} 原石", achievement.reward));
                if achievement.hidden {
                    parts.push("隐藏成就".into());
                }
                push_readable(&mut parts, achievement.version.as_str());
            }
        }
        Category::AchievementGroups => {
            if let Some(group) = data.achievement_group(entry) {
                parts.push("成就合辑".into());
                if let Some(reward) = &group.reward {
                    parts.push(format!("奖励 {}", reward.name));
                }
            }
        }
    }
    parts.join(" · ")
}

fn push_readable(parts: &mut Vec<String>, value: &str) {
    if readable(value) {
        parts.push(value.to_owned());
    }
}

fn readable(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && !matches!(
            value.to_ascii_lowercase().as_str(),
            "nan" | "inf" | "-inf" | "infinity" | "-infinity" | "null"
        )
}

fn push_rarity(parts: &mut Vec<String>, rarities: &[u8]) {
    if rarities.is_empty() {
        return;
    }
    let values = rarities
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join(" / ");
    parts.push(format!("{values} 星"));
}

fn blurb(data: &Data, entry: EntryRef) -> String {
    match entry.category() {
        Category::Characters => data
            .character(entry)
            .map_or_default(|character| character.description.clone()),
        Category::Weapons => data.weapon(entry).map_or_else(String::new, |weapon| {
            weapon.refinements.first().map_or_else(
                || weapon.description.clone(),
                |passive| passive.description.clone(),
            )
        }),
        Category::ArtifactSets => data.artifact_set(entry).map_or_else(String::new, |set| {
            set.two_piece_effect
                .clone()
                .or_else(|| set.four_piece_effect.clone())
                .unwrap_or_default()
        }),
        Category::Materials => data
            .material(entry)
            .map_or_default(|material| material.description.clone()),
        Category::Domains => data
            .domain(entry)
            .map_or_default(|domain| domain.description.clone()),
        Category::Enemies => data
            .enemy(entry)
            .map_or_default(|enemy| enemy.description.clone()),
        Category::Achievements => data
            .achievement(entry)
            .map_or_default(|achievement| achievement.description.clone()),
        Category::AchievementGroups => data
            .achievement_group(entry)
            .and_then(|group| group.reward.as_ref().map(|reward| reward.name.clone()))
            .unwrap_or_default(),
        Category::Foods => data.food(entry).map_or_else(String::new, |food| {
            if food.effect.trim().is_empty() {
                food.description.clone()
            } else {
                food.effect.clone()
            }
        }),
        Category::Crafts => data.craft(entry).map_or_default(recipe_text),
    }
}

fn recipe_text(craft: &Craft) -> String {
    let names = craft
        .recipe
        .iter()
        .map(|item| format!("{} ×{}", item.item.name, item.quantity))
        .collect::<Vec<_>>();
    if names.is_empty() {
        String::new()
    } else {
        format!("配方：{}", names.join("、"))
    }
}

fn player_blurb(text: &str) -> String {
    if text.contains('{') || text.contains('}') || text.contains("NaN") || text.contains("null") {
        return String::new();
    }
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        output.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        rest = &rest[start + end + 1..];
    }
    output.push_str(rest);
    output.replace("\\n", " ")
}

fn excerpt(text: &str, limit: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut result = flat.chars().take(limit).collect::<String>();
    if flat.chars().count() > limit {
        result.push('…');
    }
    result
}

fn link_json(
    data: &Data,
    entry: EntryRef,
    label: Option<String>,
    test_id: impl Into<String>,
) -> Value {
    json!({
        "category": entry.category().key(),
        "slug": data.slug(entry),
        "name": label.unwrap_or_else(|| data.name(entry).to_owned()),
        "trailName": data.name(entry),
        "testId": test_id.into(),
    })
}

fn plain_chip_json(label: impl Into<String>) -> Value {
    json!({
        "label": label.into(),
        "testId": Value::Null,
        "target": Value::Null,
    })
}

fn link_chip_json(
    data: &Data,
    entry: EntryRef,
    label: impl Into<String>,
    test_id: impl Into<String>,
) -> Value {
    json!({
        "label": label.into(),
        "testId": test_id.into(),
        "target": {
            "category": entry.category().key(),
            "slug": data.slug(entry),
            "name": data.name(entry),
        },
    })
}

fn item_chip_json(
    data: &Data,
    item: &super::entities::ItemRef,
    quantity: Option<u32>,
    prefix: &str,
) -> Value {
    let name = if item.name.trim().is_empty() {
        "未知物品".to_owned()
    } else {
        item.name.clone()
    };
    let label = quantity.map_or_else(|| name.clone(), |quantity| format!("{name} ×{quantity}"));
    match data.find_linked(Some(i64::from(item.id.get())), &item.name) {
        Some(target) => link_chip_json(
            data,
            target,
            label,
            format!("{prefix}-{}", data.slug(target)),
        ),
        None => plain_chip_json(label),
    }
}

fn stack_chips_json(
    data: &Data,
    stacks: &[super::entities::ItemStack],
    prefix: &str,
) -> Vec<Value> {
    stacks
        .iter()
        .map(|stack| item_chip_json(data, &stack.item, Some(stack.quantity), prefix))
        .collect()
}

fn cost_groups_json(
    data: &Data,
    groups: &[super::entities::AscensionCost],
    prefix: &str,
) -> Option<Vec<Value>> {
    if groups.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for step in groups {
        if step.materials.is_empty() {
            continue;
        }
        let chips = step
            .materials
            .iter()
            .map(|cost| {
                let target = data.by_good_key(cost.material.as_str());
                let name = target.map_or_else(
                    || "未知材料".to_owned(),
                    |entry| data.name(entry).to_owned(),
                );
                let label = format!("{name} ×{}", cost.quantity);
                if let Some(target) = target {
                    link_chip_json(
                        data,
                        target,
                        label,
                        format!("{prefix}{}-{}", step.phase, data.slug(target)),
                    )
                } else {
                    plain_chip_json(label)
                }
            })
            .collect::<Vec<_>>();
        out.push(json!({
            "phase": step.phase,
            "label": format!("{} 阶突破", step.phase),
            "chips": chips,
        }));
    }
    Some(out)
}

fn text_section_values(values: &[String]) -> Vec<String> {
    values
        .iter()
        .map(|value| value.trim())
        .filter(|value| readable(value) && !value.contains('{') && !value.contains("占位"))
        .map(str::to_owned)
        .collect()
}

#[expect(
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "one projection builder keeps the character trial, talents, costs and constellations together"
)]
fn character_detail(data: &Data, character: &Character, state: DetailState) -> Value {
    let caps = data.character_level_caps(character);
    let stats = if let Some(growth) = data.growth() {
        match calc::character_stats(
            character,
            growth,
            calc::CharacterTrial::new(state.level, state.phase),
        ) {
            Ok(stats) => {
                let specialized = stats.specialized.map_or_else(
                    || "—".to_owned(),
                    |specialized| {
                        format!(
                            "{} {}",
                            stat_label(specialized.stat),
                            value_text(specialized.value, is_percentage(specialized.stat))
                        )
                    },
                );
                json!({
                    "ok": true,
                    "hp": format!("{:.1}", stats.hp),
                    "attack": format!("{:.1}", stats.attack),
                    "defense": format!("{:.1}", stats.defense),
                    "critRate": value_text(stats.crit_rate, true),
                    "critDamage": value_text(stats.crit_damage, true),
                    "specialized": specialized,
                })
            }
            Err(error) => json!({ "ok": false, "error": error.to_string() }),
        }
    } else {
        json!({ "ok": false, "error": "游戏资料包缺少成长表" })
    };
    let Some(depot) = character.skill_depots().first().copied() else {
        return json!({
            "levelCaps": caps,
            "level": state.level,
            "phase": state.phase,
            "stats": stats,
            "talents": {
                "level": state.talent_level,
                "empty": true,
                "groups": [],
                "passives": [],
            },
            "ascension": cost_groups_json(data, &character.ascension_costs, "encyclopedia-material-link-ascend"),
            "constellations": [],
        });
    };
    let groups = calc::CombatTalent::ALL
        .iter()
        .map(|talent| {
            let skill = talent.skill(depot);
            let (rows, error) = match data.talent_rows(depot, *talent, state.talent_level) {
                Ok(rows) => (
                    rows.iter()
                        .map(|row| json!({"label": row.label, "value": row.value}))
                        .collect::<Vec<_>>(),
                    Value::Null,
                ),
                Err(error) => (Vec::new(), Value::String(error)),
            };
            json!({
                "name": skill.name,
                "description": player_blurb(&skill.description),
                "rows": rows,
                "error": error,
            })
        })
        .collect::<Vec<_>>();
    let passives = depot
        .passives
        .iter()
        .map(|passive| {
            json!({
                "name": passive.name,
                "description": player_blurb(&passive.description),
            })
        })
        .collect::<Vec<_>>();
    let constellations = character
        .skill_depots()
        .iter()
        .flat_map(|depot| depot.constellations.iter())
        .map(|constellation| {
            json!({
                "title": format!("{} 命 · {}", constellation.level, constellation.name),
                "description": player_blurb(&constellation.description),
            })
        })
        .collect::<Vec<_>>();
    json!({
        "levelCaps": caps,
        "level": state.level,
        "phase": state.phase,
        "stats": stats,
        "talents": {
            "level": state.talent_level,
            "empty": false,
            "groups": groups,
            "passives": passives,
        },
        "ascension": cost_groups_json(data, &character.ascension_costs, "encyclopedia-material-link-ascend"),
        "constellations": constellations,
    })
}

#[expect(
    clippy::similar_names,
    reason = "detail state and computed trial stats intentionally use concise names"
)]
fn weapon_detail(data: &Data, weapon: &super::entities::Weapon, state: DetailState) -> Value {
    let caps = data.weapon_level_caps(weapon);
    let stats = if let Some(growth) = data.growth() {
        match calc::weapon_stats(
            weapon,
            growth,
            calc::WeaponTrial::new(state.level, state.phase, state.rank),
        ) {
            Ok(stats) => {
                let secondary = stats.secondary.map_or_else(
                    || "—".to_owned(),
                    |secondary| {
                        format!(
                            "{} {}",
                            stat_label(secondary.stat),
                            value_text(secondary.value, is_percentage(secondary.stat))
                        )
                    },
                );
                json!({
                    "ok": true,
                    "attack": format!("{:.1}", stats.attack),
                    "secondary": secondary,
                })
            }
            Err(error) => json!({ "ok": false, "error": error.to_string() }),
        }
    } else {
        json!({ "ok": false, "error": "游戏资料包缺少成长表" })
    };
    let refinement = match data.weapon_refinement(weapon, state.rank) {
        Ok(passive) => json!({
            "ok": true,
            "description": player_blurb(&passive.description),
            "values": passive.values,
        }),
        Err(error) => json!({ "ok": false, "error": error }),
    };
    json!({
        "levelCaps": caps,
        "level": state.level,
        "phase": state.phase,
        "rank": state.rank,
        "stats": stats,
        "refinement": refinement,
        "ascension": cost_groups_json(data, &weapon.ascension_costs, "encyclopedia-material-link-ascend"),
    })
}

fn artifact_detail(data: &Data, entry: EntryRef, item: &super::entities::ArtifactSet) -> Value {
    let effects = json!([
        {
            "label": "1 件套",
            "value": item.one_piece_effect.as_deref().unwrap_or("暂无效果说明"),
        },
        {
            "label": "2 件套",
            "value": item.two_piece_effect.as_deref().unwrap_or("暂无效果说明"),
        },
        {
            "label": "4 件套",
            "value": item.four_piece_effect.as_deref().unwrap_or("暂无效果说明"),
        },
    ]);
    let pieces = [
        ("生之花", &item.pieces.flower),
        ("死之羽", &item.pieces.plume),
        ("时之沙", &item.pieces.sands),
        ("空之杯", &item.pieces.goblet),
        ("理之冠", &item.pieces.circlet),
    ]
    .into_iter()
    .filter(|(_, piece)| !piece.name.trim().is_empty())
    .map(|(label, piece)| {
        json!({
            "title": format!("{label} · {}", piece.name),
            "description": player_blurb(&piece.description),
        })
    })
    .collect::<Vec<_>>();
    let mut domains = data.artifact_domains(entry);
    domains.dedup();
    let domains = domains
        .into_iter()
        .map(|target| {
            link_json(
                data,
                target,
                None,
                format!("encyclopedia-link-domains-{}", data.slug(target)),
            )
        })
        .collect::<Vec<_>>();
    json!({
        "effects": effects,
        "pieces": pieces,
        "domains": domains,
    })
}

fn paged_links_json(data: &Data, entries: &[EntryRef], prefix: &str, page: u32) -> Value {
    let total = entries.len();
    let page_count = total.div_ceil(LINK_PAGE_SIZE);
    let current = if page_count == 0 {
        0
    } else {
        usize::try_from(page).unwrap_or(0).min(page_count - 1)
    };
    let start = current.saturating_mul(LINK_PAGE_SIZE);
    let end = (start + LINK_PAGE_SIZE).min(total);
    let links = entries
        .get(start..end)
        .unwrap_or(&[])
        .iter()
        .map(|&target| {
            link_json(
                data,
                target,
                None,
                format!("encyclopedia-link-{prefix}-{}", data.slug(target)),
            )
        })
        .collect::<Vec<_>>();
    json!({
        "total": total,
        "page": current,
        "pageSize": LINK_PAGE_SIZE,
        "pageCount": page_count,
        "entries": links,
    })
}

fn material_detail(
    data: &Data,
    entry: EntryRef,
    item: &super::entities::Material,
    character_page: u32,
    weapon_page: u32,
) -> Value {
    let sources = text_section_values(&item.sources);
    let domain = match &item.drop_domain {
        Some(domain) => {
            let target = data
                .by_internal_id(Category::Domains, i64::from(domain.id.get()))
                .or_else(|| data.find_name(Category::Domains, &domain.name));
            let days = if item.days_of_week.is_empty() {
                None
            } else {
                Some(format!("开放日：{}", item.days_of_week.join(" · ")))
            };
            match target {
                Some(target) => json!({
                    "has": true,
                    "link": link_json(
                        data,
                        target,
                        None,
                        format!("encyclopedia-link-domains-{}", data.slug(target)),
                    ),
                    "name": target_name(data, target),
                    "days": days,
                }),
                None => json!({
                    "has": true,
                    "link": Value::Null,
                    "name": domain.name,
                    "days": days,
                }),
            }
        }
        None => json!({ "has": false }),
    };
    let recipe = data
        .catalog()
        .crafts
        .iter()
        .position(|craft| craft.name == item.name)
        .and_then(|index| {
            data.craft(EntryRef {
                category: Category::Crafts,
                index,
            })
        })
        .map_or_else(
            || json!({ "has": false }),
            |craft| {
                json!({
                    "has": true,
                    "moraLine": format!("消耗 {} 摩拉", craft.mora_cost),
                    "chips": stack_chips_json(data, &craft.recipe, "encyclopedia-craft-recipe"),
                })
            },
        );
    let users = data.material_users(entry);
    json!({
        "sources": sources,
        "domain": domain,
        "recipe": recipe,
        "users": {
            "empty": users.characters.is_empty() && users.weapons.is_empty(),
            "characters": paged_links_json(data, &users.characters, "characters", character_page),
            "weapons": paged_links_json(data, &users.weapons, "weapons", weapon_page),
        },
    })
}

fn target_name(data: &Data, entry: EntryRef) -> String {
    data.name(entry).to_owned()
}

fn domain_detail(data: &Data, item: &super::entities::Domain) -> Value {
    let open_days = if item.days_of_week.is_empty() {
        Value::Null
    } else {
        Value::String(format!("开放日：{}", item.days_of_week.join(" · ")))
    };
    let recommended = if item.recommended_elements.is_empty() {
        Value::Null
    } else {
        let elements = item
            .recommended_elements
            .iter()
            .map(|element| element_label(*element))
            .collect::<Vec<_>>()
            .join(" · ");
        Value::String(format!("推荐元素：{elements}"))
    };
    let meta_line = format!(
        "{} · 推荐等级 {} · 解锁等级 {} · 入口 {}",
        domain_type_label(item.domain_type),
        item.recommended_level,
        item.unlock_rank,
        item.entrance
    );
    let rewards = item
        .rewards
        .iter()
        .map(|reward| item_chip_json(data, &reward.item, None, "encyclopedia-detail-drops"))
        .collect::<Vec<_>>();
    let monsters = item
        .monsters
        .iter()
        .map(|monster| {
            if let Some(target) = data.find_name(Category::Enemies, &monster.name) {
                link_chip_json(
                    data,
                    target,
                    monster.name.clone(),
                    format!("encyclopedia-link-enemies-{}", data.slug(target)),
                )
            } else {
                plain_chip_json(monster.name.clone())
            }
        })
        .collect::<Vec<_>>();
    json!({
        "openDays": open_days,
        "recommended": recommended,
        "metaLine": meta_line,
        "rewards": rewards,
        "monsters": monsters,
        "disorder": text_section_values(&item.disorder),
    })
}

fn enemy_detail(data: &Data, item: &super::entities::Enemy) -> Value {
    let special_names = text_section_values(&item.special_names);
    let investigation = text_section_values(std::slice::from_ref(&item.investigation));
    let rewards = item
        .rewards
        .iter()
        .map(|reward| item_chip_json(data, &reward.item, None, "encyclopedia-detail-drops"))
        .collect::<Vec<_>>();
    json!({
        "typeLabel": enemy_type_label(item.enemy_type),
        "categoryLine": format!("分类：{}", item.category),
        "specialNames": special_names,
        "investigation": investigation,
        "rewards": rewards,
    })
}

fn food_detail(data: &Data, item: &super::entities::Food) -> Value {
    let variants = item.variants.as_ref().map(|variants| {
        [
            ("奇怪的品质", &variants.suspicious),
            ("普通的品质", &variants.normal),
            ("美味的品质", &variants.delicious),
        ]
        .into_iter()
        .map(|(label, variant)| {
            json!({
                "label": label,
                "effect": variant.effect,
                "description": player_blurb(&variant.description),
            })
        })
        .collect::<Vec<_>>()
    });
    let base_dish = item
        .base_dish
        .as_ref()
        .map(|base| format!("基础料理：{}", base.name));
    let special_character = item
        .character
        .as_ref()
        .map(|character| format!("特色料理：{}", character.name));
    json!({
        "effect": item.effect,
        "variants": variants,
        "baseDish": base_dish,
        "specialCharacter": special_character,
        "ingredients": stack_chips_json(data, &item.ingredients, "encyclopedia-food-ingredient"),
    })
}

fn craft_detail(data: &Data, item: &Craft) -> Value {
    let alternatives = item
        .alternative_recipes
        .iter()
        .enumerate()
        .map(|(index, alternative)| {
            json!({
                "title": format!("替代配方 {}", index + 1),
                "chips": stack_chips_json(
                    data,
                    alternative,
                    &format!("encyclopedia-craft-alternative-{index}"),
                ),
            })
        })
        .collect::<Vec<_>>();
    let product = data
        .find_name(Category::Materials, &item.name)
        .map(|target| {
            link_json(
                data,
                target,
                None,
                format!("encyclopedia-link-materials-{}", data.slug(target)),
            )
        });
    json!({
        "resultCountLine": format!("产出数量：{}", item.result_count),
        "moraLine": format!("消耗 {} 摩拉", item.mora_cost),
        "chips": stack_chips_json(data, &item.recipe, "encyclopedia-craft-recipe"),
        "alternatives": alternatives,
        "product": product,
    })
}

fn achievement_detail(data: &Data, item: &super::entities::Achievement) -> Value {
    let group = data
        .by_internal_id(Category::AchievementGroups, i64::from(item.group.get()))
        .map(|group| {
            link_json(
                data,
                group,
                None,
                format!("encyclopedia-link-achievement-groups-{}", data.slug(group)),
            )
        });
    json!({
        "group": group,
        "rewardLine": format!("完成奖励：{} 原石", item.reward),
        "hidden": item.hidden,
        "stageLine": format!(
            "阶段 {} · 目标 {} · {} 版本",
            item.stage.number, item.stage.target, item.version
        ),
    })
}

fn achievement_group_detail(
    data: &Data,
    entry: EntryRef,
    item: &super::entities::AchievementGroup,
    member_page: u32,
) -> Value {
    let members = data.achievement_group_members(entry);
    let members = paged_links_json(data, &members, "achievements", member_page);
    let reward = item
        .reward
        .as_ref()
        .map(|reward| format!("合辑奖励：{}", reward.name));
    json!({
        "members": members,
        "rewardLine": reward,
    })
}

fn value_text(value: f64, percent: bool) -> String {
    if percent {
        format!("{:.1}%", value * 100.0)
    } else {
        format!("{value:.1}")
    }
}

const fn is_percentage(stat: StatKey) -> bool {
    !matches!(
        stat,
        StatKey::Hp | StatKey::Atk | StatKey::Def | StatKey::ElementalMastery
    )
}

const fn element_label(element: super::entities::Element) -> &'static str {
    match element {
        super::entities::Element::Pyro => "火",
        super::entities::Element::Hydro => "水",
        super::entities::Element::Anemo => "风",
        super::entities::Element::Electro => "雷",
        super::entities::Element::Dendro => "草",
        super::entities::Element::Cryo => "冰",
        super::entities::Element::Geo => "岩",
    }
}

const fn weapon_type_label(weapon_type: super::entities::WeaponType) -> &'static str {
    match weapon_type {
        super::entities::WeaponType::Sword => "单手剑",
        super::entities::WeaponType::Claymore => "双手剑",
        super::entities::WeaponType::Polearm => "长柄武器",
        super::entities::WeaponType::Bow => "弓",
        super::entities::WeaponType::Catalyst => "法器",
    }
}

const fn domain_type_label(domain_type: super::entities::DomainType) -> &'static str {
    match domain_type {
        super::entities::DomainType::Artifact => "圣遗物秘境",
        super::entities::DomainType::CharacterTalent => "天赋秘境",
        super::entities::DomainType::WeaponAscension => "武器突破秘境",
    }
}

const fn enemy_type_label(enemy_type: super::entities::EnemyType) -> &'static str {
    match enemy_type {
        super::entities::EnemyType::Common => "普通",
        super::entities::EnemyType::Elite => "精英",
        super::entities::EnemyType::Boss => "首领",
    }
}

const fn stat_label(stat: StatKey) -> &'static str {
    match stat {
        StatKey::Hp | StatKey::HpPercent => "生命值",
        StatKey::Atk | StatKey::AtkPercent => "攻击力",
        StatKey::Def | StatKey::DefPercent => "防御力",
        StatKey::ElementalMastery => "元素精通",
        StatKey::EnergyRecharge => "元素充能效率",
        StatKey::CritRate => "暴击率",
        StatKey::CritDamage => "暴击伤害",
        StatKey::HealingBonus => "治疗加成",
        StatKey::PhysicalDamageBonus => "物理伤害加成",
        StatKey::AnemoDamageBonus => "风元素伤害加成",
        StatKey::GeoDamageBonus => "岩元素伤害加成",
        StatKey::ElectroDamageBonus => "雷元素伤害加成",
        StatKey::HydroDamageBonus => "水元素伤害加成",
        StatKey::PyroDamageBonus => "火元素伤害加成",
        StatKey::CryoDamageBonus => "冰元素伤害加成",
        StatKey::DendroDamageBonus => "草元素伤害加成",
    }
}

#[expect(
    dead_code,
    reason = "keeps the bridge filter surface symmetrical with the legacy view"
)]
fn filters_are_active(filters: &Filters) -> bool {
    filters.is_active()
}
