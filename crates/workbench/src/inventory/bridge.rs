//! Strongly typed projection bridge for the TSX inventory snapshot page.
//!
//! Snapshot history, category filtering, search, sorting, import previews and
//! writes stay in Rust. Only the current page of resolved item cards and the
//! lightweight status/history projection cross into `QuickJS`.

use super::{
    ALL, ARTIFACTS, MATERIALS, WEAPONS,
    archive::{Archive, Artifact, CaptureTime, Inventory, Weapon},
    slot_label, stat_label,
    store::{self, Header, ImportEffect},
};
use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Data, EntryRef},
    error_text::{Notice, danger, local_db},
    image_cache::ImageCache,
    item_icon,
    launcher::MiyoushePort,
    local_db::{GrantScope, LocalDb},
    profile::{Profile, snapshot_time_from_raw},
};
use genshin_go_ui::tokens::Tone;
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
};

const PAGE_SIZE: usize = 30;
const MAX_PAGE_SIZE: usize = 60;
const HISTORY_PAGE_SIZE: usize = 20;
const DISPLAY_TIMEZONE: &str = "UTC+8";

/// Runtime services shared by the TSX inventory page and the Rust bridge.
#[derive(Clone)]
pub(crate) struct BridgeServices {
    pub(crate) db: Result<LocalDb, String>,
    pub(crate) revision: Signal<u64>,
    pub(crate) encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    pub(crate) image_cache: Option<ImageCache>,
    pub(crate) miyoushe: Rc<dyn MiyoushePort>,
}

struct PendingImport {
    token: u64,
    archive: Rc<Archive>,
}

struct PendingPreview {
    token: u64,
    pending_token: u64,
    archive: Rc<Archive>,
    captured_at: CaptureTime,
    plan: store::Preview,
}

#[derive(Default)]
struct SyncState {
    generation: u64,
    running: bool,
    message: Option<(String, Notice)>,
}

#[derive(Clone)]
struct InventoryState {
    db: Result<LocalDb, String>,
    revision: Option<Signal<u64>>,
    changes: Rc<Cell<u64>>,
    encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
    image_cache: Option<ImageCache>,
    miyoushe: Rc<dyn MiyoushePort>,
    next_token: Rc<Cell<u64>>,
    pending: Rc<RefCell<Option<PendingImport>>>,
    preview: Rc<RefCell<Option<PendingPreview>>>,
    sync: Rc<RefCell<SyncState>>,
}

thread_local! {
    static BRIDGE: RefCell<Option<InventoryState>> = const { RefCell::new(None) };
}

/// Installs the shared inventory services for the TSX page.
pub(crate) fn install(services: BridgeServices) {
    let bridge = InventoryState {
        db: services.db,
        revision: Some(services.revision),
        changes: Rc::new(Cell::new(0)),
        encyclopedia: services.encyclopedia,
        image_cache: services.image_cache,
        miyoushe: services.miyoushe,
        next_token: Rc::new(Cell::new(1)),
        pending: Rc::new(RefCell::new(None)),
        preview: Rc::new(RefCell::new(None)),
        sync: Rc::new(RefCell::new(SyncState::default())),
    };
    BRIDGE.with(|slot| {
        *slot.borrow_mut() = Some(bridge);
    });
}

fn bridge() -> InventoryState {
    BRIDGE
        .with(|slot| slot.borrow().clone())
        .unwrap_or_else(|| InventoryState {
            db: Err("背包数据服务尚未就绪".to_owned()),
            revision: None,
            changes: Rc::new(Cell::new(0)),
            encyclopedia: None,
            image_cache: None,
            miyoushe: Rc::new(crate::launcher::NoopMiyoushePort),
            next_token: Rc::new(Cell::new(1)),
            pending: Rc::new(RefCell::new(None)),
            preview: Rc::new(RefCell::new(None)),
            sync: Rc::new(RefCell::new(SyncState::default())),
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

fn parse_category(value: &str) -> DisplayCategory {
    match value {
        "artifacts" => DisplayCategory::Artifacts,
        "materials" => DisplayCategory::Materials,
        _ => DisplayCategory::Weapons,
    }
}

fn parse_order(value: &str, category: DisplayCategory) -> Order {
    let order = match value {
        "name" => Order::Name,
        "level" => Order::Level,
        "quantity" => Order::Quantity,
        _ => Order::Rarity,
    };
    if category.orders().contains(&order) {
        order
    } else {
        Order::Rarity
    }
}

/// TSX-facing inventory snapshot and import bridge.
#[module]
pub struct InventoryBridge;

impl DisplayCategory {
    const ALL: [Self; 3] = [Self::Weapons, Self::Artifacts, Self::Materials];

    const fn key(self) -> &'static str {
        match self {
            Self::Weapons => "weapons",
            Self::Artifacts => "artifacts",
            Self::Materials => "materials",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Weapons => "武器",
            Self::Artifacts => "圣遗物",
            Self::Materials => "材料",
        }
    }

    const fn bit(self) -> u8 {
        match self {
            Self::Weapons => WEAPONS,
            Self::Artifacts => ARTIFACTS,
            Self::Materials => MATERIALS,
        }
    }

    const fn encyclopedia_category(self) -> EncyclopediaCategory {
        match self {
            Self::Weapons => EncyclopediaCategory::Weapons,
            Self::Artifacts => EncyclopediaCategory::ArtifactSets,
            Self::Materials => EncyclopediaCategory::Materials,
        }
    }

    const fn orders(self) -> &'static [Order] {
        match self {
            Self::Weapons | Self::Artifacts => &[Order::Rarity, Order::Name, Order::Level],
            Self::Materials => &[Order::Rarity, Order::Name, Order::Quantity],
        }
    }

    fn orders_json(self) -> Vec<Value> {
        self.orders()
            .iter()
            .map(|order| {
                json!({
                    "key": order.key(),
                    "label": order.label(),
                    "testId": order.test_id(),
                })
            })
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DisplayCategory {
    Weapons,
    Artifacts,
    Materials,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    Rarity,
    Name,
    Level,
    Quantity,
}

impl Order {
    const fn key(self) -> &'static str {
        match self {
            Self::Rarity => "rarity",
            Self::Name => "name",
            Self::Level => "level",
            Self::Quantity => "quantity",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Rarity => "品质",
            Self::Name => "名称",
            Self::Level => "等级",
            Self::Quantity => "数量",
        }
    }

    const fn test_id(self) -> &'static str {
        match self {
            Self::Rarity => "inventory-sort-rarity",
            Self::Name => "inventory-sort-name",
            Self::Level => "inventory-sort-level",
            Self::Quantity => "inventory-sort-quantity",
        }
    }
}

fn source_label(source: &str) -> &'static str {
    match source {
        "Genshin-Go" => "内置抓包",
        "米游社养成计算器" => "米游社材料同步",
        _ => "导入的背包快照文件",
    }
}

