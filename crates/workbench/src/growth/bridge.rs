//! Lightweight growth-plan projections and calculations consumed by the TSX page.
//!
//! Shared page-window projections follow `docs/architecture/reactive-bridge.md`;
//! the independent `NativeGrowth` domain bridge and cache keys follow
//! `docs/architecture/profile-domain.md`.
//!
//! The catalog, per-level requirement math, stock comparison and persistence all
//! remain in Rust; TSX receives only computed display rows and link identities.

use super::{CapturedStock, Catalog, Experience, Item, Kind, Plan, Progress, requirements, store};
use crate::encyclopedia::{Data, EntryRef};
use crate::error_text::{danger, local_db};
use crate::local_db::LocalDb;
use crate::page_window::PageWindow;
use crate::profile::cache::GrowthDashboardKey;
use crate::profile_bridge::ProfileBridge;
use crate::role_data::RoleDataChanges;
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

const PAGE_SIZE: usize = 8;
const PROGRESS_FIELDS: [(&str, &str); 5] = [
    ("level", "等级"),
    ("phase", "突破阶段"),
    ("normal", "普通攻击"),
    ("skill", "元素战技"),
    ("burst", "元素爆发"),
];
thread_local! {
    static CHARACTER_CATALOG: RefCell<Option<(usize, Rc<Catalog>)>> = const { RefCell::new(None) };
    static WEAPON_CATALOG: RefCell<Option<(usize, Rc<Catalog>)>> = const { RefCell::new(None) };
}

fn field_prefix(kind: Kind) -> &'static str {
    match kind {
        Kind::Character => "growth",
        Kind::Weapon => "weapon-growth",
    }
}

fn kind_from_key(key: &str) -> Result<Kind, String> {
    match key {
        "character" => Ok(Kind::Character),
        "weapon" => Ok(Kind::Weapon),
        _ => Err("未知养成计划类型".into()),
    }
}

fn catalog(kind: Kind, data: &Data) -> Rc<Catalog> {
    let key = std::ptr::from_ref(data) as usize;
    let slot = match kind {
        Kind::Character => &CHARACTER_CATALOG,
        Kind::Weapon => &WEAPON_CATALOG,
    };
    slot.with(|cache| {
        if let Some((cached_key, cached)) = cache.borrow().as_ref()
            && *cached_key == key
        {
            return Rc::clone(cached);
        }
        let built = Rc::new(Catalog::from_data(data, kind));
        *cache.borrow_mut() = Some((key, Rc::clone(&built)));
        built
    })
}

fn field_labels(kind: Kind) -> &'static [(&'static str, &'static str)] {
    &PROGRESS_FIELDS[..if kind == Kind::Character { 5 } else { 2 }]
}

fn parse_fields(value: Option<&Value>, kind: Kind) -> [String; 5] {
    let mut fields = std::array::from_fn(|_| String::new());
    let Some(items) = value.and_then(Value::as_array) else {
        return fields;
    };
    for (index, (slot, item)) in fields.iter_mut().zip(items).enumerate() {
        if index >= field_labels(kind).len() {
            break;
        }
        item.as_str().unwrap_or_default().clone_into(slot);
    }
    fields
}

fn parse_progress(kind: Kind, state: &str, fields: &[String; 5]) -> Result<Progress, String> {
    let mut numbers = [0; 5];
    for ((number, value), (_, label)) in numbers.iter_mut().zip(fields).zip(field_labels(kind)) {
        *number = value
            .trim()
            .parse()
            .map_err(|_| format!("请为{state}{label}输入有效整数"))?;
    }
    let [level, phase, normal, skill, burst] = numbers;
    Ok(Progress {
        level,
        phase,
        talents: (kind == Kind::Character).then_some([normal, skill, burst]),
    })
}

fn display_progress(state: Progress) -> [String; 5] {
    let [normal, skill, burst] = state.talents.unwrap_or_default();
    [state.level, state.phase, normal, skill, burst].map(|number| number.to_string())
}

fn item_plan(item: &Item) -> Plan {
    Plan::new(item)
}

