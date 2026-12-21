//! Lightweight growth-plan projections and calculations consumed by the TSX page.
//!
//! The catalog, per-level requirement math, stock comparison and persistence all
//! remain in Rust; TSX receives only computed display rows and link identities.

use super::{
    CapturedStock, Catalog, Experience, Growth, Item, Kind, Plan, Progress, requirements, store,
    weapon,
};
use crate::encyclopedia::{Data, EntryRef};
use crate::error_text::{danger, local_db};
use crate::local_db::LocalDb;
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

fn description(item: &Item) -> String {
    match &item.growth {
        Growth::Character {
            wonderland: true, ..
        } => "达到千星奇域等级 10 后可突破奇偶，各阶段自动提升至对应等级与天赋。".to_owned(),
        Growth::Character { .. } => "突破阶段填已完成的次数（0 至 6）。天赋填基础等级。".to_owned(),
        Growth::Weapon { quest_levels, .. } if !quest_levels.is_empty() => format!(
            "随魔神任务与至冬七天神像解锁等级。阶段 0 至 {} 依次对应等级 {}。",
            quest_levels.len() - 1,
            quest_levels
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join("、"),
        ),
        Growth::Weapon { rarity, .. } => {
            let caps = weapon::level_caps(*rarity);
            let phase = caps.len() - 1;
            format!(
                "突破阶段填已完成的次数（0 至 {phase}）。最高等级为 {}。",
                caps[phase]
            )
        }
    }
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
    let pages = total.div_ceil(PAGE_SIZE).max(1);
    let page = page.min(pages - 1);
    let start = page.saturating_mul(PAGE_SIZE);
    let end = start.saturating_add(PAGE_SIZE).min(total);
    let items = matches
        .get(start..end)
        .unwrap_or(&[])
        .iter()
        .map(|item| {
            json!({
                "key": item.key,
                "name": item.name,
                "label": format!("规划{}", item.name),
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
        "description": description(item),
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
                "emptyHint": format!(
                    "UID {uid} 暂无可用的材料快照。下一步：前往「背包仓库」导入或同步材料。"
                ),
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
    let (stock_value, stock) = stock_json(db, uid, data);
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
        .map(|(&id, &amount)| {
            let name = catalog.material_name(id);
            let available = stock_quantity(stock.as_ref(), id);
            let shortfall = amount.saturating_sub(available);
            let link = (shortfall > 0)
                .then(|| data.find_linked(Some(i64::from(id)), name))
                .flatten()
                .map(|target| link_json(data, id, name, target));
            json!({
                "id": id,
                "testId": format!("growth-material-{id}"),
                "line": format!(
                    "{name} · 需求 {amount} · 库存 {available} · 缺口 {shortfall}"
                ),
                "link": link,
            })
        })
        .collect::<Vec<_>>();
    let no_materials = rows.is_empty();
    let experience = (needed.experience.needed > 0)
        .then(|| experience_json(kind, data, needed.experience, stock.as_ref()));
    json!({
        "ok": true,
        "error": null,
        "stock": stock_value,
        "materials": rows,
        "noMaterials": no_materials,
        "experience": experience,
    })
}

fn experience_json(
    kind: Kind,
    data: &Data,
    experience: Experience,
    stock: Option<&CapturedStock>,
) -> Value {
    let (label, unit, instruction) = match kind {
        Kind::Character => (
            "经验书",
            "本",
            "跨突破按各段向上取整到 1000 经验（摩拉按折算量估算）。".to_owned(),
        ),
        Kind::Weapon => (
            "强化矿",
            "个",
            format!(
                "跨突破按各段向上取整到 {} 经验（摩拉按折算量估算）。",
                weapon::ORE_EXP_UNIT
            ),
        ),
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
                "testId": format!("growth-experience-{id}"),
                "line": format!("{name}（每{unit} {exp}） · 库存 {available}"),
                "link": link,
            })
        })
        .collect::<Vec<_>>();
    json!({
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
        "instruction": instruction,
        "rows": rows,
    })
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