fn capture_display(raw: &str) -> String {
    snapshot_time_from_raw(raw)
        .map_or_else(|| CaptureTime::format_display(raw), |time| time.display)
}

fn categories_label(coverage: u8) -> String {
    DisplayCategory::ALL
        .into_iter()
        .filter(|category| coverage & category.bit() != 0)
        .map(DisplayCategory::label)
        .collect::<Vec<_>>()
        .join("、")
}

struct Row {
    index: usize,
    key: String,
    name: String,
    subtitle: String,
    detail: String,
    type_label: String,
    tag: &'static str,
    kind: &'static str,
    rarity: u8,
    level: u8,
    quantity: u32,
    icon: Option<Value>,
    link: Option<Value>,
    missing_text: Option<&'static str>,
}

fn row_json(row: &Row, position: usize) -> Value {
    json!({
        "position": position,
        "index": row.index,
        "kind": row.kind,
        "key": row.key,
        "name": row.name,
        "subtitle": row.subtitle,
        "detail": row.detail,
        "typeLabel": row.type_label,
        "tag": row.tag,
        "rarity": row.rarity,
        "level": row.level,
        "quantity": row.quantity,
        "icon": row.icon,
        "link": row.link,
        "missingText": row.missing_text,
        "titleTestId": format!("inventory-{}-title-{position}", row.kind),
        "subtitleTestId": format!("inventory-{}-subtitle-{position}", row.kind),
        "detailTestId": format!("inventory-{}-detail-{position}", row.kind),
        "cardTestId": format!("inventory-{}-card-{position}", row.kind),
        "iconTestId": format!("inventory-{}-icon-{position}", row.kind),
    })
}

fn matches(row: &Row, category: DisplayCategory, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let lowered = query.to_lowercase();
    let name = row.name.to_lowercase();
    let key = row.key.to_lowercase();
    name.contains(&lowered)
        || key.contains(&lowered)
        || row.type_label.contains(query)
        || category.label().contains(query)
        || row.subtitle.contains(query)
        || row.detail.contains(query)
        || row.rarity.to_string() == query
        || format!("{}星", row.rarity) == query
}

fn sort_rows(indices: &mut [usize], rows: &[Row], order: Order) {
    indices.sort_by(|&first, &second| {
        let (first, second) = (&rows[first], &rows[second]);
        let by_name = || first.name.cmp(&second.name);
        match order {
            Order::Rarity => second.rarity.cmp(&first.rarity).then_with(by_name),
            Order::Name => by_name(),
            Order::Level => second.level.cmp(&first.level).then_with(by_name),
            Order::Quantity => second.quantity.cmp(&first.quantity).then_with(by_name),
        }
    });
}

fn resolve_entry(data: Option<&Data>, key: &str, category: DisplayCategory) -> Option<EntryRef> {
    let data = data?;
    item_icon::resolve_item_entry(data, category.encyclopedia_category(), key)
}

fn resolved(
    data: Option<&Data>,
    key: &str,
    category: DisplayCategory,
) -> (String, Option<EntryRef>) {
    resolve_entry(data, key, category).map_or_else(
        || ("未识别的物品".to_owned(), None),
        |entry| {
            let name = data.map_or_else(String::new, |data| data.name(entry).to_owned());
            (name, Some(entry))
        },
    )
}

fn rarity_of(data: Option<&Data>, target: Option<EntryRef>) -> u8 {
    let (Some(data), Some(entry)) = (data, target) else {
        return 0;
    };
    data.rarity(entry)
        .map_or(0, genshin_go_core::encyclopedia::entities::Rarity::value)
}

fn weapon_type_label(weapon_type: crate::encyclopedia::entities::WeaponType) -> &'static str {
    match weapon_type {
        crate::encyclopedia::entities::WeaponType::Sword => "单手剑",
        crate::encyclopedia::entities::WeaponType::Claymore => "双手剑",
        crate::encyclopedia::entities::WeaponType::Polearm => "长柄武器",
        crate::encyclopedia::entities::WeaponType::Bow => "弓",
        crate::encyclopedia::entities::WeaponType::Catalyst => "法器",
    }
}