/// Lists saved plans for the active UID in catalog order.
pub(crate) fn saved_plans(db: &LocalDb, data: &Data, uid: &str, kind_key: &str) -> Value {
    let kind = match kind_from_key(kind_key) {
        Ok(kind) => kind,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let catalog = catalog(kind, data);
    let plans = match store::load(db, uid, kind) {
        Ok(saved) => saved.plans,
        Err(error) => {
            return json!({
                "ok": false,
                "error": danger(error).message().to_owned(),
            });
        }
    };
    let items = catalog
        .items
        .iter()
        .filter_map(|item| {
            let plan = plans.get(&item.key)?;
            Some(json!({
                "key": item.key,
                "name": item.name,
                "currentLevel": plan.current.level,
                "targetLevel": plan.target.level,
                "label": format!(
                    "查看{}的计划（等级 {} → {}）",
                    item.name, plan.current.level, plan.target.level
                ),
                "testId": format!(
                    "growth-plan-{}-{}",
                    field_prefix(kind),
                    item.key
                ),
            }))
        })
        .collect::<Vec<_>>();
    json!({
        "ok": true,
        "kind": kind_key,
        "subject": kind.subject(),
        "prefix": field_prefix(kind),
        "uid": uid,
        "pageSize": PAGE_SIZE,
        "items": items,
        "total": items.len(),
    })
}

fn search_icon_json(data: &Data, kind: Kind, key: &str) -> Value {
    let category = match kind {
        Kind::Character => crate::encyclopedia::Category::Characters,
        Kind::Weapon => crate::encyclopedia::Category::Weapons,
    };
    let Some(entry) = crate::item_icon::resolve_item_entry(data, category, key) else {
        return Value::Null;
    };
    let Some(good_key) = crate::item_icon::entry_good_key(data, entry) else {
        return Value::Null;
    };
    let icon_kind = match kind {
        Kind::Character => "character",
        Kind::Weapon => "weapon",
    };
    let rarity = data
        .rarity(entry)
        .map(crate::encyclopedia::entities::Rarity::value);
    json!({
        "kind": icon_kind,
        "key": good_key,
        "rarity": rarity,
    })
}

/// Filters the catalog by keyword and returns one picker page.
pub(crate) fn search(data: &Data, kind_key: &str, query: &str, page: usize) -> Value {
    let kind = match kind_from_key(kind_key) {
        Ok(kind) => kind,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let catalog = catalog(kind, data);
    let keyword = query.trim();
    let matches = catalog
        .items
        .iter()
        .filter(|item| {
            keyword.is_empty() || item.name.contains(keyword) || item.key.contains(keyword)
        })
        .collect::<Vec<_>>();
    let total = matches.len();
    let window = PageWindow::new(total, PAGE_SIZE, page);
    let page = window.index;
    let pages = window.pages;
    let items = window
        .slice(&matches)
        .iter()
        .map(|item| {
            json!({
                "key": item.key,
                "name": item.name,
                "label": format!("规划{}", item.name),
                "icon": search_icon_json(data, kind, &item.key),
            })
        })
        .collect::<Vec<_>>();
    json!({
        "ok": true,
        "kind": kind_key,
        "subject": kind.subject(),
        "prefix": field_prefix(kind),
        "query": query,
        "page": page,
        "pageCount": pages,
        "total": total,
        "items": items,
    })
}

/// Returns one item's editor metadata and initial input values.
pub(crate) fn editor(db: &LocalDb, data: &Data, uid: &str, kind_key: &str, key: &str) -> Value {
    let kind = match kind_from_key(kind_key) {
        Ok(kind) => kind,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let catalog = catalog(kind, data);
    let Some(item) = catalog.items.iter().find(|item| item.key == key) else {
        return json!({ "ok": false, "error": "未找到对应的养成项目" });
    };
    let saved = match store::load(db, uid, kind) {
        Ok(saved) => saved.plans.get(key).copied(),
        Err(error) => {
            return json!({
                "ok": false,
                "error": danger(error).message().to_owned(),
            });
        }
    };
    let plan = saved.unwrap_or_else(|| item_plan(item));
    json!({
        "ok": true,
        "kind": kind_key,
        "key": item.key,
        "name": item.name,
        "description": "",
        "current": display_progress(plan.current),
        "target": display_progress(plan.target),
        "fieldKeys": field_labels(kind).iter().map(|(key, _)| *key).collect::<Vec<_>>(),
        "fieldLabels": field_labels(kind).iter().map(|(_, label)| *label).collect::<Vec<_>>(),
    })
}

fn stock_quantity(stock: Option<&CapturedStock>, id: i32) -> u32 {
    stock.map_or(0, |stock| stock.quantity(id))
}

fn link_json(data: &Data, id: i32, name: &str, target: EntryRef) -> Value {
    json!({
        "category": target.category().key(),
        "slug": data.slug(target),
        "name": data.name(target),
        "linkLabel": format!("查看{name}资料"),
        "testId": format!("growth-material-link-{id}"),
    })
}

fn material_entity(data: &Data, id: i32) -> Option<&crate::encyclopedia::entities::Material> {
    data.catalog()
        .materials
        .iter()
        .find(|material| i64::from(material.id.get()) == i64::from(id))
}

fn material_icon_json(data: &Data, id: i32) -> Value {
    material_entity(data, id).map_or(Value::Null, |material| {
        json!({
            "kind": "item",
            "key": material.key.as_str(),
            "rarity": material.rarity.value(),
        })
    })
}

fn material_rarity(data: &Data, id: i32) -> u8 {
    material_entity(data, id).map_or(3, |material| material.rarity.value())
}

fn craft_conversion_json(
    data: &Data,
    stock: Option<&CapturedStock>,
    target_id: i32,
    target_name: &str,
    target_available: u32,
    shortfall: u32,
) -> Option<Value> {
    if shortfall == 0 {
        return None;
    }
    let target = material_entity(data, target_id)?;
    let craft = data
        .catalog()
        .crafts
        .iter()
        .find(|craft| craft.name == target.name && craft.result_count > 0)
        .or_else(|| {
            data.catalog()
                .crafts
                .iter()
                .find(|craft| craft.name == target_name && craft.result_count > 0)
        })?;
    let recipe = craft.recipe.first()?;
    let source_id = i32::try_from(recipe.item.id.get()).ok()?;
    if source_id == target_id {
        return None;
    }
    let consume_one = recipe.quantity.max(1);
    let yield_one = craft.result_count.max(1);
    let crafts_needed = shortfall.div_ceil(yield_one);
    let consume = crafts_needed.saturating_mul(consume_one);
    let yield_count = crafts_needed.saturating_mul(yield_one);
    let source_have = stock_quantity(stock, source_id);
    let possible_crafts = source_have / consume_one;
    let possible_yield = possible_crafts.saturating_mul(yield_one);
    let enough = possible_yield >= shortfall;
    let remaining = shortfall.saturating_sub(possible_yield);
    let combined_have = target_available.saturating_add(possible_yield);
    let source_name = data
        .catalog()
        .materials
        .iter()
        .find(|material| i64::from(material.id.get()) == i64::from(source_id))
        .map_or_else(|| "低阶材料".to_owned(), |material| material.name.clone());
    let detail = if enough {
        format!(
            "合成 ×{consume} → ×{yield_count}，背包共有 {combined_have} 个{target_name}，合成后已足够"
        )
    } else {
        format!(
            "合成 ×{consume} → ×{yield_count}，背包共有 {source_have} 个{source_name}，合成后仍缺 {remaining}"
        )
    };
    Some(json!({
        "sourceId": source_id,
        "sourceKey": material_entity(data, source_id).map(|material| material.key.as_str().to_owned()),
        "sourceName": source_name,
        "sourceHave": source_have,
        "sourceIcon": material_icon_json(data, source_id),
        "sourceRarity": material_rarity(data, source_id),
        "consume": consume,
        "yield": yield_count,
        "moraCost": crafts_needed.saturating_mul(craft.mora_cost),
        "combinedHave": combined_have,
        "enough": enough,
        "gapAfterCraft": remaining,
        "detail": detail,
    }))
}

fn material_row_json(data: &Data, stock: Option<&CapturedStock>, id: i32, amount: u32) -> Value {
    let name = material_entity(data, id)
        .map_or_else(|| "未知材料".to_owned(), |material| material.name.clone());
    let available = stock_quantity(stock, id);
    let shortfall = amount.saturating_sub(available);
    let conversion = craft_conversion_json(data, stock, id, &name, available, shortfall);
    let crafted = conversion
        .as_ref()
        .and_then(|value| value.get("enough").and_then(Value::as_bool))
        .unwrap_or(false);
    let gap_after_craft = conversion
        .as_ref()
        .and_then(|value| value.get("gapAfterCraft").and_then(Value::as_u64))
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(shortfall);
    let link = (gap_after_craft > 0)
        .then(|| data.find_linked(Some(i64::from(id)), &name))
        .flatten()
        .map(|target| link_json(data, id, &name, target));
    json!({
        "id": id,
        "name": name,
        "testId": format!("growth-material-{id}"),
        "line": format!(
            "{name} · 需求 {amount} · 库存 {available} · 缺口 {shortfall}"
        ),
        "needed": amount,
        "available": available,
        "shortfall": shortfall,
        "crafted": crafted,
        "gapAfterCraft": gap_after_craft,
        "craft": conversion,
        "icon": material_icon_json(data, id),
        "rarity": material_rarity(data, id),
        "link": link,
    })
}

fn stock_json(db: &LocalDb, uid: &str, data: &Data) -> (Value, Option<CapturedStock>) {
    match CapturedStock::load(db, uid, data) {
        Ok(Some(stock)) => {
            let time = crate::profile::snapshot_time_from_raw(&stock.captured_at);
            let captured = time.as_ref().map_or_else(
                || {
                    format!(
                        "材料快照采集时间：{}",
                        crate::inventory::archive::CaptureTime::format_display(&stock.captured_at)
                    )
                },
                |time| format!("{} · {}", time.display, time.relative),
            );
            let stale = time.as_ref().is_some_and(|time| time.stale);
            (
                json!({
                    "state": "available",
                    "sourceLabel": "库存来源",
                    "sourceValue": "最新材料快照",
                    "capturedLabel": "采集时间",
                    "capturedValue": captured,
                    "stale": stale,
                    "staleLabel": "数据已过期",
                }),
                Some(stock),
            )
        }
        Ok(None) => (
            json!({
                "state": "empty",
                "sourceLabel": "库存来源",
                "sourceValue": "最新材料快照",
                "emptyTitle": "当前 UID 暂无可用的材料快照",
                "emptyHint": "",
                "actionLabel": "前往背包仓库",
            }),
            None,
        ),
        Err(error) => (
            json!({
                "state": "error",
                "sourceLabel": "库存来源",
                "sourceValue": "最新材料快照",
                "error": danger(format!(
                    "无法读取材料快照：{}",
                    local_db(&error)
                ))
                .message()
                .to_owned(),
            }),
            None,
        ),
    }
}

/// Computes requirement rows, stock comparison and link targets for one draft.
pub(crate) fn preview(db: &LocalDb, data: &Data, uid: &str, request: &Value) -> Value {
    let (stock_value, stock) = stock_json(db, uid, data);
    preview_with_stock(db, data, uid, request, &stock_value, stock.as_ref())
}

fn preview_with_stock(
    _db: &LocalDb,
    data: &Data,
    _uid: &str,
    request: &Value,
    stock_value: &Value,
    stock: Option<&CapturedStock>,
) -> Value {
    let kind_key = request
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("character");
    let kind = match kind_from_key(kind_key) {
        Ok(kind) => kind,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let Some(item_key) = request.get("itemKey").and_then(Value::as_str) else {
        return json!({ "ok": false, "error": "未找到对应的养成项目" });
    };
    let catalog = catalog(kind, data);
    let Some(item) = catalog.items.iter().find(|item| item.key == item_key) else {
        return json!({ "ok": false, "error": "未找到对应的养成项目" });
    };
    let parsed = parse_progress(kind, "当前", &parse_fields(request.get("current"), kind))
        .and_then(|current| {
            Ok(Plan {
                current,
                target: parse_progress(kind, "目标", &parse_fields(request.get("target"), kind))?,
            })
        })
        .and_then(|plan| requirements(&catalog, item, plan));
    let needed = match parsed {
        Ok(needed) => needed,
        Err(error) => {
            return json!({
                "ok": true,
                "error": danger(&error).message().to_owned(),
                "stock": stock_value,
                "materials": [],
                "noMaterials": false,
                "experience": null,
            });
        }
    };
    let rows = needed
        .materials
        .iter()
        .map(|(&id, &amount)| material_row_json(data, stock, id, amount))
        .collect::<Vec<_>>();
    let remaining_gap = rows
        .iter()
        .filter_map(|row| row.get("gapAfterCraft").and_then(Value::as_u64))
        .sum::<u64>();
    let no_materials = rows.is_empty();
    let experience = (needed.experience.needed > 0)
        .then(|| experience_json(kind, data, needed.experience, stock));
    let experience_shortfall = experience
        .as_ref()
        .and_then(|value| value.get("shortfall").and_then(Value::as_u64))
        .unwrap_or(0);
    json!({
        "ok": true,
        "error": null,
        "stock": stock_value,
        "materials": rows,
        "noMaterials": no_materials,
        "experience": experience,
        "remainingGap": remaining_gap,
        "experienceShortfall": experience_shortfall,
        "upgradeable": remaining_gap == 0 && experience_shortfall == 0,
    })
}

fn experience_json(
    kind: Kind,
    data: &Data,
    experience: Experience,
    stock: Option<&CapturedStock>,
) -> Value {
    let (label, unit) = match kind {
        Kind::Character => ("经验书", "本"),
        Kind::Weapon => ("强化矿", "个"),
    };
    let materials = kind.experience_materials();
    let shortfall = experience
        .shortfall(materials, |id| Ok(stock_quantity(stock, id)))
        .unwrap_or_default();
    let missing = shortfall > 0;
    let rows = materials
        .iter()
        .map(|&(id, name, exp)| {
            let available = stock_quantity(stock, id);
            let link = (missing)
                .then(|| data.find_linked(Some(i64::from(id)), name))
                .flatten()
                .map(|target| link_json(data, id, name, target));
            json!({
                "id": id,
                "name": name,
                "testId": format!("growth-experience-{id}"),
                "line": format!("{name}（每{unit} {exp}） · 库存 {available}"),
                "available": available,
                "icon": material_icon_json(data, id),
                "rarity": material_rarity(data, id),
                "link": link,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "shortfall": shortfall,
        "properties": [
            {
                "label": "升级经验",
                "value": format!("{}经验 · 需求 {}", kind.subject(), experience.needed),
            },
            {
                "label": "折算估算",
                "value": format!("{label}折算 · 需求 {} · 缺口 {shortfall}", experience.rounded),
            },
        ],
        "instruction": "",
        "rows": rows,
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "one dashboard projection aggregates saved plans, today's domains and multi-plan material gaps"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "one dashboard pass receives shared stock projection alongside the requested kind"
)]
fn dashboard_project(
    db: &LocalDb,
    data: &Data,
    uid: &str,
    kind: Kind,
    kind_key: &str,
    summary: &mut std::collections::BTreeMap<i32, (u32, u32, bool, bool)>,
    stock_value: &Value,
    stock: Option<&CapturedStock>,
) -> Result<(Vec<Value>, Vec<Value>), String> {
    let catalog = catalog(kind, data);
    let saved = store::load(db, uid, kind)?;
    let mut plans = Vec::new();
    let mut upgradeable = Vec::new();
    for item in &catalog.items {
        let Some(plan) = saved.plans.get(&item.key) else {
            continue;
        };
        let current = display_progress(plan.current);
        let target = display_progress(plan.target);
        let preview_request = json!({
            "kind": kind_key,
            "itemKey": item.key,
            "current": current,
            "target": target,
        });
        let preview_value = preview_with_stock(db, data, uid, &preview_request, stock_value, stock);
        let materials = preview_value
            .get("materials")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for row in &materials {
            if let Some(id) = row.get("id").and_then(Value::as_i64) {
                let Ok(id) = i32::try_from(id) else {
                    continue;
                };
                let needed = u32::try_from(row.get("needed").and_then(Value::as_u64).unwrap_or(0))
                    .unwrap_or(0);
                let available =
                    u32::try_from(row.get("available").and_then(Value::as_u64).unwrap_or(0))
                        .unwrap_or(0);
                let after = row
                    .get("gapAfterCraft")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let crafted = row.get("crafted").and_then(Value::as_bool).unwrap_or(false);
                let entry = summary.entry(id).or_insert((0, 0, false, false));
                entry.0 = entry.0.saturating_add(needed);
                entry.1 = entry.1.max(available);
                entry.2 |= crafted;
                entry.3 |= after > 0;
            }
        }
        if let Some(experience) = preview_value.get("experience").and_then(Value::as_object) {
            for row in experience
                .get("rows")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(id) = row.get("id").and_then(Value::as_i64) {
                    let Ok(id) = i32::try_from(id) else {
                        continue;
                    };
                    let available =
                        u32::try_from(row.get("available").and_then(Value::as_u64).unwrap_or(0))
                            .unwrap_or(0);
                    let entry = summary.entry(id).or_insert((0, 0, false, false));
                    entry.1 = entry.1.max(available);
                }
            }
        }
        let ready = preview_value
            .get("upgradeable")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let progress_line = if plan.current.level != plan.target.level {
            format!("等级 {} → {}", plan.current.level, plan.target.level)
        } else if let (Some(current), Some(target)) = (plan.current.talents, plan.target.talents)
            && current != target
        {
            format!(
                "天赋 {}/{}/{} → {}/{}/{}",
                current[0], current[1], current[2], target[0], target[1], target[2]
            )
        } else {
            "已完成目标".to_owned()
        };
        let icon = if kind == Kind::Character {
            let key =
                item.key.parse::<i64>().ok().and_then(|id| {
                    data.by_internal_id(crate::encyclopedia::Category::Characters, id)
                });
            match key {
                Some(entry) => {
                    let good_key = data.character(entry).map_or_else(
                        || item.key.clone(),
                        |character| character.key.as_str().to_owned(),
                    );
                    json!({
                        "kind": "character",
                        "key": good_key,
                        "configId": Value::Null,
                        "rarity": data.rarity(entry).map(crate::encyclopedia::entities::Rarity::value),
                    })
                }
                None => Value::Null,
            }
        } else {
            let key = item
                .key
                .parse::<i64>()
                .ok()
                .and_then(|id| data.by_internal_id(crate::encyclopedia::Category::Weapons, id));
            match key {
                Some(entry) => {
                    let good_key = data
                        .weapon(entry)
                        .map_or_else(|| item.key.clone(), |weapon| weapon.key.as_str().to_owned());
                    json!({
                        "kind": "weapon",
                        "key": good_key,
                        "rarity": data.rarity(entry).map(crate::encyclopedia::entities::Rarity::value),
                    })
                }
                None => Value::Null,
            }
        };
        let row = json!({
            "kind": kind_key,
            "key": item.key,
            "name": item.name,
            "icon": icon,
            "current": current,
            "target": target,
            "currentLine": progress_line,
            "ready": ready,
            "materials": materials,
            "experience": preview_value.get("experience").cloned().unwrap_or(Value::Null),
            "remainingGap": preview_value.get("remainingGap").cloned().unwrap_or(Value::Null),
            "experienceShortfall": preview_value.get("experienceShortfall").cloned().unwrap_or(Value::Null),
            "stock": preview_value.get("stock").cloned().unwrap_or(Value::Null),
            "previewError": preview_value.get("error").cloned().unwrap_or(Value::Null),
        });
        if ready {
            upgradeable.push(json!({
                "kind": kind_key,
                "key": item.key,
                "name": item.name,
                "icon": row.get("icon").cloned().unwrap_or(Value::Null),
                "line": progress_line,
            }));
        }
        plans.push(row);
    }
    Ok((plans, upgradeable))
}

/// Builds the complete growth dashboard projection for the TSX growth tab.
#[expect(
    clippy::too_many_lines,
    reason = "one dashboard projection aggregates saved plans, today's domains and multi-plan material gaps"
)]
pub(crate) fn dashboard(db: &LocalDb, data: &Data, uid: &str) -> Value {
    use chrono::{Datelike, Local};
    if uid.trim().is_empty() {
        return json!({ "ok": true, "uid": null, "plans": { "character": [], "weapon": [] }, "summary": { "rows": [] }, "upgradeable": [], "today": { "weekday": 0, "weekdays": [], "open": [] } });
    }
    let (stock_value, stock) = stock_json(db, uid, data);
    let mut summary = std::collections::BTreeMap::new();
    let (character_plans, mut upgradeable) = match dashboard_project(
        db,
        data,
        uid,
        Kind::Character,
        "character",
        &mut summary,
        &stock_value,
        stock.as_ref(),
    ) {
        Ok(result) => result,
        Err(error) => return json!({ "ok": false, "error": danger(&error).message() }),
    };
    let (weapon_plans, weapon_upgradeable) = match dashboard_project(
        db,
        data,
        uid,
        Kind::Weapon,
        "weapon",
        &mut summary,
        &stock_value,
        stock.as_ref(),
    ) {
        Ok(result) => result,
        Err(error) => return json!({ "ok": false, "error": danger(&error).message() }),
    };
    upgradeable.extend(weapon_upgradeable);
    let today_index = Local::now().weekday().num_days_from_monday();
    let weekday_labels = [
        ("一", "周一"),
        ("二", "周二"),
        ("三", "周三"),
        ("四", "周四"),
        ("五", "周五"),
        ("六", "周六"),
        ("日", "周日"),
    ];
    let weekdays: Vec<Value> = weekday_labels
        .iter()
        .enumerate()
        .map(|(index, (short, full))| {
            json!({
                "index": u32::try_from(index).unwrap_or(0),
                "label": short,
                "full": full,
                "today": u32::try_from(index).unwrap_or(0) == today_index,
            })
        })
        .collect();
    let today_open = weekday_labels
        .get(today_index as usize)
        .map_or("", |(_, full)| *full);
    let summary_rows: Vec<Value> = summary
        .iter()
        .map(|(&id, &(needed, available, crafted, has_gap))| {
            let name = material_entity(data, id).map_or_else(
                || "未知材料".to_owned(),
                |material| material.name.clone(),
            );
            let gap = needed.saturating_sub(available);
            let conversion = if gap > 0 {
                craft_conversion_json(data, stock.as_ref(), id, &name, available, gap)
            } else {
                None
            };
            let gap_after_craft = if crafted {
                0
            } else {
                conversion
                    .as_ref()
                    .and_then(|value| value.get("gapAfterCraft").and_then(Value::as_u64))
                    .and_then(|value| u32::try_from(value).ok())
                    .unwrap_or(gap)
            };
            let is_mora = id == super::MORA;
            let is_experience = matches!(id, 104_001..=104_003) || matches!(id, 104_011..=104_013);
            json!({
                "id": id,
                "name": name,
                "needed": needed,
                "available": available,
                "shortfall": gap,
                "gapAfterCraft": gap_after_craft,
                "crafted": crafted || (!has_gap && gap == 0),
                "craft": conversion,
                "icon": material_icon_json(data, id),
                "rarity": material_rarity(data, id),
                "isMora": is_mora,
                "isExperience": is_experience,
                "days": material_entity(data, id).map_or_else(Vec::new, |material| material.days_of_week.clone()),
                "domainName": material_entity(data, id).and_then(|material| material.drop_domain.as_ref().map(|domain| domain.name.clone())),
            })
        })
        .collect();
    let today_rows: Vec<Value> = summary
        .iter()
        .filter_map(|(&id, &(needed, available, crafted, _))| {
            let material = material_entity(data, id)?;
            let gap = needed.saturating_sub(available);
            if gap == 0 || crafted {
                return None;
            }
            let is_today = material.days_of_week.iter().any(|day| {
                let trimmed = day.trim();
                trimmed == today_open
                    || trimmed == format!("周{}", weekday_labels[today_index as usize].0)
                    || trimmed == format!("星期{}", weekday_labels[today_index as usize].0)
            });
            Some(json!({
                "id": id,
                "name": material.name,
                "shortfall": gap,
                "icon": material_icon_json(data, id),
                "rarity": material.rarity.value(),
                "domainName": material.drop_domain.as_ref().map_or_else(String::new, |domain| domain.name.clone()),
                "days": material.days_of_week,
                "isToday": is_today,
            }))
        })
        .collect();
    json!({
        "ok": true,
        "uid": uid,
        "stock": stock_value,
        "plans": {
            "character": character_plans,
            "weapon": weapon_plans,
        },
        "upgradeable": upgradeable,
        "summary": {
            "rows": summary_rows,
        },
        "today": {
            "weekday": today_index,
            "weekdayLabel": today_open,
            "weekdays": weekdays,
            "open": today_rows,
        },
    })
}

/// Deletes one saved growth plan and returns a player-facing receipt.
pub(crate) fn delete(db: &LocalDb, data: &Data, uid: &str, kind_key: &str, key: &str) -> Value {
    let result = (|| {
        let kind = kind_from_key(kind_key)?;
        let catalog = catalog(kind, data);
        let Some(item) = catalog.items.iter().find(|item| item.key == key) else {
            return Err::<String, String>("未找到对应的养成项目".to_owned());
        };
        store::delete(db, uid, kind, key)?;
        Ok(item.name.clone())
    })();
    match result {
        Ok(name) => json!({
            "ok": true,
            "notice": {
                "tone": "accent",
                "message": format!("已删除{name}的养成计划"),
            },
        }),
        Err(error) => json!({
            "ok": false,
            "error": danger(local_db(&error)).message().to_owned(),
            "notice": {
                "tone": "danger",
                "message": danger(local_db(&error)).message().to_owned(),
            },
        }),
    }
}

/// Validates and persists one growth plan, returning the player-facing notice.
pub(crate) fn save(db: &LocalDb, data: &Data, uid: &str, request: &Value) -> Value {
    let result = (|| {
        let kind_key = request
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("character");
        let kind = kind_from_key(kind_key)?;
        let Some(item_key) = request.get("itemKey").and_then(Value::as_str) else {
            return Err::<String, String>("未找到对应的养成项目".to_owned());
        };
        let catalog = catalog(kind, data);
        let Some(item) = catalog.items.iter().find(|item| item.key == item_key) else {
            return Err("未找到对应的养成项目".to_owned());
        };
        let current = parse_progress(kind, "当前", &parse_fields(request.get("current"), kind))?;
        let target = parse_progress(kind, "目标", &parse_fields(request.get("target"), kind))?;
        let plan = Plan { current, target };
        requirements(&catalog, item, plan)?;
        store::save(db, uid, kind, &item.key, plan)?;
        Ok(item.name.clone())
    })();
    match result {
        Ok(name) => json!({
            "ok": true,
            "notice": {
                "tone": "accent",
                "message": format!("已保存{name}的养成计划"),
            },
        }),
        Err(error) => json!({
            "ok": false,
            "notice": {
                "tone": "danger",
                "message": danger(local_db(&error)).message().to_owned(),
            },
        }),
    }
}

/// Independent growth-plan domain bridge.
#[module]
pub struct NativeGrowth;

enum GrowthServiceError {
    Database,
    Data,
}

fn growth_services(
    bridge: &ProfileBridge,
) -> Result<(LocalDb, std::sync::Arc<Data>), GrowthServiceError> {
    let db = bridge
        .database()
        .map_err(|_| GrowthServiceError::Database)?;
    let data = bridge.encyclopedia_data().ok_or(GrowthServiceError::Data)?;
    Ok((db, data))
}

fn notify_growth_changed(bridge: &ProfileBridge, response: &Value) {
    if response.get("ok").and_then(Value::as_bool) == Some(true) {
        bridge.revisions().notify(RoleDataChanges::growth_only());
    }
}

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module actions receive request arguments by value from TSX"
)]
impl NativeGrowth {
    /// Projects the full growth dashboard for the active UID and plan kinds.
    pub(crate) fn dashboard(uid: String) -> Value {
        let Some(bridge) = ProfileBridge::current() else {
            return json!({ "ok": false, "error": "unavailable" });
        };
        #[cfg(feature = "fixture")]
        bridge.observers().growth_dashboard_request();
        bridge.refresh_data_revision();
        if uid.trim().is_empty() {
            return json!({ "ok": true, "uid": null, "plans": { "character": [], "weapon": [] }, "summary": { "rows": [] }, "upgradeable": [], "today": { "weekday": 0, "weekdays": [], "open": [] } });
        }
        let (db, data) = match growth_services(&bridge) {
            Ok(services) => services,
            Err(GrowthServiceError::Database) => {
                return json!({ "ok": false, "error": "本地数据服务不可用" });
            }
            Err(GrowthServiceError::Data) => {
                return json!({ "ok": false, "error": "游戏资料包数据不可用，无法汇总养成计划" });
            }
        };
        let stamp = bridge.revisions().stamp();
        let key = GrowthDashboardKey {
            uid: uid.clone(),
            roster_revision: stamp.roster,
            growth_revision: stamp.growth,
            inventory_revision: stamp.inventory,
            data: stamp.data,
            local_day: chrono::Local::now().date_naive().to_string(),
        };
        bridge
            .snapshot_cache()
            .growth_dashboard(key, || dashboard(&db, &data, &uid))
    }

    /// Deletes one saved growth plan for the active bridge database.
    pub(crate) fn delete(kind: String, key: String, uid: String, _cx: &mut ModuleCx) -> Value {
        delete_plan(&kind, &key, &uid)
    }

    /// Lists saved growth plans for one explicit UID and plan kind.
    pub(crate) fn plans(kind: String, uid: String) -> Value {
        let Some(bridge) = ProfileBridge::current() else {
            return json!({ "ok": false, "error": "unavailable" });
        };
        #[cfg(feature = "fixture")]
        bridge.observers().growth_plans_request();
        if uid.trim().is_empty() {
            return json!({ "ok": true, "uid": null, "items": [], "total": 0, "pageSize": 8 });
        }
        let (db, data) = match growth_services(&bridge) {
            Ok(services) => services,
            Err(GrowthServiceError::Database) => {
                return json!({ "ok": false, "error": "本机数据暂不可用" });
            }
            Err(GrowthServiceError::Data) => {
                return json!({ "ok": false, "error": "游戏资料包暂不可用，无法读取成长规划" });
            }
        };
        saved_plans(&db, &data, &uid, &kind)
    }

    /// Filters one growth catalog picker page by name or ID.
    pub(crate) fn search(kind: String, query: String, page: u32) -> Value {
        let Some(bridge) = ProfileBridge::current() else {
            return json!({ "ok": false, "error": "unavailable" });
        };
        let Some(data) = bridge.encyclopedia_data() else {
            return json!({ "ok": false, "error": "游戏资料包暂不可用，无法读取养成规则" });
        };
        search(&data, &kind, &query, page as usize)
    }

    /// Returns metadata and initial input values for one growth editor item.
    pub(crate) fn editor(kind: String, key: String, uid: String) -> Value {
        let Some(bridge) = ProfileBridge::current() else {
            return json!({ "ok": false, "error": "unavailable" });
        };
        if uid.trim().is_empty() {
            return json!({ "ok": false, "error": "尚未选择游戏 UID" });
        }
        let (db, data) = match growth_services(&bridge) {
            Ok(services) => services,
            Err(GrowthServiceError::Database) => {
                return json!({ "ok": false, "error": "本机数据暂不可用" });
            }
            Err(GrowthServiceError::Data) => {
                return json!({ "ok": false, "error": "游戏资料包暂不可用，无法读取成长规划" });
            }
        };
        editor(&db, &data, &uid, &kind, &key)
    }

    /// Calculates requirements, stock gaps and material links for one draft.
    pub(crate) fn preview(request: Value) -> Value {
        let Some(bridge) = ProfileBridge::current() else {
            return json!({ "ok": false, "error": "unavailable" });
        };
        let uid = request
            .get("uid")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if uid.trim().is_empty() {
            return json!({ "ok": false, "error": "尚未选择游戏 UID" });
        }
        let (db, data) = match growth_services(&bridge) {
            Ok(services) => services,
            Err(GrowthServiceError::Database) => {
                return json!({ "ok": false, "error": "本机数据暂不可用" });
            }
            Err(GrowthServiceError::Data) => {
                return json!({ "ok": false, "error": "游戏资料包暂不可用，无法读取成长规划" });
            }
        };
        preview(&db, &data, uid, &request)
    }

    /// Validates and saves one growth plan draft.
    pub(crate) fn save(request: Value, _cx: &mut ModuleCx) -> Value {
        save_plan(&request)
    }
}

/// Deletes one saved growth plan and notifies the shared growth revision.
pub(crate) fn delete_plan(kind: &str, key: &str, uid: &str) -> Value {
    let Some(bridge) = ProfileBridge::current() else {
        return json!({ "ok": false, "error": "unavailable" });
    };
    bridge.refresh_data_revision();
    let (db, data) = match growth_services(&bridge) {
        Ok(services) => services,
        Err(GrowthServiceError::Database) => {
            return json!({ "ok": false, "error": "本地数据服务不可用" });
        }
        Err(GrowthServiceError::Data) => {
            return json!({ "ok": false, "error": "游戏资料包数据不可用，无法删除养成计划" });
        }
    };
    let response = delete(&db, &data, uid, kind, key);
    notify_growth_changed(&bridge, &response);
    response
}

/// Validates, saves one growth plan draft and notifies the shared growth revision.
pub(crate) fn save_plan(request: &Value) -> Value {
    let Some(bridge) = ProfileBridge::current() else {
        return json!({ "ok": false, "notice": { "tone": "danger", "message": "unavailable" } });
    };
    bridge.refresh_data_revision();
    let uid = request
        .get("uid")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if uid.trim().is_empty() {
        return json!({ "ok": false, "notice": { "tone": "danger", "message": "尚未选择游戏 UID" } });
    }
    let (db, data) = match growth_services(&bridge) {
        Ok(services) => services,
        Err(GrowthServiceError::Database) => {
            return json!({ "ok": false, "notice": { "tone": "danger", "message": "本机数据暂不可用" } });
        }
        Err(GrowthServiceError::Data) => {
            return json!({ "ok": false, "notice": { "tone": "danger", "message": "游戏资料包暂不可用，无法读取成长规划" } });
        }
    };
    let response = save(&db, &data, uid, request);
    notify_growth_changed(&bridge, &response);
    response
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    use crate::encyclopedia::bundled_bytes;
    use crate::growth::{Plan, Progress, store};
    use crate::inventory::archive::Inventory;
    use crate::local_db::TempDb;
    use std::collections::BTreeMap;

    fn data() -> Result<Data, String> {
        Data::parse(&bundled_bytes()?)
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one model fixture covers weapon phase bounds, quest levels and experience-book rounding together"
    )]
    fn growth_plan_model_covers_weapon_phases_quest_levels_and_exp_rounding() -> Result<(), String>
    {
        let data = data()?;
        let weapons = catalog(Kind::Weapon, &data);
        let dull = weapons
            .items
            .iter()
            .find(|item| item.key == "11101")
            .ok_or("missing Dull Blade fixture")?;
        let plan = Plan {
            current: Progress {
                level: 60,
                phase: 3,
                talents: None,
            },
            target: Progress {
                level: 60,
                phase: 4,
                talents: None,
            },
        };
        let weapon_requirements = requirements(&weapons, dull, plan)?;
        assert_eq!(weapon_requirements.experience.rounded, 0);
        let counts = weapon_requirements
            .materials
            .values()
            .copied()
            .collect::<Vec<_>>();
        assert!(counts.contains(&10_000), "{counts:?}");
        assert!(counts.contains(&1), "{counts:?}");
        let bad_level = Plan {
            target: Progress {
                level: 71,
                phase: 4,
                talents: None,
            },
            ..plan
        };
        let error = requirements(&weapons, dull, bad_level)
            .err()
            .ok_or("expected phase level error")?;
        assert!(error.contains("60 至 70"), "{error}");
        let bad_phase = Plan {
            target: Progress {
                level: 60,
                phase: 5,
                talents: None,
            },
            ..plan
        };
        let error = requirements(&weapons, dull, bad_phase)
            .err()
            .ok_or("expected phase error")?;
        assert!(error.contains("0 至 4"), "{error}");

        let exaiphanes = weapons
            .items
            .iter()
            .find(|item| item.key == "11521")
            .ok_or("missing Exaiphanes Blade fixture")?;
        let initial = Plan::new(exaiphanes);
        let wrong_level = Plan {
            target: Progress {
                level: initial.current.level,
                phase: 2,
                talents: None,
            },
            ..initial
        };
        let error = requirements(&weapons, exaiphanes, wrong_level)
            .err()
            .ok_or("expected quest level error")?;
        assert!(error.contains("40"), "{error}");
        let quest_plan = Plan {
            target: Progress {
                level: 40,
                phase: 2,
                talents: None,
            },
            ..initial
        };
        let quest = requirements(&weapons, exaiphanes, quest_plan)?;
        assert_eq!(quest.experience.rounded, 0);
        assert!(quest.materials.is_empty(), "{:?}", quest.materials);

        let characters = catalog(Kind::Character, &data);
        let amber = characters
            .items
            .iter()
            .find(|item| item.key == "10000021")
            .ok_or("missing Amber fixture")?;
        let amber_plan = Plan {
            current: Plan::new(amber).current,
            target: Progress {
                level: 22,
                phase: 1,
                talents: Some([1, 1, 1]),
            },
        };
        let growth = requirements(&characters, amber, amber_plan)?;
        assert_eq!(growth.experience.needed, 151_850);
        assert_eq!(growth.experience.rounded, 153_000);
        assert!(
            growth
                .materials
                .get(&crate::growth::MORA)
                .copied()
                .is_some_and(|mora| mora >= 30_370)
        );
        Ok(())
    }

    #[test]
    fn craft_conversion_reports_three_to_one_ratio_and_sufficient_stock() -> Result<(), String> {
        let data = data()?;
        let mut counts = BTreeMap::new();
        counts.insert(104_301, 99);
        let stock = CapturedStock {
            captured_at: String::new(),
            counts,
        };
        let conversion =
            craft_conversion_json(&data, Some(&stock), 104_302, "「自由」的指引", 0, 11)
                .ok_or("expected craft conversion for GuideToFreedom")?;
        assert_eq!(conversion["consume"], 33);
        assert_eq!(conversion["yield"], 11);
        assert_eq!(conversion["enough"], true);
        assert_eq!(conversion["gapAfterCraft"], 0);
        assert!(
            conversion["detail"].as_str().is_some_and(
                |text| text.contains("合成 ×33 → ×11") && text.contains("合成后已足够")
            )
        );
        let row = material_row_json(&data, Some(&stock), 104_302, 11);
        assert_eq!(row["crafted"], true);
        assert_eq!(row["gapAfterCraft"], 0);
        assert_eq!(row["icon"]["kind"], "item");
        assert!(row["craft"].is_object());
        Ok(())
    }

    #[test]
    fn search_projects_character_and_weapon_icons() -> Result<(), String> {
        let data = data()?;
        let character = search(&data, "character", "安柏", 0);
        assert_eq!(character["ok"], true);
        let amber = character["items"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["name"] == "安柏"))
            .ok_or("amber search item")?;
        assert_eq!(amber["icon"]["kind"], "character");
        assert_eq!(amber["icon"]["key"], "Amber");
        assert_eq!(amber["icon"]["rarity"], 4);
        let weapon = search(&data, "weapon", "无锋剑", 0);
        let dull = weapon["items"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["name"] == "无锋剑"))
            .ok_or("dull blade search item")?;
        assert_eq!(dull["icon"]["kind"], "weapon");
        assert_eq!(dull["icon"]["key"], "DullBlade");
        assert_eq!(dull["icon"]["rarity"], 1);
        Ok(())
    }

    #[test]
    fn dashboard_aggregates_summary_today_and_upgradeable_plans() -> Result<(), String> {
        let temp = TempDb::with_uids("growth-dashboard", &["123456789"])?;
        let data = data()?;
        let uid = "123456789";
        let materials = BTreeMap::from([
            ("Mora".to_owned(), 7_000_000),
            ("HerosWit".to_owned(), 240),
            ("AgnidusAgateSliver".to_owned(), 1),
            ("AgnidusAgateFragment".to_owned(), 9),
            ("AgnidusAgateChunk".to_owned(), 9),
            ("AgnidusAgateGemstone".to_owned(), 3),
            ("WindwheelAster".to_owned(), 60),
            ("EverflameSeed".to_owned(), 20),
            ("GoldenRavenInsignia".to_owned(), 24),
        ]);
        let inventory = Inventory {
            weapons: Vec::new(),
            artifacts: Vec::new(),
            materials,
        };
        crate::inventory::save_captured_inventory(&temp, uid, &inventory, 1_760_000_000_000)?;
        store::save(
            &temp,
            uid,
            Kind::Character,
            "10000032",
            Plan {
                current: Progress {
                    level: 80,
                    phase: 5,
                    talents: Some([8, 8, 8]),
                },
                target: Progress {
                    level: 90,
                    phase: 6,
                    talents: Some([9, 9, 9]),
                },
            },
        )?;
        let dashboard = dashboard(&temp, &data, uid);
        assert_eq!(dashboard["ok"], true);
        let plans = dashboard["plans"]["character"]
            .as_array()
            .ok_or("character plans array")?;
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0]["name"], "班尼特");
        assert_eq!(plans[0]["ready"], true);
        assert_eq!(
            plans[0]["current"].as_array().map(Vec::len),
            Some(5),
            "inline growth steps need the full current field vector"
        );
        assert_eq!(
            plans[0]["target"].as_array().map(Vec::len),
            Some(5),
            "inline growth steps need the full target field vector"
        );
        let materials = plans[0]["materials"].as_array().ok_or("plan materials")?;
        assert!(
            materials
                .iter()
                .any(|row| row["craft"]["enough"] == true && row["crafted"] == true),
            "expected a craft-covered ascension material"
        );
        let summary = dashboard["summary"]["rows"]
            .as_array()
            .ok_or("summary rows")?;
        assert!(summary.iter().any(|row| row["isMora"] == true));
        assert!(summary.iter().any(|row| row["isExperience"] == true));
        assert!(
            summary
                .iter()
                .any(|row| { row["isMora"] == false && row["isExperience"] == false })
        );
        assert!(summary.iter().any(|row| {
            row["name"] == "燃愿玛瑙" && row["craft"].is_object() && row["gapAfterCraft"] == 0
        }));
        assert!(
            dashboard["upgradeable"]
                .as_array()
                .is_some_and(|items| items.iter().any(|item| item["key"] == "10000032")),
            "expected the ready plan in the upgradeable card"
        );
        assert_eq!(
            dashboard["today"]["weekdays"].as_array().map(Vec::len),
            Some(7)
        );
        let weekday = dashboard["today"]["weekday"].as_u64().ok_or("weekday")?;
        assert!(weekday < 7);
        let label = dashboard["today"]["weekdayLabel"]
            .as_str()
            .ok_or("weekday label")?;
        assert!(["周一", "周二", "周三", "周四", "周五", "周六", "周日"].contains(&label));
        Ok(())
    }
}