fn icon_projection(
    data: Option<&Data>,
    target: Option<EntryRef>,
    kind: &'static str,
    key: &str,
    slot: Option<&str>,
) -> Option<Value> {
    let (data, entry) = (data?, target?);
    if kind == "artifact" {
        item_icon::entry_icon_url_for_slot(data, entry, slot)?;
    } else {
        item_icon::entry_icon_url(data, entry)?;
    }
    let category = match kind {
        "weapon" => "weapons",
        "artifact" => "artifact-sets",
        _ => "materials",
    };
    Some(json!({
        "category": category,
        "key": key,
        "slot": slot,
    }))
}

fn link_projection(
    data: Option<&Data>,
    target: Option<EntryRef>,
    kind: &str,
    index: usize,
) -> Option<Value> {
    let (data, entry) = (data?, target?);
    let slug = data.slug(entry);
    let name = data.name(entry).to_owned();
    Some(json!({
        "category": entry.category().key(),
        "slug": slug,
        "name": name,
        "trailName": name,
        "testId": format!("inventory-{kind}-link-{}-{index}", data.slug(entry)),
    }))
}

fn equipped_owner_name(data: Option<&Data>, owner: &str) -> String {
    let owner = owner.trim();
    data.and_then(|data| {
        item_icon::resolve_item_entry(data, EncyclopediaCategory::Characters, owner)
            .map(|entry| data.name(entry).to_owned())
    })
    .unwrap_or_else(|| "已装备角色".to_owned())
}

fn collect_rows(inventory: &Inventory, category: DisplayCategory, data: Option<&Data>) -> Vec<Row> {
    match category {
        DisplayCategory::Weapons => inventory
            .weapons
            .iter()
            .enumerate()
            .map(|(index, weapon)| weapon_row(weapon, index, data))
            .collect(),
        DisplayCategory::Artifacts => inventory
            .artifacts
            .iter()
            .enumerate()
            .map(|(index, artifact)| artifact_row(artifact, index, data))
            .collect(),
        DisplayCategory::Materials => inventory
            .materials
            .iter()
            .enumerate()
            .map(|(index, (key, amount))| material_row(key, *amount, index, data))
            .collect(),
    }
}

fn weapon_row(weapon: &Weapon, index: usize, data: Option<&Data>) -> Row {
    let category = DisplayCategory::Weapons;
    let (name, target) = resolved(data, &weapon.key, category);
    let rarity = rarity_of(data, target);
    let type_label = data
        .zip(target)
        .and_then(|(data, entry)| data.weapon(entry))
        .map_or("武器", |weapon| weapon_type_label(weapon.weapon_type))
        .to_owned();
    let subtitle = format!(
        "等级 {} · 突破 {} · 精炼 {}",
        weapon.level, weapon.ascension, weapon.refinement
    );
    let detail = weapon
        .location
        .as_deref()
        .filter(|owner| !owner.is_empty())
        .map_or_else(
            || {
                if weapon.lock == Some(true) {
                    "未装备 · 已锁定".to_owned()
                } else {
                    "未装备".to_owned()
                }
            },
            |owner| format!("装备于 {}", equipped_owner_name(data, owner)),
        );
    let icon = icon_projection(data, target, "weapon", &weapon.key, None);
    let link = link_projection(data, target, "weapon", index);
    Row {
        index,
        key: weapon.key.clone(),
        name,
        subtitle,
        detail,
        type_label,
        tag: "武器",
        kind: "weapon",
        rarity,
        level: weapon.level,
        quantity: 0,
        icon,
        link,
        missing_text: target.map_or(Some("暂无对应资料"), |_| None),
    }
}

fn artifact_row(artifact: &Artifact, index: usize, data: Option<&Data>) -> Row {
    let category = DisplayCategory::Artifacts;
    let (name, target) = resolved(data, &artifact.set_key, category);
    let stats = artifact
        .substats
        .iter()
        .filter(|stat| !stat.key.trim().is_empty() && stat.value > 0.0)
        .map(|stat| {
            let unit = if stat.key.ends_with('_') { "%" } else { "" };
            format!("{} {}{unit}", stat_label(&stat.key), stat.value)
        })
        .collect::<Vec<_>>()
        .join("、");
    let subtitle = format!(
        "{} · {} 星 · +{}",
        slot_label(&artifact.slot_key),
        artifact.rarity,
        artifact.level
    );
    let mut detail = format!(
        "主词条 {}{}",
        stat_label(&artifact.main_stat_key),
        if artifact.main_stat_key.ends_with('_') {
            "%"
        } else {
            ""
        }
    );
    if let Some(owner) = artifact
        .location
        .as_deref()
        .filter(|owner| !owner.is_empty())
    {
        detail.push_str(" · 装备于 ");
        detail.push_str(&equipped_owner_name(data, owner));
    }
    if artifact.lock == Some(true) {
        detail.push_str(" · 已锁定");
    }
    if !stats.is_empty() {
        detail.push_str(" · 副词条 ");
        detail.push_str(&stats);
    }
    let icon = icon_projection(
        data,
        target,
        "artifact",
        &artifact.set_key,
        Some(&artifact.slot_key),
    );
    let link = link_projection(data, target, "artifact", index);
    Row {
        index,
        key: artifact.set_key.clone(),
        name,
        subtitle,
        detail,
        type_label: slot_label(&artifact.slot_key).to_owned(),
        tag: "圣遗物",
        kind: "artifact",
        rarity: artifact.rarity,
        level: artifact.level,
        quantity: 0,
        icon,
        link,
        missing_text: target.map_or(Some("暂无对应资料"), |_| None),
    }
}

fn material_row(key: &str, amount: u32, index: usize, data: Option<&Data>) -> Row {
    let category = DisplayCategory::Materials;
    let (name, target) = resolved(data, key, category);
    let rarity = rarity_of(data, target);
    let type_label = data
        .zip(target)
        .and_then(|(data, entry)| data.material(entry))
        .map_or("材料", |material| material.category_text.as_str())
        .to_owned();
    let icon = icon_projection(data, target, "material", key, None);
    let link = link_projection(data, target, "material", index);
    Row {
        index,
        key: key.to_owned(),
        name,
        subtitle: format!("数量 {amount}"),
        detail: "背包材料".to_owned(),
        type_label,
        tag: "材料",
        kind: "material",
        rarity,
        level: 0,
        quantity: amount,
        icon,
        link,
        missing_text: target.map_or(Some("暂无对应资料"), |_| None),
    }
}

fn status_json(uid: &str, header: &Header, index: usize) -> Value {
    let time = snapshot_time_from_raw(&header.captured_at);
    let stale = time.as_ref().is_some_and(|time| time.stale);
    let kind = match (index, header.coverage) {
        (0, ALL) => "最新完整快照",
        (0, _) => "最新分类快照",
        _ => "历史快照",
    };
    json!({
        "index": index,
        "id": header.id,
        "capturedDisplay": time.as_ref().map_or_else(|| CaptureTime::format_display(&header.captured_at), |time| time.display.clone()),
        "capturedRelative": time.as_ref().map(|time| time.relative.clone()),
        "stale": stale,
        "sourceLabel": source_label(&header.source),
        "kind": kind,
        "coverage": header.coverage,
        "coverageLabel": categories_label(header.coverage),
        "uid": uid,
    })
}

fn history_json(header: &Header, index: usize) -> Value {
    let time = snapshot_time_from_raw(&header.captured_at);
    let display_time = time.as_ref().map_or_else(
        || CaptureTime::format_display(&header.captured_at),
        |time| time.display.clone(),
    );
    let source = source_label(&header.source);
    let label = if index == 0 {
        format!("最新背包快照 · {source} · {display_time}")
    } else {
        format!(
            "旧快照：{display_time} · {source} · {}",
            categories_label(header.coverage)
        )
    };
    json!({
        "index": index,
        "id": header.id,
        "label": label,
        "capturedDisplay": display_time,
        "sourceLabel": source,
        "coverage": header.coverage,
        "coverageLabel": categories_label(header.coverage),
        "isLatest": index == 0,
    })
}

fn sync_json(bridge: &InventoryState, profile: &Profile) -> Value {
    let matching = profile
        .active_uid
        .as_deref()
        .zip(profile.account.as_ref())
        .filter(|(uid, account)| *uid == account.uid.as_str());
    match matching {
        None => json!({
            "available": false,
            "unavailableText": "只有浏览 UID 与米游社授权 UID 一致时，才能同步材料。武器和圣遗物仍可从快照独立查看。",
            "running": false,
            "message": Value::Null,
        }),
        Some((_, account)) => {
            let state = bridge.sync.borrow();
            let message = state
                .message
                .as_ref()
                .filter(|(uid, _)| uid == &account.uid)
                .map(|(_, notice)| notice_json(notice));
            json!({
                "available": true,
                "accountUid": account.uid,
                "description": "通过当前米游社授权的养成计算器同步角色与武器培养材料，自动备份并保留已有武器与圣遗物记录。",
                "running": state.running,
                "message": message,
            })
        }
    }
}

fn empty_or_unavailable(message: impl AsRef<str>) -> Value {
    json!({
        "available": false,
        "error": message.as_ref(),
    })
}

/// Returns whether the bridge has a usable database and its display state.
fn snapshot_error(bridge: &InventoryState) -> Option<String> {
    bridge
        .db
        .as_ref()
        .err()
        .map(|error| format!("无法读取背包数据：{}", local_db(error)))
}

#[module]
#[expect(
    clippy::needless_pass_by_value,
    reason = "native module functions take JsValue arguments by value"
)]
impl InventoryBridge {
    /// Projects the current inventory snapshot page, history page and sync state.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one projection keeps validation, history, filtering, rows and sync state together"
    )]
    pub fn browse(request: Value) -> Value {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return empty_or_unavailable(error);
        }
        let Ok(db) = bridge.db.clone() else {
            return empty_or_unavailable("背包数据服务尚未就绪");
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return empty_or_unavailable(format!("无法读取本机数据：{}", local_db(&error)));
            }
        };
        let Some(uid) = profile.active_uid.clone() else {
            return json!({
                "available": true,
                "uid": Value::Null,
                "sync": sync_json(&bridge, &profile),
            });
        };
        let history = match store::list(&db, &uid) {
            Ok(history) => history,
            Err(error) => {
                return json!({
                    "available": true,
                    "uid": uid,
                    "historyTotal": 0,
                    "hasHistory": false,
                    "error": format!("无法读取背包快照：{}", local_db(&error)),
                    "sync": sync_json(&bridge, &profile),
                });
            }
        };
        let history_total = history.len();
        let requested_history_page = request
            .get("historyPage")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(0);
        let history_pages = history_total.div_ceil(HISTORY_PAGE_SIZE).max(1);
        let history_page = requested_history_page.min(history_pages - 1);
        let history_start = history_page * HISTORY_PAGE_SIZE;
        let history_items = history
            .iter()
            .enumerate()
            .skip(history_start)
            .take(HISTORY_PAGE_SIZE)
            .map(|(index, header)| history_json(header, index))
            .collect::<Vec<_>>();
        let category = parse_category(
            request
                .get("category")
                .and_then(Value::as_str)
                .unwrap_or("weapons"),
        );
        let order = parse_order(
            request
                .get("order")
                .and_then(Value::as_str)
                .unwrap_or("rarity"),
            category,
        );
        let selected_index = request
            .get("selectedIndex")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(0)
            .min(history_total.saturating_sub(1));
        let history_window = json!({
            "page": history_page,
            "pageCount": history_pages,
            "pageSize": HISTORY_PAGE_SIZE,
            "total": history_total,
            "status": format!("第 {} / {} 页", history_page + 1, history_pages),
            "items": history_items,
        });
        if history_total == 0 {
            return json!({
                "available": true,
                "uid": uid,
                "hasHistory": false,
                "historyTotal": 0,
                "history": history_window,
                "category": category.key(),
                "orders": category.orders_json(),
                "order": order.key(),
                "sync": sync_json(&bridge, &profile),
            });
        }
        let bit = category.bit();
        let selected_header = if selected_index == 0 {
            history
                .iter()
                .position(|header| header.coverage & bit != 0)
                .map(|index| (&history[index], index))
        } else {
            history
                .get(selected_index)
                .map(|header| (header, selected_index))
        };
        let Some((header, resolved_index)) = selected_header else {
            return json!({
                "available": true,
                "uid": uid,
                "hasHistory": true,
                "historyTotal": history_total,
                "history": history_window,
                "category": category.key(),
                "orders": category.orders_json(),
                "order": order.key(),
                "selectedIndex": selected_index,
                "categoryRecordsMissing": true,
                "missingText": format!("{}记录尚未采集", category.label()),
                "sync": sync_json(&bridge, &profile),
            });
        };
        let status = status_json(&uid, header, resolved_index);
        if header.coverage & bit == 0 {
            return json!({
                "available": true,
                "uid": uid,
                "hasHistory": true,
                "historyTotal": history_total,
                "history": history_window,
                "category": category.key(),
                "orders": category.orders_json(),
                "order": order.key(),
                "selectedIndex": resolved_index,
                "status": status,
                "missingText": format!("此旧快照未包含{}记录", category.label()),
                "sync": sync_json(&bridge, &profile),
            });
        }
        let inventory = match store::read(&db, &uid, header.id) {
            Ok(inventory) => inventory,
            Err(error) => {
                return json!({
                    "available": true,
                    "uid": uid,
                    "hasHistory": true,
                    "historyTotal": history_total,
                    "history": history_window,
                    "category": category.key(),
                    "orders": category.orders_json(),
                    "order": order.key(),
                    "selectedIndex": resolved_index,
                    "status": status,
                    "error": format!("无法读取背包快照：{}", local_db(&error)),
                    "sync": sync_json(&bridge, &profile),
                });
            }
        };
        let data = bridge
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let rows = collect_rows(&inventory, category, data.as_deref());
        let query = request
            .get("query")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned();
        let mut indices = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches(row, category, &query))
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        sort_rows(&mut indices, &rows, order);
        let total = indices.len();
        let page_size = request
            .get("pageSize")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(PAGE_SIZE)
            .clamp(1, MAX_PAGE_SIZE);
        let page_count = total.div_ceil(page_size).max(1);
        let requested_page = request
            .get("page")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(0);
        let page = requested_page.min(page_count - 1);
        let start = page.saturating_mul(page_size);
        let end = (start + page_size).min(total);
        let page_rows = indices
            .get(start..end)
            .unwrap_or(&[])
            .iter()
            .enumerate()
            .map(|(offset, &index)| row_json(&rows[index], start + offset))
            .collect::<Vec<_>>();
        let query_empty = query.is_empty();
        let empty_kind = if total == 0 {
            Some(if query_empty {
                "no-records"
            } else {
                "no-match"
            })
        } else {
            None
        };
        let empty_title = if total == 0 {
            Some(if query_empty {
                format!("此快照无{}记录", category.label())
            } else {
                format!("没有匹配的{}", category.label())
            })
        } else {
            None
        };
        let summary = if total == 0 {
            None
        } else {
            Some(format!(
                "{} · 共 {} 项 · 第 {}/{} 页 · {}",
                category.label(),
                total,
                page + 1,
                page_count,
                order.label()
            ))
        };
        json!({
            "available": true,
            "uid": uid,
            "hasHistory": true,
            "historyTotal": history_total,
            "history": history_window,
            "category": category.key(),
            "categoryLabel": category.label(),
            "orders": category.orders_json(),
            "order": order.key(),
            "selectedIndex": resolved_index,
            "status": status,
            "summary": summary,
            "total": total,
            "page": page,
            "pageCount": page_count,
            "pageSize": page_size,
            "rows": page_rows,
            "emptyKind": empty_kind,
            "emptyTitle": empty_title,
            "emptyMessage": if total == 0 {
                Some(if query_empty {
                    "该快照未包含这一类别的条目；可切换类别或导入覆盖该类别的快照。"
                } else {
                    "请调整名称、类型或品质关键词；也可以清除当前搜索条件。"
                })
            } else {
                None
            },
            "sync": sync_json(&bridge, &profile),
        })
    }

    /// Loads and caches one official item icon, or returns `null` when unavailable.
    #[must_use]
    pub async fn icon(request: Value) -> Option<String> {
        let bridge = bridge();
        let data = bridge.encyclopedia.as_ref()?.data().ok()?;
        let category = match request.get("category").and_then(Value::as_str)? {
            "weapons" => EncyclopediaCategory::Weapons,
            "artifact-sets" => EncyclopediaCategory::ArtifactSets,
            "materials" => EncyclopediaCategory::Materials,
            _ => return None,
        };
        let key = request.get("key").and_then(Value::as_str)?;
        let entry = item_icon::resolve_item_entry(&data, category, key)?;
        let slot = request.get("slot").and_then(Value::as_str);
        let url = if category == EncyclopediaCategory::ArtifactSets {
            item_icon::entry_icon_url_for_slot(&data, entry, slot)
        } else {
            item_icon::entry_icon_url(&data, entry)
        }?;
        let placeholder = item_icon::placeholder_for_entry(&data, entry);
        let cache = bridge.image_cache?;
        cache
            .load(&url, placeholder)
            .await
            .cached_path()
            .map(|path| path.to_string_lossy().into_owned())
    }

    /// Shows the system file picker for an inventory snapshot or UIAF file.
    #[must_use]
    pub async fn pick_file(kind: String) -> Value {
        let format: &'static str = if kind == "uiaf" {
            "UIAF"
        } else {
            "背包快照文件"
        };
        match crate::archive_json::pick_json_path(format).await {
            Ok(Some(path)) => json!({ "path": path.to_string_lossy().into_owned() }),
            Ok(None) => json!({ "path": Value::Null }),
            Err(error) => json!({ "path": Value::Null, "error": error }),
        }
    }

    /// Reads one inventory snapshot file into a pending import token.
    #[must_use]
    pub fn read_import(request: Value) -> Value {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return json!({ "ok": false, "message": danger_json(error) });
        }
        *bridge.pending.borrow_mut() = None;
        *bridge.preview.borrow_mut() = None;
        let path = request
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .trim_matches('"');
        if path.is_empty() {
            let notice = Notice::warning("请先选择背包快照文件");
            return json!({ "ok": false, "message": notice_json(&notice) });
        }
        let path_value = Path::new(path);
        let archive = match Archive::read(path_value) {
            Ok(archive) => Rc::new(archive),
            Err(error) => return json!({ "ok": false, "message": danger_json(error) }),
        };
        let token = bridge.next_token.get();
        bridge.next_token.set(token.saturating_add(1));
        let suggested_time = archive.suggested_time(path_value);
        let profile = match bridge.db.as_ref() {
            Ok(db) => match db.load_profile() {
                Ok(profile) => profile,
                Err(error) => return json!({ "ok": false, "message": danger_json(error) }),
            },
            Err(error) => return json!({ "ok": false, "message": danger_json(error) }),
        };
        let uids = profile.uids;
        let declared_uid = archive.uid.clone();
        let target_label = match archive.uid.as_deref() {
            Some(uid) if uids.iter().any(|candidate| candidate == uid) => {
                format!("文件声明游戏 UID：{uid}（仅写入该 UID）")
            }
            Some(uid) => format!("请先创建文件声明的 UID {uid} 数据空间"),
            None if uids.is_empty() => "请先创建导入目标的 UID 数据空间".to_owned(),
            None => "文件未声明 UID，请明确选择导入目标".to_owned(),
        };
        let captured = archive.captured_at.as_deref().map(|raw| {
            let display = capture_display(raw);
            match snapshot_time_from_raw(raw) {
                Some(time) => json!({
                    "display": display,
                    "relative": time.relative,
                    "text": format!("采集时间：{} · {}", time.display, time.relative),
                }),
                None => json!({
                    "display": CaptureTime::format_display(raw),
                    "relative": Value::Null,
                    "text": format!("采集时间：{}", CaptureTime::format_display(raw)),
                }),
            }
        });
        let counts = json!({
            "weapons": archive.inventory.weapons.len(),
            "artifacts": archive.inventory.artifacts.len(),
            "materials": archive.inventory.materials.len(),
        });
        let metadata = json!({
            "token": token,
            "sourceLabel": source_label(&archive.source),
            "sourceText": format!("来源：{}", source_label(&archive.source)),
            "declaredUid": declared_uid,
            "uids": uids,
            "targetLabel": target_label,
            "missingTarget": archive.uid.as_deref().is_some_and(|uid| !profile_uids_contains(&uids, uid)),
            "coverage": archive.coverage,
            "coverageLabel": categories_label(archive.coverage),
            "coverageText": format!("覆盖类别：{}", categories_label(archive.coverage)),
            "partialCoverage": archive.coverage != ALL,
            "partialText": format!(
                "文件包含：{}。未提供的类别保留本机记录。",
                categories_label(archive.coverage)
            ),
            "omittedCategories": archive.omitted_categories,
            "omittedText": (!archive.omitted_categories.is_empty()).then(|| {
                format!(
                    "文件未列出{}。请核对游戏内库存和扫描范围。",
                    archive.omitted_categories.join("、")
                )
            }),
            "captured": captured,
            "hasCapturedAt": archive.captured_at.is_some(),
            "suggestedTime": suggested_time,
            "counts": counts,
            "timezone": DISPLAY_TIMEZONE,
        });
        let pending = PendingImport {
            token,
            archive: Rc::clone(&archive),
        };
        *bridge.pending.borrow_mut() = Some(pending);
        json!({
            "ok": true,
            "token": token,
            "metadata": metadata,
        })
    }

    /// Computes one import preview without writing anything.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one preview keeps metadata validation, merge diff and warnings together"
    )]
    pub fn preview_import(request: Value) -> Value {
        let bridge = bridge();
        let Some(pending) = bridge
            .pending
            .borrow()
            .as_ref()
            .map(|pending| (pending.token, Rc::clone(&pending.archive)))
        else {
            return json!({ "ok": false, "message": danger_json("请先读取背包快照文件") });
        };
        let requested_token = request
            .get("token")
            .and_then(Value::as_u64)
            .unwrap_or(pending.0);
        if requested_token != pending.0 {
            return json!({ "ok": false, "message": danger_json("背包快照文件已变化，请重新读取") });
        }
        let uid = request
            .get("uid")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let timestamp = request
            .get("timestamp")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let omitted_confirmed = request
            .get("omittedConfirmed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let coverage = if omitted_confirmed {
            ALL
        } else {
            pending.1.coverage
        };
        let raw_time = pending.1.captured_at.as_deref().unwrap_or(timestamp);
        let captured_at = match CaptureTime::parse(raw_time) {
            Ok(captured_at) => captured_at,
            Err(error) => return json!({ "ok": false, "message": danger_json(error) }),
        };
        let Ok(db) = bridge.db.clone() else {
            return json!({ "ok": false, "message": danger_json("背包数据服务尚未就绪") });
        };
        let plan = match store::preview(&db, uid, &pending.1, &captured_at, coverage) {
            Ok(plan) => plan,
            Err(error) => return json!({ "ok": false, "message": danger_json(error) }),
        };
        let inventory = &pending.1.inventory;
        let counts = DisplayCategory::ALL
            .into_iter()
            .filter(|category| plan.coverage & category.bit() != 0)
            .map(|category| match category {
                DisplayCategory::Weapons => format!("武器 {} 件", inventory.weapons.len()),
                DisplayCategory::Artifacts => format!("圣遗物 {} 件", inventory.artifacts.len()),
                DisplayCategory::Materials => format!("材料 {} 种", inventory.materials.len()),
            })
            .collect::<Vec<_>>()
            .join(" · ");
        let current_summary = match plan.replaced.as_slice() {
            [] => None,
            [single] => Some(format!(
                "目标 UID 最新相关快照：{} · {}",
                capture_display(&single.captured_at),
                categories_label(single.coverage)
            )),
            multiple => Some(format!(
                "目标 UID 当前相关快照：{}",
                multiple
                    .iter()
                    .map(|header| {
                        format!(
                            "{}（{}）",
                            capture_display(&header.captured_at),
                            categories_label(header.coverage)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("、")
            )),
        };
        let (effect, effect_text, can_confirm) = match plan.effect {
            ImportEffect::Latest => ("latest", "导入后，各类别按采集时间显示最新记录。", true),
            ImportEffect::Historical => (
                "historical",
                "这份快照较旧，导入后可在历史中主动选择。",
                true,
            ),
            ImportEffect::Duplicate => ("duplicate", "这份背包快照已保存。", false),
        };
        let confirm_label = if plan.coverage == ALL {
            "备份并确认完整导入"
        } else {
            "备份并确认导入所含类别"
        };
        let confirm_hint = if plan.coverage == ALL {
            "请确认三类数据均已完整采集，且扫描时未筛掉装备。"
        } else {
            "请确认文件提供的类别已经完整采集。"
        };
        let preview_token = bridge.next_token.get();
        bridge.next_token.set(preview_token.saturating_add(1));
        let pending_token = pending.0;
        let preview_uid = plan.uid.clone();
        let preview_summary = format!("UID {} · {counts}", plan.uid);
        let preview_time = format!("待导入采集时间：{}", capture_display(&captured_at.original));
        *bridge.preview.borrow_mut() = Some(PendingPreview {
            token: preview_token,
            pending_token,
            archive: Rc::clone(&pending.1),
            captured_at,
            plan,
        });
        json!({
            "ok": true,
            "previewToken": preview_token,
            "uid": preview_uid,
            "summary": preview_summary,
            "timeText": preview_time,
            "currentSummary": current_summary,
            "effect": effect,
            "effectText": effect_text,
            "canConfirm": can_confirm,
            "confirmLabel": confirm_label,
            "confirmHint": confirm_hint,
        })
    }

    /// Backs up the replaced snapshots and commits the previewed import.
    #[must_use]
    pub fn commit_import(request: Value, _cx: &mut ModuleCx) -> Value {
        let bridge = bridge();
        let requested_token = request
            .get("token")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let requested_preview = request
            .get("previewToken")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let Some(preview) = bridge.preview.borrow_mut().take() else {
            return json!({ "ok": false, "message": danger_json("本机历史已变化，请重新预览") });
        };
        if preview.token != requested_preview
            || (requested_token != 0 && preview.pending_token != requested_token)
        {
            return json!({ "ok": false, "message": danger_json("本机历史已变化，请重新预览") });
        }
        let Ok(db) = bridge.db.clone() else {
            return json!({ "ok": false, "message": danger_json("背包数据服务尚未就绪") });
        };
        match store::import(&db, &preview.archive, &preview.captured_at, &preview.plan) {
            Ok(backups) => {
                bridge.changes.set(bridge.changes.get().saturating_add(1));
                if let Some(revision) = bridge.revision {
                    revision.update(|revision| *revision += 1);
                }
                let paths = backups
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join("、");
                let notice = Notice::success(format!(
                    "已导入 UID {} 的背包快照。导入前备份：{paths}",
                    preview.plan.uid,
                ));
                json!({ "ok": true, "message": notice_json(&notice), "backups": backups.iter().map(|path| path.display().to_string()).collect::<Vec<_>>() })
            }
            Err(error) => json!({
                "ok": false,
                "message": danger_json(format!("导入失败：{}", local_db(&error))),
            }),
        }
    }

    /// Clears any pending import files and previews.
    #[must_use]
    pub fn cancel_import() -> Value {
        let bridge = bridge();
        let had_pending = bridge.pending.borrow_mut().take().is_some()
            || bridge.preview.borrow_mut().take().is_some();
        if had_pending {
            let notice = Notice::info("已取消背包快照导入，本机背包记录未变更");
            json!({ "message": notice_json(&notice) })
        } else {
            json!({ "message": Value::Null })
        }
    }

    /// Synchronizes growth materials through the authorized `MiYouShe` calculator.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "the material sync keeps authorization, revision guards, save and status copy together"
    )]
    pub async fn sync_materials() -> Value {
        let bridge = bridge();
        let Ok(db) = bridge.db.clone() else {
            return json!({ "ok": false, "message": danger_json("背包数据服务尚未就绪") });
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return json!({ "ok": false, "message": danger_json(format!("无法读取本机数据：{}", local_db(&error))) });
            }
        };
        let Some(account) = profile.account.clone() else {
            let notice = danger_json("米游社材料同步失败：请先授权米游社账号");
            return json!({ "ok": false, "message": notice });
        };
        if profile.active_uid.as_deref() != Some(account.uid.as_str()) {
            let notice = danger_json("米游社材料同步失败：当前浏览 UID 与米游社授权 UID 不一致");
            return json!({ "ok": false, "message": notice });
        }
        if bridge.sync.borrow().running {
            return json!({ "ok": false, "message": danger_json("正在同步养成材料，请稍候") });
        }
        let grant = match db.grant(GrantScope::VerifiedWeb(&account)) {
            Ok(grant) => grant,
            Err(error) => {
                return json!({ "ok": false, "message": danger_json(format!("米游社材料同步失败：{}", local_db(&error))) });
            }
        };
        let Some(auth) = grant.authorization else {
            let notice =
                danger_json("米游社材料同步失败：米游社授权已变化或移除，请先重新检查授权");
            bridge.sync.borrow_mut().message = Some((
                account.uid.clone(),
                Notice::danger("米游社材料同步失败：米游社授权已变化或移除，请先重新检查授权"),
            ));
            return json!({ "ok": false, "message": notice });
        };
        let data = bridge
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let request = crate::launcher::MaterialSyncRequest {
            account: account.clone(),
            web_cookie: auth.cookie_header,
            data,
        };
        let uid = account.uid.clone();
        let starting_revision = bridge.changes.get();
        let starting_generation = {
            let mut state = bridge.sync.borrow_mut();
            state.generation = state.generation.saturating_add(1);
            state.running = true;
            state.message = None;
            state.generation
        };
        let miyoushe = bridge.miyoushe.clone();
        let result = miyoushe.sync_mihoyo_materials(request).await;
        {
            let mut state = bridge.sync.borrow_mut();
            if state.generation != starting_generation {
                return json!({ "ok": false, "cancelled": true, "message": Value::Null });
            }
            state.running = false;
        }
        if db
            .load_profile()
            .ok()
            .and_then(|profile| profile.account)
            .as_ref()
            != Some(&account)
        {
            let notice = Notice::warning("米游社授权已变化，本次材料同步结果未写入。");
            bridge.sync.borrow_mut().message = Some((uid.clone(), notice.clone()));
            return json!({ "ok": false, "message": notice_json(&notice) });
        }
        if bridge.changes.get() != starting_revision {
            let notice = Notice::warning("本机历史已变化，本次材料同步结果未写入，请重新同步。");
            bridge.sync.borrow_mut().message = Some((uid.clone(), notice.clone()));
            return json!({ "ok": false, "message": notice_json(&notice) });
        }
        match result {
            Ok(materials) => {
                let count = materials.len();
                let saved = CaptureTime::from_millis(chrono::Utc::now().timestamp_millis())
                    .and_then(|captured| {
                        store::save_synced_materials(
                            &db,
                            &account,
                            &captured,
                            "米游社养成计算器",
                            materials,
                        )
                    });
                match saved {
                    Ok((effect, backups)) => {
                        bridge.changes.set(bridge.changes.get().saturating_add(1));
                        let paths = backups
                            .iter()
                            .map(|path| path.display().to_string())
                            .collect::<Vec<_>>()
                            .join("、");
                        let note = if effect == ImportEffect::Historical {
                            "（已保存为历史快照，本机已有采集时间更晚的材料记录）"
                        } else {
                            ""
                        };
                        let notice = Notice::success(format!(
                            "已从米游社同步 UID {} 的 {count} 种材料{note}。同步前备份：{paths}",
                            account.uid
                        ));
                        bridge.sync.borrow_mut().message = Some((uid, notice.clone()));
                        json!({ "ok": true, "message": notice_json(&notice) })
                    }
                    Err(error) => {
                        let notice = danger(format!("保存米游社材料失败：{}", local_db(&error)));
                        bridge.sync.borrow_mut().message = Some((uid, notice.clone()));
                        json!({ "ok": false, "message": notice_json(&notice) })
                    }
                }
            }
            Err(error) => {
                let notice = danger(format!("米游社材料同步失败：{}", local_db(&error)));
                bridge.sync.borrow_mut().message = Some((uid, notice.clone()));
                json!({ "ok": false, "message": notice_json(&notice) })
            }
        }
    }

    /// Cancels an in-flight `MiYouShe` material sync without writing its result.
    #[must_use]
    pub fn cancel_sync() -> Value {
        let bridge = bridge();
        let active_uid = bridge
            .db
            .as_ref()
            .ok()
            .and_then(|db| db.load_profile().ok())
            .and_then(|profile| profile.active_uid);
        let mut state = bridge.sync.borrow_mut();
        if !state.running {
            return json!({ "message": Value::Null });
        }
        state.generation = state.generation.saturating_add(1);
        state.running = false;
        let notice = Notice::info("已取消材料同步，本次结果不会写入。");
        if let Some(uid) = active_uid {
            state.message = Some((uid, notice.clone()));
        }
        json!({ "message": notice_json(&notice) })
    }
}

fn profile_uids_contains(uids: &[String], uid: &str) -> bool {
    uids.iter().any(|candidate| candidate == uid)
}
