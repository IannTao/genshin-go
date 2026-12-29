//! Strongly typed projection bridge for the TSX inventory snapshot page.
//!
//! Snapshot history, category filtering, search, sorting, import previews and
//! writes stay in Rust. Only the current page of resolved item cards and the
//! lightweight status/history projection cross into `QuickJS`.

use super::{
    ALL, ARTIFACTS, MATERIALS, SnapshotDiff, WEAPONS,
    analysis::{self, CachedAnalysis, CachedEnhancement, EnhanceCache, TriageCache},
    archive::{Archive, Artifact, CaptureTime, Inventory, Weapon},
    slot_label, stat_label,
    store::{self, Header, ImportEffect},
};
use crate::tone::Tone;
use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Data, EntryRef},
    error_text::{Notice, danger, local_db},
    image_cache::ImageCache,
    item_icon,
    launcher::MiyoushePort,
    local_db::{GrantScope, LocalDb},
    profile::{Profile, snapshot_time_from_raw},
};
use artifact_engine::{
    BuildTarget, EnhanceQuery, EnhanceSort, TriageCategory, TriageLabels, TriageRuleKind,
    TriageSettings,
    builds::filters::FilterPlan,
    triage::{purpose_label, slot_label as engine_slot_label, stat_label as engine_stat_label},
};
use nsh_core::element::pick_save_path;
use nsh_core::file_dialog::{FileFilter, SaveDialog};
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
    triage_cache: Rc<RefCell<TriageCache>>,
    enhance_cache: Rc<RefCell<EnhanceCache>>,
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
        triage_cache: Rc::new(RefCell::new(TriageCache::default())),
        enhance_cache: Rc::new(RefCell::new(EnhanceCache::default())),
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
            triage_cache: Rc::new(RefCell::new(TriageCache::default())),
            enhance_cache: Rc::new(RefCell::new(EnhanceCache::default())),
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

fn parse_icon_category(value: &str) -> Option<EncyclopediaCategory> {
    match value {
        "weapons" => Some(EncyclopediaCategory::Weapons),
        "artifact-sets" => Some(EncyclopediaCategory::ArtifactSets),
        "materials" => Some(EncyclopediaCategory::Materials),
        "characters" => Some(EncyclopediaCategory::Characters),
        _ => None,
    }
}

fn reset_triage_settings_for(db: &LocalDb, uid: &str) -> Result<TriageSettings, String> {
    genshin_go_core::artifact::delete_triage_settings(db, uid)
        .map_err(|error| format!("无法重置整理设置：{}", local_db(&error)))?;
    Ok(TriageSettings::default())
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
    artifact: Option<Value>,
    slot_key: Option<String>,
    slot_label: Option<String>,
    set_key: Option<String>,
    main_stat_text: Option<String>,
    locked: bool,
    equipped: bool,
    owner_key: Option<String>,
    owner_name: Option<String>,
    owner_icon: Option<Value>,
}

#[derive(Default)]
struct BrowseFilters {
    rarity: Option<u8>,
    slot: Option<String>,
    set: Option<String>,
    weapon_type: Option<String>,
    locked: Option<bool>,
    equipped: Option<bool>,
}

impl BrowseFilters {
    fn from_request(request: &Value) -> Self {
        let text = |key: &str| {
            request
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty() && *value != "all")
                .map(str::to_owned)
        };
        let rarity = request.get("rarity").and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|text| text.parse::<u64>().ok()))
                .and_then(|value| u8::try_from(value).ok())
                .filter(|value| (1..=5).contains(value))
        });
        let state = |key: &str, yes: &str, no: &str| match request.get(key) {
            Some(Value::Bool(value)) => Some(*value),
            Some(Value::String(value)) if value == yes => Some(true),
            Some(Value::String(value)) if value == no => Some(false),
            _ => None,
        };
        Self {
            rarity,
            slot: text("slot"),
            set: text("set"),
            weapon_type: text("weaponType"),
            locked: state("locked", "locked", "unlocked"),
            equipped: state("equipped", "equipped", "unequipped"),
        }
    }

    fn is_active(&self) -> bool {
        self.rarity.is_some()
            || self.slot.is_some()
            || self.set.is_some()
            || self.weapon_type.is_some()
            || self.locked.is_some()
            || self.equipped.is_some()
    }

    fn matches(&self, row: &Row) -> bool {
        if self.rarity.is_some_and(|rarity| row.rarity != rarity) {
            return false;
        }
        if self
            .slot
            .as_deref()
            .is_some_and(|slot| row.slot_key.as_deref() != Some(slot))
        {
            return false;
        }
        if self.set.as_deref().is_some_and(|set| row.key != set) {
            return false;
        }
        if self
            .weapon_type
            .as_deref()
            .is_some_and(|weapon_type| row.type_label != weapon_type)
        {
            return false;
        }
        if self.locked.is_some_and(|locked| row.locked != locked) {
            return false;
        }
        if self
            .equipped
            .is_some_and(|equipped| row.equipped != equipped)
        {
            return false;
        }
        true
    }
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
        "artifact": row.artifact,
        "slotKey": row.slot_key,
        "slotLabel": row.slot_label,
        "setKey": row.set_key,
        "mainStatText": row.main_stat_text,
        "locked": row.locked,
        "equipped": row.equipped,
        "ownerKey": row.owner_key,
        "ownerName": row.owner_name,
        "ownerIcon": row.owner_icon,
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

fn character_projection(
    data: Option<&Data>,
    owner: Option<&str>,
) -> (Option<String>, Option<String>, Option<Value>) {
    let Some(owner) = owner.map(str::trim).filter(|value| !value.is_empty()) else {
        return (None, None, None);
    };
    let Some(data) = data else {
        return (Some(owner.to_owned()), Some("已装备角色".to_owned()), None);
    };
    let Some(entry) = item_icon::resolve_item_entry(data, EncyclopediaCategory::Characters, owner)
    else {
        return (Some(owner.to_owned()), Some("已装备角色".to_owned()), None);
    };
    let key = data.character(entry).map_or_else(
        || owner.to_owned(),
        |character| character.key.as_str().to_owned(),
    );
    let name = data.name(entry).to_owned();
    let icon = item_icon::character_icon_url(data, entry, None).map(|_| {
        json!({
            "category": "characters",
            "key": key,
            "slot": Value::Null,
        })
    });
    (Some(key), Some(name), icon)
}

fn character_icon_for_key(data: Option<&Data>, key: &str) -> Option<Value> {
    character_projection(data, Some(key)).2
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
    let owner = weapon.location.as_deref().filter(|owner| !owner.is_empty());
    let (owner_key, owner_name, owner_icon) = character_projection(data, owner);
    let detail = owner_name.as_ref().map_or_else(
        || {
            if weapon.lock == Some(true) {
                "未装备 · 已锁定".to_owned()
            } else {
                "未装备".to_owned()
            }
        },
        |owner| format!("装备于 {owner}"),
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
        artifact: None,
        slot_key: None,
        slot_label: None,
        set_key: None,
        main_stat_text: None,
        locked: weapon.lock == Some(true),
        equipped: owner_key.is_some(),
        owner_key,
        owner_name,
        owner_icon,
    }
}

fn artifact_value_text(key: &str, value: f64) -> String {
    let unit = if key.ends_with('_') { "%" } else { "" };
    if key.ends_with('_') {
        format!("{value:.1}{unit}")
    } else if (value.fract()).abs() < 1e-6 {
        format!("{value:.0}{unit}")
    } else {
        format!("{value:.2}{unit}")
    }
}

fn artifact_initial_substats(artifact: &Artifact) -> Option<u8> {
    let max_upgrade = artifact.rarity.min(5);
    let used = (artifact.level / 4).min(max_upgrade);
    let all_rolls = !artifact.substats.is_empty()
        && artifact.substats.iter().all(|stat| !stat.rolls.is_empty());
    if !all_rolls {
        return None;
    }
    let total: usize = artifact.substats.iter().map(|stat| stat.rolls.len()).sum();
    let candidate = total.checked_sub(usize::from(used))?;
    let count = u8::try_from(candidate).ok()?;
    (3..=4).contains(&count).then_some(count)
}

fn artifact_detail_json(artifact: &Artifact) -> Value {
    let initial = artifact_initial_substats(artifact);
    let substats = artifact
        .substats
        .iter()
        .filter(|stat| !stat.key.trim().is_empty() && stat.value > 0.0)
        .map(|stat| {
            let label = stat_label(&stat.key);
            let value = artifact_value_text(&stat.key, stat.value);
            let growth_count = (!stat.rolls.is_empty()).then_some(stat.rolls.len());
            let text = match growth_count {
                Some(count) => format!("{label} {value} · 成长 {count} 次"),
                None => format!("{label} {value}"),
            };
            json!({
                "key": stat.key,
                "label": label,
                "value": value,
                "growthCount": growth_count,
                "text": text,
            })
        })
        .collect::<Vec<_>>();
    let unactivated = artifact
        .unactivated_substats
        .iter()
        .filter(|stat| !stat.key.trim().is_empty() && stat.value > 0.0)
        .map(|stat| {
            let label = stat_label(&stat.key);
            let value = artifact_value_text(&stat.key, stat.value);
            json!({
                "key": stat.key,
                "label": label,
                "value": value,
                "text": format!("待激活 {label} {value}"),
            })
        })
        .collect::<Vec<_>>();
    json!({
        "initialLabel": initial.map(|count| format!("初始 {count} 词条")),
        "substats": substats,
        "unactivated": unactivated,
    })
}

fn artifact_row(artifact: &Artifact, index: usize, data: Option<&Data>) -> Row {
    let category = DisplayCategory::Artifacts;
    let (name, target) = resolved(data, &artifact.set_key, category);
    let subtitle = format!(
        "{} · {} 星 · +{}",
        slot_label(&artifact.slot_key),
        artifact.rarity,
        artifact.level
    );
    let main_stat = enhance_main_stat_text(&artifact.main_stat_key);
    let mut detail = format!("主词条 {main_stat}");
    let owner = artifact
        .location
        .as_deref()
        .filter(|owner| !owner.is_empty());
    let (owner_key, owner_name, owner_icon) = character_projection(data, owner);
    if let Some(owner) = &owner_name {
        detail.push_str(" · 装备于 ");
        detail.push_str(owner);
    }
    if artifact.lock == Some(true) {
        detail.push_str(" · 已锁定");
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
        artifact: Some(artifact_detail_json(artifact)),
        slot_key: Some(artifact.slot_key.clone()),
        slot_label: Some(slot_label(&artifact.slot_key).to_owned()),
        set_key: Some(artifact.set_key.clone()),
        main_stat_text: Some(main_stat),
        locked: artifact.lock == Some(true),
        equipped: owner_key.is_some(),
        owner_key,
        owner_name,
        owner_icon,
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
        artifact: None,
        slot_key: None,
        slot_label: None,
        set_key: None,
        main_stat_text: None,
        locked: false,
        equipped: false,
        owner_key: None,
        owner_name: None,
        owner_icon: None,
    }
}

fn export_summary_json(db: &LocalDb, uid: &str) -> Value {
    match store::latest_export_inventory(db, uid) {
        Ok(Some((captured_at, inventory, coverage))) => json!({
            "uid": uid,
            "weapons": inventory.weapons.len(),
            "artifacts": inventory.artifacts.len(),
            "materials": inventory.materials.len(),
            "coverage": coverage,
            "coverageLabel": categories_label(coverage),
            "capturedDisplay": capture_display(&captured_at),
        }),
        Ok(None) | Err(_) => Value::Null,
    }
}

fn artifact_set_options(rows: &[Row], data: Option<&Data>) -> Vec<Value> {
    let mut options: Vec<(String, String, usize, u8)> = Vec::new();
    for row in rows {
        if row.kind != "artifact" {
            continue;
        }
        if let Some(existing) = options.iter_mut().find(|entry| entry.0 == row.key) {
            existing.2 += 1;
            existing.3 = existing.3.max(row.rarity);
        } else {
            options.push((row.key.clone(), row.name.clone(), 1, row.rarity));
        }
    }
    options.sort_by(|left, right| right.2.cmp(&left.2).then_with(|| left.1.cmp(&right.1)));
    options
        .into_iter()
        .enumerate()
        .map(|(position, (key, label, count, rarity))| {
            let target = resolve_entry(data, &key, DisplayCategory::Artifacts);
            let icon = icon_projection(data, target, "artifact", &key, Some("flower"));
            json!({
                "key": key,
                "label": label,
                "count": count,
                "rarity": rarity,
                "icon": icon,
                "testId": format!("inventory-set-option-{key}"),
                "position": position,
            })
        })
        .collect()
}

fn material_delta_json(
    delta: &super::MaterialDelta,
    position: usize,
    data: Option<&Data>,
) -> Value {
    let row = material_row(&delta.key, delta.target, position, data);
    let mut value = row_json(&row, position);
    if let Value::Object(map) = &mut value {
        map.insert("base".into(), json!(delta.base));
        map.insert("target".into(), json!(delta.target));
        map.insert("delta".into(), json!(delta.delta()));
        map.insert(
            "testId".into(),
            json!(format!("inventory-compare-material-{position}")),
        );
    }
    value
}

#[expect(
    clippy::too_many_lines,
    reason = "one diff projection keeps comparable flags, material rows, weapons and artifact transitions together"
)]
fn diff_projection(diff: &SnapshotDiff, data: Option<&Data>) -> Value {
    let materials_comparable =
        diff.base_coverage & MATERIALS != 0 && diff.target_coverage & MATERIALS != 0;
    let weapons_comparable =
        diff.base_coverage & WEAPONS != 0 && diff.target_coverage & WEAPONS != 0;
    let artifacts_comparable =
        diff.base_coverage & ARTIFACTS != 0 && diff.target_coverage & ARTIFACTS != 0;

    let mora = materials_comparable
        .then(|| {
            diff.materials
                .iter()
                .find(|delta| delta.key == "Mora")
                .map(|delta| material_delta_json(delta, 0, data))
        })
        .flatten();
    let materials = if materials_comparable {
        diff.materials
            .iter()
            .filter(|delta| delta.key != "Mora")
            .enumerate()
            .map(|(position, delta)| material_delta_json(delta, position, data))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    let new_weapons = if weapons_comparable {
        diff.new_weapons
            .iter()
            .enumerate()
            .map(|(position, weapon)| {
                let row = weapon_row(weapon, position, data);
                let mut value = row_json(&row, position);
                if let Value::Object(map) = &mut value {
                    map.insert(
                        "testId".into(),
                        json!(format!("inventory-compare-weapon-{position}")),
                    );
                }
                value
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    let mut artifact_index = 0_usize;
    let mut upgraded_artifacts = Vec::new();
    if artifacts_comparable {
        for transition in &diff.upgraded_artifacts {
            let row = artifact_row(&transition.artifact, artifact_index, data);
            let mut value = row_json(&row, artifact_index);
            if let Value::Object(map) = &mut value {
                map.insert("transitionKind".into(), json!("upgrade"));
                map.insert("oldLevel".into(), json!(transition.old_level));
                map.insert("newLevel".into(), json!(transition.new_level));
                map.insert("oldSubstats".into(), json!(transition.old_substats));
                map.insert("newSubstats".into(), json!(transition.new_substats));
                map.insert(
                    "testId".into(),
                    json!(format!("inventory-compare-artifact-{artifact_index}")),
                );
            }
            upgraded_artifacts.push(value);
            artifact_index += 1;
        }
    }
    let mut new_artifacts = Vec::new();
    if artifacts_comparable {
        for artifact in &diff.new_artifacts {
            let row = artifact_row(artifact, artifact_index, data);
            let mut value = row_json(&row, artifact_index);
            if let Value::Object(map) = &mut value {
                map.insert("transitionKind".into(), json!("new"));
                map.insert("oldLevel".into(), Value::Null);
                map.insert("newLevel".into(), json!(artifact.level));
                map.insert("oldSubstats".into(), Value::Null);
                map.insert("newSubstats".into(), json!(artifact.substats.len()));
                map.insert(
                    "testId".into(),
                    json!(format!("inventory-compare-artifact-{artifact_index}")),
                );
            }
            new_artifacts.push(value);
            artifact_index += 1;
        }
    }

    json!({
        "base": {
            "id": diff.base_id,
            "capturedDisplay": capture_display(&diff.base_captured_at),
            "sourceLabel": source_label(&diff.base_source),
            "coverage": diff.base_coverage,
            "coverageLabel": categories_label(diff.base_coverage),
        },
        "target": {
            "id": diff.target_id,
            "capturedDisplay": capture_display(&diff.target_captured_at),
            "sourceLabel": source_label(&diff.target_source),
            "coverage": diff.target_coverage,
            "coverageLabel": categories_label(diff.target_coverage),
        },
        "comparable": {
            "materials": materials_comparable,
            "weapons": weapons_comparable,
            "artifacts": artifacts_comparable,
        },
        "mora": mora,
        "materials": materials,
        "newWeapons": new_weapons,
        "upgradedArtifacts": upgraded_artifacts,
        "newArtifacts": new_artifacts,
    })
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
            "unavailableText": "当前游戏 UID 与授权账号不一致，无法同步材料。",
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
                "description": "",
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

fn triage_labels(data: Option<&Data>) -> TriageLabels {
    let mut labels = TriageLabels::default();
    if let Some(data) = data {
        let catalog = data.catalog();
        for character in &catalog.characters {
            labels = labels.with_character(character.key.clone(), character.name.clone());
            for alias in character.good_key_aliases() {
                labels = labels.with_character(alias, character.name.clone());
            }
        }
        for set in &catalog.artifact_sets {
            labels = labels.with_set(set.key.clone(), set.name.clone());
        }
    }
    labels
}

fn resolve_triage_targets(
    db: &LocalDb,
    uid: &str,
    data: Option<&Data>,
) -> Result<Vec<BuildTarget>, String> {
    let saved = genshin_go_core::artifact::list_build_targets(db, uid)?;
    if !saved.is_empty() {
        return Ok(saved);
    }
    let data = data.ok_or_else(|| "游戏资料包尚未就绪".to_owned())?;
    artifact_engine::templates::builtin_templates(data.catalog())
        .map_err(|error| format!("无法载入默认配装目标：{error}"))
}

fn triage_settings_json(settings: TriageSettings) -> Value {
    json!({
        "protectFourStar": settings.protect_four_star,
        "protectHighLevel": settings.protect_high_level,
        "highLevelMin": settings.high_level_min,
        "protectEquipped": settings.protect_equipped,
    })
}

fn parse_triage_settings_update(
    current: TriageSettings,
    request: &Value,
) -> Result<TriageSettings, String> {
    let mut next = current;
    if let Some(value) = request.get("protectFourStar") {
        next.protect_four_star = value
            .as_bool()
            .ok_or_else(|| "整理设置格式无效".to_owned())?;
    }
    if let Some(value) = request.get("protectHighLevel") {
        next.protect_high_level = value
            .as_bool()
            .ok_or_else(|| "整理设置格式无效".to_owned())?;
    }
    if let Some(value) = request.get("protectEquipped") {
        next.protect_equipped = value
            .as_bool()
            .ok_or_else(|| "整理设置格式无效".to_owned())?;
    }
    if let Some(value) = request.get("highLevelMin") {
        let raw = value
            .as_u64()
            .and_then(|number| u8::try_from(number).ok())
            .ok_or_else(|| "高等级保护阈值需在 0 到 20 之间".to_owned())?;
        next.high_level_min = raw;
    }
    next.validate()
        .map_err(|_| "高等级保护阈值需在 0 到 20 之间".to_owned())?;
    Ok(next)
}

fn resolve_artifact_snapshot(
    db: &LocalDb,
    uid: &str,
    selected_index: usize,
) -> Result<(usize, i64), String> {
    let history = store::list(db, uid)?;
    if history.is_empty() {
        return Err("当前游戏 UID 暂无背包快照".to_owned());
    }
    let requested = selected_index.min(history.len().saturating_sub(1));
    let resolved = if requested == 0 {
        history
            .iter()
            .position(|header| header.coverage & ARTIFACTS != 0)
            .and_then(|index| history.get(index).map(|header| (index, header.id)))
    } else {
        history.get(requested).map(|header| (requested, header.id))
    };
    let Some((resolved_index, snapshot_id)) = resolved else {
        return Err("当前快照未包含圣遗物记录".to_owned());
    };
    let Some(header) = history.get(resolved_index) else {
        return Err("当前快照未包含圣遗物记录".to_owned());
    };
    if header.coverage & ARTIFACTS == 0 {
        return Err("当前快照未包含圣遗物记录".to_owned());
    }
    Ok((resolved_index, snapshot_id))
}

fn category_tone(category: TriageCategory) -> &'static str {
    match category {
        TriageCategory::Keep => "positive",
        TriageCategory::SuggestLock => "info",
        TriageCategory::SuggestUnlock => "warning",
        TriageCategory::Material => "neutral",
        TriageCategory::Protected => "accent",
    }
}

fn rule_kind_key(kind: TriageRuleKind) -> &'static str {
    match kind {
        TriageRuleKind::Protection => "protection",
        TriageRuleKind::Quality => "quality",
        TriageRuleKind::SupplyDemand => "supplyDemand",
        TriageRuleKind::SupplyGuarantee => "supplyGuarantee",
        TriageRuleKind::LockState => "lockState",
    }
}

fn parse_triage_filter(value: &str) -> Option<TriageCategory> {
    match value {
        "keep" => Some(TriageCategory::Keep),
        "suggestLock" => Some(TriageCategory::SuggestLock),
        "suggestUnlock" => Some(TriageCategory::SuggestUnlock),
        "material" => Some(TriageCategory::Material),
        "protected" => Some(TriageCategory::Protected),
        _ => None,
    }
}

fn triage_row_json(
    position: usize,
    index: usize,
    artifact: &artifact_engine::Artifact,
    result: &artifact_engine::TriageResult,
    data: Option<&Data>,
    labels: &TriageLabels,
) -> Value {
    let category = DisplayCategory::Artifacts;
    let (name, target) = resolved(data, artifact.set_key.as_str(), category);
    let slot_key = artifact.slot.as_key();
    let icon = icon_projection(
        data,
        target,
        "artifact",
        artifact.set_key.as_str(),
        Some(slot_key),
    );
    let link = link_projection(data, target, "artifact", index);
    let rules = result
        .rules
        .iter()
        .map(|rule| {
            json!({
                "kind": rule_kind_key(rule.kind),
                "text": rule.text,
            })
        })
        .collect::<Vec<_>>();
    let protected = result.category == TriageCategory::Protected;
    let target_label = (!protected)
        .then(|| {
            result.character_key.as_ref().map(|key| {
                let character = labels.character_name(key);
                result.purpose.as_deref().map_or_else(
                    || character.clone(),
                    |purpose| format!("{character}·{}", purpose_label(purpose)),
                )
            })
        })
        .flatten();
    let score_text = (!protected)
        .then(|| {
            result.score.map(|score| {
                format!(
                    "评分 {:.1} · 有效词条 {:.2}",
                    score.normalized_score, score.weighted_rolls
                )
            })
        })
        .flatten();
    let lock_text = if artifact.locked {
        "已锁定"
    } else {
        "未锁定"
    };
    let owner = artifact
        .location
        .as_ref()
        .map(artifact_engine::CharacterKey::as_str);
    let (owner_key, owner_name, owner_icon) = character_projection(data, owner);
    json!({
        "position": position,
        "index": index,
        "kind": "artifact",
        "key": artifact.set_key.as_str(),
        "name": name,
        "subtitle": format!(
            "{} · {} 星 · +{} · {lock_text}",
            engine_slot_label(artifact.slot),
            artifact.rarity,
            artifact.level
        ),
        "rarity": artifact.rarity,
        "level": artifact.level,
        "slotKey": slot_key,
        "slotLabel": engine_slot_label(artifact.slot),
        "mainStatText": enhance_main_stat_text(artifact.main_stat.as_key()),
        "locked": artifact.locked,
        "equipped": owner_key.is_some(),
        "ownerKey": owner_key,
        "ownerName": owner_name,
        "ownerIcon": owner_icon,
        "artifact": enhance_artifact_detail_json(artifact),
        "categoryKey": result.category.key(),
        "categoryLabel": result.category.label(),
        "categoryTone": category_tone(result.category),
        "targetLabel": target_label,
        "scoreText": score_text,
        "rules": rules,
        "icon": icon,
        "link": link,
        "missingText": target.map_or(Some("暂无对应资料"), |_| None),
        "cardTestId": format!("inventory-triage-card-{position}"),
        "titleTestId": format!("inventory-triage-title-{position}"),
        "subtitleTestId": format!("inventory-triage-subtitle-{position}"),
        "rulesTestId": format!("inventory-triage-rules-{position}"),
        "iconTestId": format!("inventory-triage-icon-{position}"),
    })
}

fn filter_targets_json(
    targets: &[artifact_engine::builds::filters::FilterTarget],
    labels: &TriageLabels,
    data: Option<&Data>,
) -> Value {
    let label_for = |target: &artifact_engine::builds::filters::FilterTarget| {
        let fallback = labels.character_name(&target.character_key);
        let character_name = data
            .and_then(|data| {
                item_icon::resolve_item_entry(
                    data,
                    EncyclopediaCategory::Characters,
                    target.character_key.as_str(),
                )
                .map(|entry| data.name(entry).to_owned())
            })
            .unwrap_or(fallback);
        (character_name, purpose_label(&target.purpose))
    };
    let items = targets
        .iter()
        .map(|target| {
            let (character_name, role) = label_for(target);
            let label = format!("{character_name}·{role}");
            let icon = character_icon_for_key(data, target.character_key.as_str());
            json!({
                "targetId": target.target_id,
                "label": label,
                "priority": target.priority,
                "characterKey": target.character_key.as_str(),
                "characterName": character_name,
                "purpose": target.purpose,
                "purposeLabel": role,
                "icon": icon,
            })
        })
        .collect::<Vec<_>>();
    let text = items
        .iter()
        .filter_map(|item| item["label"].as_str())
        .collect::<Vec<_>>()
        .join("、");
    json!({ "items": items, "text": text })
}

fn filters_json(plan: &FilterPlan, labels: &TriageLabels, data: Option<&Data>) -> Value {
    let sets = plan
        .sets
        .iter()
        .enumerate()
        .map(|(set_position, set)| {
            let set_key = set
                .set_key
                .as_ref()
                .map(|key| key.as_str().to_owned());
            let set_label = set
                .set_key
                .as_ref()
                .map_or_else(|| "不限套装".to_owned(), |key| labels.set_name(key));
            let set_target = set_key
                .as_deref()
                .and_then(|key| resolve_entry(data, key, DisplayCategory::Artifacts));
            let set_icon = set_key.as_deref().and_then(|key| {
                icon_projection(data, set_target, "artifact", key, Some("flower"))
            });
            let set_rarity = data
                .zip(set_target)
                .and_then(|(data, entry)| data.artifact_set(entry))
                .and_then(|set| set.rarities.iter().map(|rarity| rarity.value()).max())
                .unwrap_or(5);
            let slot_icon = |slot_key: &str| {
                set_key.as_deref().and_then(|key| {
                    icon_projection(
                        data,
                        set_target,
                        "artifact",
                        key,
                        Some(slot_key),
                    )
                })
            };
            let slots = set
                .slots
                .iter()
                .enumerate()
                .map(|(slot_position, slot)| {
                    let main_stats = slot
                        .main_stats
                        .iter()
                        .map(|stat| engine_stat_label(*stat))
                        .collect::<Vec<_>>();
                    let key_substats = slot
                        .key_substats
                        .iter()
                        .map(|stat| engine_stat_label(*stat))
                        .collect::<Vec<_>>();
                    let target_projection = filter_targets_json(&slot.targets, labels, data);
                    let substat_text = if key_substats.is_empty() {
                        "关键副词条：无".to_owned()
                    } else {
                        format!("关键副词条：{}", key_substats.join("、"))
                    };
                    let slot_key = slot.slot.as_key();
                    json!({
                        "slotKey": slot_key,
                        "slotLabel": engine_slot_label(slot.slot),
                        "slotIcon": slot_icon(slot_key),
                        "mainStats": main_stats,
                        "keySubstats": key_substats,
                        "mainText": format!("主词条：{}", main_stats.join(" / ")),
                        "substatText": substat_text,
                        "targetsText": format!("适用角色：{}", target_projection["text"].as_str().unwrap_or_default()),
                        "targets": target_projection["items"],
                        "cardTestId": format!("inventory-filter-slot-{set_position}-{slot_position}"),
                    })
                })
                .collect::<Vec<_>>();
            let set_targets = filter_targets_json(&set.targets, labels, data);
            json!({
                "setKey": set_key,
                "setLabel": set_label,
                "setRarity": set_rarity,
                "setIcon": set_icon,
                "slots": slots,
                "targets": set_targets["items"],
                "targetsText": format!("适用角色：{}", set_targets["text"].as_str().unwrap_or_default()),
                "cardTestId": format!("inventory-filter-set-{set_position}"),
            })
        })
        .collect::<Vec<_>>();
    json!({
        "targetCount": plan.target_count,
        "clauseCount": plan.clause_count,
        "sets": sets,
    })
}

fn build_analysis_projection(
    entry: &CachedAnalysis,
    resolved_index: usize,
    view: &str,
    filter: &str,
    page: usize,
    labels: &TriageLabels,
    data: Option<&Data>,
) -> Value {
    let summary = entry.report.summary;
    let summary_options = [
        ("all", "全部", summary.total),
        (
            "suggestLock",
            TriageCategory::SuggestLock.label(),
            summary.suggest_lock,
        ),
        (
            "suggestUnlock",
            TriageCategory::SuggestUnlock.label(),
            summary.suggest_unlock,
        ),
        ("keep", TriageCategory::Keep.label(), summary.keep),
        (
            "material",
            TriageCategory::Material.label(),
            summary.material,
        ),
        (
            "protected",
            TriageCategory::Protected.label(),
            summary.protected,
        ),
    ]
    .into_iter()
    .map(|(key, label, count)| json!({ "key": key, "label": label, "count": count }))
    .collect::<Vec<_>>();

    let triage = if view == "filters" {
        Value::Null
    } else {
        let filter_category = parse_triage_filter(filter);
        let matched = entry
            .report
            .results
            .iter()
            .zip(entry.artifacts.iter())
            .enumerate()
            .filter(|(_, (result, _))| {
                filter_category.is_none_or(|category| result.category == category)
            })
            .collect::<Vec<_>>();
        let total = matched.len();
        let page_count = total.div_ceil(PAGE_SIZE).max(1);
        let current_page = page.min(page_count.saturating_sub(1));
        let start = current_page.saturating_mul(PAGE_SIZE);
        let end = (start + PAGE_SIZE).min(total);
        let rows = matched
            .get(start..end)
            .unwrap_or(&[])
            .iter()
            .enumerate()
            .map(|(offset, (index, (result, artifact)))| {
                triage_row_json(start + offset, *index, artifact, result, data, labels)
            })
            .collect::<Vec<_>>();
        json!({
            "filter": filter,
            "total": total,
            "page": current_page,
            "pageCount": page_count,
            "pageSize": PAGE_SIZE,
            "rows": rows,
        })
    };
    let filters = if view == "filters" {
        filters_json(&entry.filters, labels, data)
    } else {
        Value::Null
    };
    json!({
        "available": true,
        "uid": entry.uid,
        "selectedIndex": resolved_index,
        "summary": summary_options,
        "settings": triage_settings_json(entry.settings),
        "triage": triage,
        "filters": filters,
    })
}

fn target_display_label(
    labels: &TriageLabels,
    summary: &artifact_engine::EnhanceTargetSummary,
) -> String {
    format!(
        "{}·{}",
        labels.character_name(&summary.character_key),
        purpose_label(&summary.purpose)
    )
}

fn prediction_display_label(
    labels: &TriageLabels,
    prediction: &artifact_engine::EnhancePrediction,
) -> String {
    format!(
        "{}·{}",
        labels.character_name(&prediction.character_key),
        purpose_label(&prediction.purpose)
    )
}

fn enhance_main_stat_text(key: &str) -> String {
    if key.ends_with('_') {
        let label = stat_label(key);
        if label.ends_with("百分比") || label.ends_with("加成") || label.ends_with("效率") {
            label.to_owned()
        } else {
            format!("{label}%")
        }
    } else {
        stat_label(key).to_owned()
    }
}

fn enhance_artifact_detail_json(artifact: &artifact_engine::Artifact) -> Value {
    let substats = artifact
        .substats
        .iter()
        .filter(|stat| stat.value > 0.0 || !stat.rolls.is_empty())
        .map(|stat| {
            let key = stat.key.as_key();
            let label = stat_label(key);
            let value = artifact_value_text(key, stat.value);
            let growth_count = (!stat.rolls.is_empty()).then_some(stat.rolls.len());
            let text = match growth_count {
                Some(count) => format!("{label} {value} · 成长 {count} 次"),
                None => format!("{label} {value}"),
            };
            json!({
                "key": key,
                "label": label,
                "value": value,
                "growthCount": growth_count,
                "text": text,
            })
        })
        .collect::<Vec<_>>();
    let unactivated = artifact
        .unactivated_substats
        .iter()
        .filter(|stat| !stat.key.as_key().trim().is_empty())
        .map(|stat| {
            let key = stat.key.as_key();
            let label = stat_label(key);
            let value = artifact_value_text(key, stat.value);
            let text = if stat.value > 0.0 {
                format!("待激活 {label} {value}")
            } else {
                format!("待激活 {label}")
            };
            json!({
                "key": key,
                "label": label,
                "value": value,
                "growthCount": Value::Null,
                "text": text,
            })
        })
        .collect::<Vec<_>>();
    let state = artifact.upgrade_state();
    let initial_label = state
        .exact_rolls
        .then(|| format!("初始 {} 词条", state.initial_substat_count));
    json!({
        "initialLabel": initial_label,
        "substats": substats,
        "unactivated": unactivated,
    })
}

fn parse_enhance_target(request: &Value) -> Option<String> {
    request
        .get("targetId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "all")
        .map(str::to_owned)
}

fn parse_enhance_sort(request: &Value) -> EnhanceSort {
    match request.get("sort").and_then(Value::as_str) {
        Some("probability") => EnhanceSort::Probability,
        _ => EnhanceSort::ExpectedGain,
    }
}

fn parse_excluded_ids(request: &Value) -> std::collections::BTreeSet<artifact_engine::ArtifactId> {
    let mut excluded = std::collections::BTreeSet::new();
    if let Some(items) = request.get("excludedIds").and_then(Value::as_array) {
        for raw in items.iter().filter_map(Value::as_str) {
            if let Ok(id) = artifact_engine::ArtifactId::new(raw) {
                excluded.insert(id);
            }
        }
    }
    excluded
}

#[expect(
    clippy::too_many_lines,
    reason = "one projection keeps target options, paged rows, labels and artifact detail fields together"
)]
fn build_enhance_projection(
    entry: &CachedEnhancement,
    resolved_index: usize,
    request: &Value,
    labels: &TriageLabels,
    data: Option<&Data>,
) -> Value {
    let target_id = parse_enhance_target(request);
    let sort = parse_enhance_sort(request);
    let excluded_ids = parse_excluded_ids(request);
    let page = request
        .get("page")
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .unwrap_or(0);
    let query = EnhanceQuery {
        target_id: target_id.clone(),
        sort,
        excluded_ids: excluded_ids.clone(),
        page,
        page_size: PAGE_SIZE,
    };
    let page_result = entry.analysis.query(&query);
    let targets = entry
        .analysis
        .targets
        .iter()
        .map(|summary| {
            let count = entry
                .analysis
                .candidates
                .iter()
                .filter(|candidate| !excluded_ids.contains(&candidate.artifact_id))
                .filter(|candidate| {
                    candidate
                        .predictions
                        .iter()
                        .any(|prediction| prediction.target_id == summary.target_id)
                })
                .count();
            let character_name = labels.character_name(&summary.character_key);
            json!({
                "targetId": summary.target_id,
                "label": target_display_label(labels, summary),
                "characterKey": summary.character_key.as_str(),
                "characterName": character_name,
                "icon": character_icon_for_key(data, summary.character_key.as_str()),
                "purpose": summary.purpose,
                "priority": summary.priority,
                "baselineAvailable": summary.baseline_available,
                "baselineScore": summary.baseline_score,
                "count": count,
            })
        })
        .collect::<Vec<_>>();
    let rows_start = page_result.page.saturating_mul(page_result.page_size);
    let rows = page_result
        .candidates
        .iter()
        .enumerate()
        .map(|(offset, candidate)| {
            let position = rows_start + offset;
            let source = entry
                .artifacts
                .iter()
                .enumerate()
                .find(|(_, artifact)| artifact.id == candidate.artifact_id);
            let source_index = source.map_or(position, |(index, _)| index);
            let prediction = target_id
                .as_deref()
                .and_then(|wanted| {
                    candidate
                        .predictions
                        .iter()
                        .find(|prediction| prediction.target_id == wanted)
                })
                .or_else(|| candidate.predictions.first());
            let source_artifact = source.map(|(_, artifact)| artifact);
            let owner = source_artifact
                .and_then(|artifact| artifact.location.as_ref())
                .map(artifact_engine::CharacterKey::as_str);
            let (owner_key, owner_name, owner_icon) = character_projection(data, owner);
            let target_character_key = prediction.map(|item| item.character_key.as_str().to_owned());
            let target_character_name =
                prediction.map(|item| labels.character_name(&item.character_key));
            let target_icon = prediction
                .and_then(|item| character_icon_for_key(data, item.character_key.as_str()));
            let (name, target_entry) = resolved(data, candidate.set_key.as_str(), DisplayCategory::Artifacts);
            let icon = icon_projection(
                data,
                target_entry,
                "artifact",
                candidate.set_key.as_str(),
                Some(candidate.slot.as_key()),
            );
            let link = link_projection(data, target_entry, "artifact", source_index);
            let detail = source_artifact.map(enhance_artifact_detail_json);
            let target_labels: Vec<String> = candidate
                .predictions
                .iter()
                .map(|item| prediction_display_label(labels, item))
                .collect();
            let primary_label = prediction.map(|item| prediction_display_label(labels, item));
            let other_labels: Vec<String> = primary_label.as_ref().map_or_else(
                Vec::new,
                |primary| {
                    let mut others = Vec::new();
                    let mut seen = std::collections::BTreeSet::new();
                    seen.insert(primary.clone());
                    for item in &candidate.predictions {
                        let label = prediction_display_label(labels, item);
                        if seen.insert(label.clone()) {
                            others.push(label);
                        }
                    }
                    others
                },
            );
            let mut value = json!({
                "position": position,
                "index": source_index,
                "artifactId": candidate.artifact_id.as_str(),
                "kind": "artifact",
                "key": candidate.set_key.as_str(),
                "name": name,
                "subtitle": format!(
                    "{} · {} 星 · +{}",
                    engine_slot_label(candidate.slot),
                    candidate.rarity,
                    candidate.level
                ),
                "rarity": candidate.rarity,
                "level": candidate.level,
                "slotLabel": engine_slot_label(candidate.slot),
                "mainStatText": format!("主词条 {}", enhance_main_stat_text(candidate.main_stat.as_key())),
                "nextCheckpoint": candidate.next_checkpoint,
                "maxLevel": candidate.max_level,
                "exactRolls": candidate.exact_rolls,
                "missingRolls": candidate.missing_rolls,
                "starter": prediction.is_some_and(|item| !item.baseline_available),
                "improvementProbability": prediction.and_then(|item| item.improvement_probability),
                "expectedPositiveGain": prediction.and_then(|item| item.expected_positive_gain),
                "starterProbability": prediction.and_then(|item| item.starter_probability),
                "starterThreshold": prediction.map(|item| item.starter_threshold),
                "maxGain": prediction.map_or(0.0, |item| item.max_gain),
                "targetLabel": primary_label,
                "otherTargetLabels": other_labels,
                "targetLabels": target_labels,
                "artifact": detail,
                "icon": icon,
                "link": link,
                "missingText": target_entry.map_or(Some("暂无对应资料"), |_| None),
                "cardTestId": format!("inventory-enhance-card-{position}"),
                "titleTestId": format!("inventory-enhance-title-{position}"),
                "subtitleTestId": format!("inventory-enhance-subtitle-{position}"),
                "probabilityTestId": format!("inventory-enhance-chance-{position}"),
                "gainTestId": format!("inventory-enhance-gain-{position}"),
                "checkpointTestId": format!("inventory-enhance-checkpoint-{position}"),
                "targetsTestId": format!("inventory-enhance-targets-{position}"),
                "removeTestId": format!("inventory-enhance-remove-{position}"),
                "iconTestId": format!("inventory-enhance-icon-{position}"),
            });
            if let Value::Object(map) = &mut value {
                map.insert("slotKey".into(), json!(candidate.slot.as_key()));
                map.insert("locked".into(), json!(source_artifact.is_some_and(|artifact| artifact.locked)));
                map.insert("equipped".into(), json!(owner_key.is_some()));
                map.insert("ownerKey".into(), json!(owner_key));
                map.insert("ownerName".into(), json!(owner_name));
                map.insert("ownerIcon".into(), json!(owner_icon));
                map.insert("targetCharacterKey".into(), json!(target_character_key));
                map.insert("targetCharacterName".into(), json!(target_character_name));
                map.insert("targetIcon".into(), json!(target_icon));
            }
            value
        })
        .collect::<Vec<_>>();
    json!({
        "available": true,
        "uid": entry.uid,
        "selectedIndex": resolved_index,
        "targetId": target_id.unwrap_or_else(|| "all".to_owned()),
        "sort": match sort {
            EnhanceSort::ExpectedGain => "expectedGain",
            EnhanceSort::Probability => "probability",
        },
        "targets": targets,
        "total": page_result.total,
        "page": page_result.page,
        "pageCount": page_result.page_count,
        "pageSize": page_result.page_size,
        "excludedCount": page_result.excluded_count,
        "rows": rows,
    })
}

async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        return handle
            .spawn_blocking(work)
            .await
            .map_err(|error| format!("后台分析任务失败：{error}"));
    }
    let (sender, receiver) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("genshin-go-inventory-analysis".into())
        .spawn(move || {
            let _ = sender.send(work());
        })
        .map_err(|error| format!("无法启动后台分析任务：{error}"))?;
    receiver
        .await
        .map_err(|error| format!("后台分析任务中断：{error}"))
}

fn analysis_error(message: impl AsRef<str>) -> Value {
    json!({
        "available": true,
        "error": message.as_ref(),
    })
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
        #[cfg(feature = "fixture")]
        crate::fixture::record_inventory_browse();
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
                "exportSummary": Value::Null,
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
                "exportSummary": export_summary_json(&db, &uid),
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
                "exportSummary": export_summary_json(&db, &uid),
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
                    "exportSummary": export_summary_json(&db, &uid),
                    "sync": sync_json(&bridge, &profile),
                });
            }
        };
        let data = bridge
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let rows = collect_rows(&inventory, category, data.as_deref());
        let set_options = if category == DisplayCategory::Artifacts {
            artifact_set_options(&rows, data.as_deref())
        } else {
            Vec::new()
        };
        let query = request
            .get("query")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned();
        let filters = BrowseFilters::from_request(&request);
        let mut indices = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches(row, category, &query) && filters.matches(row))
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
        let no_match = !query.is_empty() || filters.is_active();
        let empty_kind = if total == 0 {
            Some(if no_match { "no-match" } else { "no-records" })
        } else {
            None
        };
        let empty_title = if total == 0 {
            Some(if no_match {
                format!("没有符合条件的{}", category.label())
            } else {
                format!("此快照无{}记录", category.label())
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
            "setOptions": set_options,
            "emptyKind": empty_kind,
            "emptyTitle": empty_title,
            "emptyMessage": Value::Null,
            "exportSummary": export_summary_json(&db, &uid),
            "sync": sync_json(&bridge, &profile),
        })
    }

    /// Computes paged artifact triage rows and merged filter rules off the UI
    /// thread, caching one bounded analysis per `(uid, snapshot_id)`.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one async projection coordinates snapshot resolution, cached analysis, settings and paging"
    )]
    pub async fn triage(request: Value) -> Value {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return analysis_error(error);
        }
        let Ok(db) = bridge.db.clone() else {
            return analysis_error("背包数据服务尚未就绪");
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return analysis_error(format!("无法读取本机数据：{}", local_db(&error)));
            }
        };
        let Some(uid) = profile.active_uid.clone() else {
            return json!({ "available": true, "uid": Value::Null });
        };
        let selected_index = request
            .get("selectedIndex")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(0);
        let view = if request.get("view").and_then(Value::as_str) == Some("filters") {
            "filters"
        } else {
            "triage"
        };
        let filter = request
            .get("filter")
            .and_then(Value::as_str)
            .unwrap_or("all")
            .to_owned();
        let page = request
            .get("page")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(0);
        let (resolved_index, snapshot_id) =
            match resolve_artifact_snapshot(&db, &uid, selected_index) {
                Ok(resolved) => resolved,
                Err(error) => {
                    return analysis_error(format!("无法读取背包快照：{}", local_db(&error)));
                }
            };
        let settings = match genshin_go_core::artifact::load_triage_settings(&db, &uid) {
            Ok(settings) => settings,
            Err(error) => {
                return analysis_error(format!("无法读取整理设置：{}", local_db(&error)));
            }
        };
        let data = bridge
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let targets = match resolve_triage_targets(&db, &uid, data.as_deref()) {
            Ok(targets) => targets,
            Err(error) => return analysis_error(format!("无法载入配装目标：{}", local_db(&error))),
        };
        let labels = triage_labels(data.as_deref());
        let cached = {
            let cache = bridge.triage_cache.borrow();
            cache.get(&uid, snapshot_id, settings).map(|entry| {
                build_analysis_projection(
                    entry,
                    resolved_index,
                    view,
                    &filter,
                    page,
                    &labels,
                    data.as_deref(),
                )
            })
        };
        if let Some(value) = cached {
            return value;
        }
        let db_clone = db.clone();
        let uid_clone = uid.clone();
        let targets_clone = targets.clone();
        let labels_clone = labels.clone();
        let computed = run_blocking(move || {
            analysis::analyze_snapshot(
                &db_clone,
                &uid_clone,
                snapshot_id,
                &targets_clone,
                settings,
                &labels_clone,
            )
        })
        .await;
        let computed = match computed {
            Ok(Ok(computed)) => computed,
            Ok(Err(error)) => {
                return analysis_error(format!("无法计算整理结果：{}", local_db(&error)));
            }
            Err(error) => return analysis_error(error),
        };
        let estimated_bytes =
            analysis::estimate_bytes(&computed.artifacts, &computed.report, &computed.filters);
        let entry = CachedAnalysis {
            uid: uid.clone(),
            snapshot_id,
            settings,
            artifacts: computed.artifacts,
            report: computed.report,
            filters: computed.filters,
            estimated_bytes,
        };
        let projection = build_analysis_projection(
            &entry,
            resolved_index,
            view,
            &filter,
            page,
            &labels,
            data.as_deref(),
        );
        bridge.triage_cache.borrow_mut().insert(entry);
        projection
    }

    /// Computes paged enhancement recommendations off the UI thread, caching one
    /// bounded analysis per `(uid, snapshot_id)` and applying session exclusions
    /// without touching inventory or lock state.
    #[must_use]
    pub async fn enhance(request: Value) -> Value {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return analysis_error(error);
        }
        let Ok(db) = bridge.db.clone() else {
            return analysis_error("背包数据服务尚未就绪");
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return analysis_error(format!("无法读取本机数据：{}", local_db(&error)));
            }
        };
        let Some(uid) = profile.active_uid.clone() else {
            return json!({ "available": true, "uid": Value::Null });
        };
        let selected_index = request
            .get("selectedIndex")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(0);
        let (resolved_index, snapshot_id) =
            match resolve_artifact_snapshot(&db, &uid, selected_index) {
                Ok(resolved) => resolved,
                Err(error) => {
                    return analysis_error(format!("无法读取背包快照：{}", local_db(&error)));
                }
            };
        let data = bridge
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let targets = match resolve_triage_targets(&db, &uid, data.as_deref()) {
            Ok(targets) => targets,
            Err(error) => return analysis_error(format!("无法载入配装目标：{}", local_db(&error))),
        };
        let labels = triage_labels(data.as_deref());
        let cached = {
            let cache = bridge.enhance_cache.borrow();
            cache.get(&uid, snapshot_id).map(|entry| {
                build_enhance_projection(entry, resolved_index, &request, &labels, data.as_deref())
            })
        };
        if let Some(value) = cached {
            return value;
        }
        let db_clone = db.clone();
        let uid_clone = uid.clone();
        let targets_clone = targets.clone();
        let computed = run_blocking(move || {
            analysis::analyze_enhance_snapshot(&db_clone, &uid_clone, snapshot_id, &targets_clone)
        })
        .await;
        let computed = match computed {
            Ok(Ok(computed)) => computed,
            Ok(Err(error)) => {
                return analysis_error(format!("无法计算强化推荐：{}", local_db(&error)));
            }
            Err(error) => return analysis_error(error),
        };
        let estimated_bytes =
            analysis::estimate_enhance_bytes(&computed.artifacts, &computed.analysis);
        let entry = CachedEnhancement {
            uid: uid.clone(),
            snapshot_id,
            artifacts: computed.artifacts,
            analysis: computed.analysis,
            estimated_bytes,
        };
        let projection =
            build_enhance_projection(&entry, resolved_index, &request, &labels, data.as_deref());
        bridge.enhance_cache.borrow_mut().insert(entry);
        projection
    }

    /// Persists triage protection switches and the high-level threshold.
    #[must_use]
    pub fn save_triage_settings(request: Value) -> Value {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return json!({ "ok": false, "message": danger_json(error) });
        }
        let Ok(db) = bridge.db.clone() else {
            return json!({ "ok": false, "message": danger_json("背包数据服务尚未就绪") });
        };
        let uid = match db.load_profile() {
            Ok(profile) => profile.active_uid,
            Err(error) => {
                return json!({
                    "ok": false,
                    "message": danger_json(format!("无法读取本机数据：{}", local_db(&error))),
                });
            }
        };
        let Some(uid) = uid else {
            return json!({ "ok": false, "message": danger_json("请先选择游戏 UID") });
        };
        let current = match genshin_go_core::artifact::load_triage_settings(&db, &uid) {
            Ok(settings) => settings,
            Err(error) => {
                return json!({
                    "ok": false,
                    "message": danger_json(format!("无法读取整理设置：{}", local_db(&error))),
                });
            }
        };
        let next = match parse_triage_settings_update(current, &request) {
            Ok(settings) => settings,
            Err(error) => {
                return json!({ "ok": false, "message": danger_json(error) });
            }
        };
        if let Err(error) = genshin_go_core::artifact::save_triage_settings(&db, &uid, &next) {
            return json!({
                "ok": false,
                "message": danger_json(format!("无法保存整理设置：{}", local_db(&error))),
            });
        }
        json!({ "ok": true, "settings": triage_settings_json(next) })
    }

    /// Restores default triage protection settings for the active UID.
    #[must_use]
    pub fn reset_triage_settings() -> Value {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return json!({ "ok": false, "message": danger_json(error) });
        }
        let Ok(db) = bridge.db.clone() else {
            return json!({ "ok": false, "message": danger_json("背包数据服务尚未就绪") });
        };
        let uid = match db.load_profile() {
            Ok(profile) => profile.active_uid,
            Err(error) => {
                return json!({
                    "ok": false,
                    "message": danger_json(format!("无法读取本机数据：{}", local_db(&error))),
                });
            }
        };
        let Some(uid) = uid else {
            return json!({ "ok": false, "message": danger_json("请先选择游戏 UID") });
        };
        let settings = match reset_triage_settings_for(&db, &uid) {
            Ok(settings) => settings,
            Err(error) => {
                return json!({ "ok": false, "message": danger_json(error) });
            }
        };
        bridge.changes.set(bridge.changes.get().saturating_add(1));
        json!({ "ok": true, "settings": triage_settings_json(settings) })
    }

    /// Compares two saved inventory snapshots without writing anything.
    #[must_use]
    pub fn diff_snapshots(request: Value) -> Value {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return json!({ "available": false, "error": error });
        }
        let Ok(db) = bridge.db.clone() else {
            return json!({ "available": false, "error": "背包数据服务尚未就绪" });
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return json!({
                    "available": false,
                    "error": format!("无法读取本机数据：{}", local_db(&error)),
                });
            }
        };
        let Some(uid) = profile.active_uid.clone() else {
            return json!({
                "available": true,
                "uid": Value::Null,
                "enough": false,
                "total": 0,
                "history": [],
                "sync": sync_json(&bridge, &profile),
            });
        };
        let history = match store::list(&db, &uid) {
            Ok(history) => history,
            Err(error) => {
                return json!({
                    "available": false,
                    "error": format!("无法读取背包快照：{}", local_db(&error)),
                });
            }
        };
        let total = history.len();
        let history_items = history
            .iter()
            .enumerate()
            .map(|(index, header)| history_json(header, index))
            .collect::<Vec<_>>();
        if total < 2 {
            return json!({
                "available": true,
                "uid": uid,
                "enough": false,
                "total": total,
                "history": history_items,
                "error": Value::Null,
                "sync": sync_json(&bridge, &profile),
            });
        }
        let parse_id = |key: &str| {
            request.get(key).and_then(|value| {
                value
                    .as_i64()
                    .or_else(|| value.as_u64().and_then(|id| i64::try_from(id).ok()))
                    .or_else(|| value.as_str().and_then(|text| text.parse::<i64>().ok()))
            })
        };
        let target_id = parse_id("targetId").unwrap_or(history[0].id);
        let base_id = parse_id("baseId").unwrap_or_else(|| history[1].id);
        let diff = match super::diff_snapshots(&db, &uid, base_id, target_id) {
            Ok(diff) => diff,
            Err(error) => {
                return json!({
                    "available": true,
                    "uid": uid,
                    "enough": true,
                    "total": total,
                    "history": history_items,
                    "error": error,
                    "sync": sync_json(&bridge, &profile),
                });
            }
        };
        let data = bridge
            .encyclopedia
            .as_ref()
            .and_then(|encyclopedia| encyclopedia.data().ok());
        let projection = diff_projection(&diff, data.as_deref());
        let mut value = json!({
            "available": true,
            "uid": uid,
            "enough": true,
            "total": total,
            "history": history_items,
            "baseId": diff.base_id,
            "targetId": diff.target_id,
            "error": Value::Null,
            "sync": sync_json(&bridge, &profile),
        });
        if let (Value::Object(target), Value::Object(projection)) = (&mut value, projection) {
            target.extend(projection);
        }
        value
    }

    /// Writes the latest combined inventory snapshot through the system save
    /// dialog using the standard export encoding.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "export keeps profile lookup, empty-snapshot guard, save dialog and result notice together"
    )]
    pub async fn export_snapshot() -> Value {
        let bridge = bridge();
        if let Some(error) = snapshot_error(&bridge) {
            return json!({
                "ok": false,
                "status": "failed",
                "message": danger_json(error),
            });
        }
        let Ok(db) = bridge.db.clone() else {
            return json!({
                "ok": false,
                "status": "failed",
                "message": danger_json("背包数据服务尚未就绪"),
            });
        };
        let profile = match db.load_profile() {
            Ok(profile) => profile,
            Err(error) => {
                return json!({
                    "ok": false,
                    "status": "failed",
                    "message": danger_json(format!("无法读取本机数据：{}", local_db(&error))),
                });
            }
        };
        let Some(uid) = profile.active_uid.clone() else {
            return json!({
                "ok": false,
                "status": "failed",
                "message": danger_json("请先选择游戏 UID"),
            });
        };
        let history = match store::list(&db, &uid) {
            Ok(history) => history,
            Err(error) => {
                return json!({
                    "ok": false,
                    "status": "failed",
                    "message": danger_json(format!("无法读取背包快照：{}", local_db(&error))),
                });
            }
        };
        if history.is_empty() {
            return json!({
                "ok": false,
                "status": "failed",
                "message": danger_json("当前游戏 UID 暂无背包快照"),
            });
        }
        let suffix = format!("背包快照-{uid}.json");
        let picked = pick_save_path(
            SaveDialog::new()
                .title("导出背包快照")
                .file_name(suffix)
                .filter(FileFilter::new("背包快照文件", ["json"])),
        )
        .await;
        let path = match picked {
            Ok(Some(path)) => path,
            Ok(None) => {
                let notice = Notice::info("已取消导出背包快照");
                return json!({
                    "ok": false,
                    "status": "cancelled",
                    "message": notice_json(&notice),
                });
            }
            Err(error) => {
                log::warn!("选择背包快照保存位置失败：{error}");
                return json!({
                    "ok": false,
                    "status": "failed",
                    "message": danger_json("无法选择保存位置，请稍后重试。"),
                });
            }
        };
        let db_clone = db.clone();
        let uid_clone = uid.clone();
        let destination = path.clone();
        let result = run_blocking(move || {
            super::export_latest_snapshot(&db_clone, &uid_clone, &destination)
        })
        .await;
        let outcome = match result {
            Ok(Ok(exported)) => Ok(exported),
            Ok(Err(error)) | Err(error) => Err(error),
        };
        match outcome {
            Ok(exported) => {
                let notice =
                    Notice::success(format!("已导出 UID {uid} 的背包快照：{}", path.display()));
                json!({
                    "ok": true,
                    "status": "saved",
                    "path": path.display().to_string(),
                    "message": notice_json(&notice),
                    "weapons": exported.weapons,
                    "artifacts": exported.artifacts,
                    "materials": exported.materials,
                })
            }
            Err(error) => {
                log::warn!("导出背包快照失败：{error}");
                json!({
                    "ok": false,
                    "status": "failed",
                    "message": danger_json(format!("导出背包快照失败：{error}")),
                })
            }
        }
    }

    /// Loads and caches one official item icon, or returns `null` when unavailable.
    #[must_use]
    pub async fn icon(request: Value) -> Option<String> {
        let bridge = bridge();
        let data = bridge.encyclopedia.as_ref()?.data().ok()?;
        let category = parse_icon_category(request.get("category").and_then(Value::as_str)?)?;
        let key = request.get("key").and_then(Value::as_str)?;
        let entry = item_icon::resolve_item_entry(&data, category, key)?;
        let slot = request.get("slot").and_then(Value::as_str);
        let url = match category {
            EncyclopediaCategory::ArtifactSets => {
                item_icon::entry_icon_url_for_slot(&data, entry, slot)
            }
            EncyclopediaCategory::Characters => item_icon::character_icon_url(&data, entry, None),
            _ => item_icon::entry_icon_url(&data, entry),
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
                format!("文件声明游戏 UID：{uid}")
            }
            Some(uid) => format!("请先创建文件声明的游戏 UID {uid}"),
            None if uids.is_empty() => "请先创建导入目标的游戏 UID".to_owned(),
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
                "文件包含：{}；其他类别保留。",
                categories_label(archive.coverage)
            ),
            "omittedCategories": archive.omitted_categories,
            "omittedText": (!archive.omitted_categories.is_empty()).then(|| {
                format!(
                    "文件未列出{}，请核对扫描范围。",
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
            ImportEffect::Latest => ("latest", "将覆盖对应类别的最新记录。", true),
            ImportEffect::Historical => ("historical", "旧快照，导入后可在历史中选择。", true),
            ImportEffect::Duplicate => ("duplicate", "这份背包快照已保存。", false),
        };
        let confirm_label = if plan.coverage == ALL {
            "备份并确认完整导入"
        } else {
            "备份并确认导入所含类别"
        };
        let confirm_hint = if plan.coverage == ALL {
            "请确认三类数据完整采集且未筛选装备。"
        } else {
            "请确认文件提供的类别已完整采集。"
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

#[cfg(all(test, target_os = "windows"))]
#[expect(
    clippy::expect_used,
    clippy::too_many_lines,
    reason = "bridge projection and persistence tests fail fast with their context"
)]
mod tests {
    use std::collections::BTreeMap;

    use artifact_engine::{
        ArtifactId, EnhanceCandidate, EnhancePrediction, EnhanceTargetSummary, TriageCategory,
        TriageReport, TriageResult, TriageRule, TriageRuleKind, TriageSummary,
        builds::filters::{FilterPlan, SetFilter, SlotFilter},
    };
    use genshin_go_core::encyclopedia::keys::{ArtifactSetKey, CharacterKey, SlotKey, StatKey};

    use super::*;
    use crate::local_db::TempDb;

    fn engine_artifact(index: usize) -> artifact_engine::Artifact {
        artifact_engine::Artifact {
            id: ArtifactId::new(format!("artifact-{index}")).expect("artifact id"),
            set_key: ArtifactSetKey::from_key("CrimsonWitchOfFlames").expect("set key"),
            slot: SlotKey::Flower,
            rarity: 5,
            level: 0,
            main_stat: StatKey::Hp,
            substats: Vec::new(),
            unactivated_substats: Vec::new(),
            location: None,
            locked: false,
        }
    }

    fn cached_fixture(count: usize) -> CachedAnalysis {
        let artifacts = (0..count).map(engine_artifact).collect::<Vec<_>>();
        let mut results = Vec::with_capacity(count);
        let mut summary = TriageSummary::default();
        for index in 0..count {
            let category = match index % 3 {
                0 => TriageCategory::Keep,
                1 => TriageCategory::Material,
                _ => TriageCategory::SuggestLock,
            };
            summary.total += 1;
            match category {
                TriageCategory::Keep => summary.keep += 1,
                TriageCategory::SuggestLock => summary.suggest_lock += 1,
                TriageCategory::SuggestUnlock => summary.suggest_unlock += 1,
                TriageCategory::Material => summary.material += 1,
                TriageCategory::Protected => summary.protected += 1,
            }
            results.push(TriageResult {
                artifact_id: ArtifactId::new(format!("artifact-{index}")).expect("artifact id"),
                category,
                target_id: Some("default:HuTao:main-dps".into()),
                character_key: Some(CharacterKey::from_key("HuTao").expect("character key")),
                purpose: Some("main-dps".into()),
                score: Some(artifact_engine::TriageScore {
                    normalized_score: 62.5,
                    weighted_rolls: 4.2,
                    main_stat_match: 1.0,
                }),
                rules: vec![TriageRule {
                    kind: TriageRuleKind::LockState,
                    text: "加锁状态：当前未锁定，建议加锁".into(),
                }],
            });
        }
        let report = TriageReport { results, summary };
        let filters = FilterPlan {
            sets: vec![SetFilter {
                set_key: Some(ArtifactSetKey::from_key("CrimsonWitchOfFlames").expect("set key")),
                slots: vec![SlotFilter {
                    slot: SlotKey::Flower,
                    main_stats: vec![StatKey::Hp],
                    key_substats: vec![StatKey::CritRate, StatKey::CritDamage],
                    targets: Vec::new(),
                }],
                targets: Vec::new(),
            }],
            target_count: 13,
            clause_count: 5,
        };
        let bytes = analysis::estimate_bytes(&artifacts, &report, &filters);
        CachedAnalysis {
            uid: "123456789".into(),
            snapshot_id: 7,
            settings: TriageSettings::default(),
            artifacts,
            report,
            filters,
            estimated_bytes: bytes,
        }
    }

    #[test]
    fn triage_projection_pages_thirty_rows_and_filters_categories() {
        let entry = cached_fixture(45);
        let labels = TriageLabels::default();
        let first = build_analysis_projection(&entry, 0, "triage", "all", 0, &labels, None);
        assert_eq!(first["available"], true);
        assert_eq!(first["selectedIndex"], 0);
        let triage = &first["triage"];
        assert_eq!(triage["total"], 45);
        assert_eq!(triage["page"], 0);
        assert_eq!(triage["pageCount"], 2);
        assert_eq!(triage["pageSize"], 30);
        let rows = triage["rows"].as_array().expect("rows");
        assert_eq!(rows.len(), 30);
        assert_eq!(rows[0]["categoryLabel"], "保留");
        assert_eq!(rows[1]["categoryLabel"], "可作素材");
        assert_eq!(rows[2]["categoryLabel"], "建议加锁");
        assert_eq!(
            rows[0]["rules"][0]["text"],
            "加锁状态：当前未锁定，建议加锁"
        );
        assert_eq!(rows[0]["targetLabel"], "胡桃·主C");

        let second = build_analysis_projection(&entry, 0, "triage", "all", 1, &labels, None);
        assert_eq!(second["triage"]["page"], 1);
        assert_eq!(second["triage"]["rows"].as_array().expect("rows").len(), 15);

        let filtered = build_analysis_projection(&entry, 0, "triage", "material", 0, &labels, None);
        assert_eq!(filtered["triage"]["total"], 15);
        assert_eq!(filtered["triage"]["pageCount"], 1);
        assert_eq!(
            filtered["triage"]["rows"].as_array().expect("rows").len(),
            15
        );
        assert!(
            filtered["triage"]["rows"]
                .as_array()
                .expect("rows")
                .iter()
                .all(|row| row["categoryLabel"] == "可作素材")
        );

        let summary = first["summary"].as_array().expect("summary");
        assert_eq!(summary.len(), 6);
        assert_eq!(summary[0]["key"], "all");
        assert_eq!(summary[0]["count"], 45);
    }

    #[test]
    fn triage_projection_returns_merged_filter_rules_for_filter_view() {
        let entry = cached_fixture(3);
        let labels = TriageLabels::default();
        let value = build_analysis_projection(&entry, 2, "filters", "all", 0, &labels, None);
        assert_eq!(value["selectedIndex"], 2);
        assert!(value["triage"].is_null());
        let filters = &value["filters"];
        assert_eq!(filters["targetCount"], 13);
        assert_eq!(filters["clauseCount"], 5);
        let set = &filters["sets"][0];
        assert_eq!(set["setLabel"], "炽烈的炎之魔女");
        let slot = &set["slots"][0];
        assert_eq!(slot["slotLabel"], "生之花");
        assert_eq!(slot["mainText"], "主词条：生命值");
        assert_eq!(slot["substatText"], "关键副词条：暴击率、暴击伤害");
    }

    #[test]
    fn triage_settings_update_validates_bounds_and_persists_across_reopen()
    -> Result<(), Box<dyn std::error::Error>> {
        let current = TriageSettings::default();
        let parsed = parse_triage_settings_update(
            current,
            &json!({
                "protectFourStar": false,
                "protectHighLevel": true,
                "highLevelMin": 20,
                "protectEquipped": false,
            }),
        )?;
        assert!(!parsed.protect_four_star);
        assert_eq!(parsed.high_level_min, 20);
        assert!(!parsed.protect_equipped);
        assert!(parse_triage_settings_update(current, &json!({ "highLevelMin": 21 })).is_err());
        assert!(
            parse_triage_settings_update(current, &json!({ "protectEquipped": "yes" })).is_err()
        );
        assert!(parse_triage_settings_update(current, &json!({ "highLevelMin": -1 })).is_err());

        let temp = TempDb::with_uids("genshin-go-bridge-triage-settings", &["123456789"])?;
        assert_eq!(
            genshin_go_core::artifact::load_triage_settings(&temp, "123456789")?,
            TriageSettings::default()
        );
        genshin_go_core::artifact::save_triage_settings(&temp, "123456789", &parsed)?;
        let reopened = LocalDb::open(temp.app_data().clone())?;
        assert_eq!(
            genshin_go_core::artifact::load_triage_settings(&reopened, "123456789")?,
            parsed
        );
        assert!(
            genshin_go_core::artifact::save_triage_settings(
                &reopened,
                "123456789",
                &TriageSettings {
                    high_level_min: 21,
                    ..TriageSettings::default()
                }
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn enhance_projection_pages_filters_sorts_and_excludes() {
        let hu_tao = CharacterKey::from_key("HuTao").expect("char");
        let xiangling = CharacterKey::from_key("Xiangling").expect("char");
        let labels = TriageLabels::default()
            .with_character(hu_tao.clone(), "胡桃")
            .with_character(xiangling.clone(), "香菱");
        let target_a = EnhanceTargetSummary {
            target_id: "hu-tao-main".into(),
            character_key: hu_tao.clone(),
            purpose: "main-dps".into(),
            priority: 10,
            baseline_available: true,
            baseline_score: Some(80.0),
        };
        let target_b = EnhanceTargetSummary {
            target_id: "xiangling-sub".into(),
            character_key: xiangling.clone(),
            purpose: "sub-dps".into(),
            priority: 20,
            baseline_available: false,
            baseline_score: None,
        };
        let mut artifacts = Vec::new();
        let mut candidates = Vec::new();
        for index in 0..45_usize {
            let id = format!("enhance-{index}");
            let mut artifact = engine_artifact(index);
            artifact.id = ArtifactId::new(id.clone()).expect("id");
            artifact.level = 0;
            artifact.substats = vec![
                artifact_engine::ArtifactSubstat {
                    key: StatKey::CritRate,
                    value: 3.11,
                    initial_value: Some(3.11),
                    rolls: vec![3.11],
                },
                artifact_engine::ArtifactSubstat {
                    key: StatKey::CritDamage,
                    value: 6.22,
                    initial_value: Some(6.22),
                    rolls: vec![6.22],
                },
                artifact_engine::ArtifactSubstat {
                    key: StatKey::HpPercent,
                    value: 4.66,
                    initial_value: Some(4.66),
                    rolls: vec![4.66],
                },
            ];
            artifact.unactivated_substats = vec![artifact_engine::ArtifactSubstat {
                key: StatKey::ElementalMastery,
                value: 16.32,
                initial_value: None,
                rolls: Vec::new(),
            }];
            let mut predictions = vec![EnhancePrediction {
                target_id: target_a.target_id.clone(),
                character_key: hu_tao.clone(),
                purpose: "main-dps".into(),
                baseline_available: true,
                baseline_score: Some(80.0),
                improvement_probability: Some(
                    0.5 - f64::from(u32::try_from(index).unwrap_or(0)) * 0.001,
                ),
                expected_positive_gain: Some(
                    2.0 - f64::from(u32::try_from(index).unwrap_or(0)) * 0.02,
                ),
                starter_probability: None,
                starter_threshold: 60.0,
                threshold_slot_score: 70.0,
                max_gain: 3.0,
                next_checkpoint: 4,
                distribution_states: 16,
                bounds: None,
            }];
            if index % 2 == 0 {
                predictions.push(EnhancePrediction {
                    target_id: target_b.target_id.clone(),
                    character_key: xiangling.clone(),
                    purpose: "sub-dps".into(),
                    baseline_available: false,
                    baseline_score: None,
                    improvement_probability: None,
                    expected_positive_gain: None,
                    starter_probability: Some(
                        0.4 + f64::from(u32::try_from(index).unwrap_or(0)) * 0.002,
                    ),
                    starter_threshold: 60.0,
                    threshold_slot_score: 60.0,
                    max_gain: 2.0,
                    next_checkpoint: 4,
                    distribution_states: 16,
                    bounds: None,
                });
            }
            let primary = predictions[0].clone();
            candidates.push(EnhanceCandidate {
                artifact_id: artifact.id.clone(),
                set_key: artifact.set_key.clone(),
                slot: artifact.slot,
                rarity: artifact.rarity,
                level: 0,
                main_stat: artifact.main_stat,
                max_level: 20,
                next_checkpoint: 4,
                exact_rolls: true,
                missing_rolls: false,
                predictions,
                primary_target_id: primary.target_id,
                primary_expected_gain: 2.0,
                primary_probability: 0.5,
                primary_starter: false,
            });
            artifacts.push(artifact);
        }
        let analysis = artifact_engine::EnhanceAnalysis {
            cancelled: false,
            targets: vec![target_a, target_b],
            candidates,
            excluded_count: 0,
            total_candidates: 45,
        };
        let bytes = analysis::estimate_enhance_bytes(&artifacts, &analysis);
        assert!(bytes > 0 && bytes < 12 * 1024 * 1024);
        let entry = CachedEnhancement {
            uid: "123456789".into(),
            snapshot_id: 7,
            artifacts,
            analysis,
            estimated_bytes: bytes,
        };
        let first = build_enhance_projection(
            &entry,
            0,
            &json!({ "page": 0, "sort": "expectedGain", "targetId": "all", "excludedIds": [] }),
            &labels,
            None,
        );
        assert_eq!(first["available"], true);
        assert_eq!(first["total"], 45);
        assert_eq!(first["page"], 0);
        assert_eq!(first["pageCount"], 2);
        assert_eq!(first["pageSize"], 30);
        assert_eq!(first["rows"].as_array().expect("rows").len(), 30);
        assert_eq!(first["rows"][0]["cardTestId"], "inventory-enhance-card-0");
        assert_eq!(first["rows"][0]["targetLabel"], "胡桃·主C");
        assert_eq!(first["rows"][0]["nextCheckpoint"], 4);
        assert_eq!(
            first["rows"][0]["artifact"]["substats"]
                .as_array()
                .expect("subs")
                .len(),
            3
        );
        assert_eq!(
            first["rows"][0]["artifact"]["unactivated"][0]["text"],
            "待激活 元素精通 16.32"
        );
        assert_eq!(first["targets"].as_array().expect("targets").len(), 2);
        assert_eq!(first["targets"][1]["count"], 23);

        let second = build_enhance_projection(
            &entry,
            0,
            &json!({ "page": 1, "sort": "expectedGain" }),
            &labels,
            None,
        );
        assert_eq!(second["page"], 1);
        assert_eq!(second["rows"].as_array().expect("rows").len(), 15);

        let filtered = build_enhance_projection(
            &entry,
            0,
            &json!({ "page": 0, "sort": "probability", "targetId": "xiangling-sub" }),
            &labels,
            None,
        );
        assert_eq!(filtered["total"], 23);
        assert_eq!(filtered["targetId"], "xiangling-sub");
        let filtered_rows = filtered["rows"].as_array().expect("rows");
        assert!(
            filtered_rows
                .iter()
                .all(|row| row["targetLabel"] == "香菱·副C")
        );
        assert_eq!(filtered_rows[0]["starter"], true);
        assert_eq!(filtered_rows[0]["improvementProbability"], Value::Null);
        assert!(filtered_rows[0]["starterProbability"].as_f64().is_some());

        let excluded = build_enhance_projection(
            &entry,
            0,
            &json!({
                "page": 0,
                "sort": "expectedGain",
                "excludedIds": ["enhance-0", "enhance-1", "enhance-44"],
            }),
            &labels,
            None,
        );
        assert_eq!(excluded["excludedCount"], 3);
        assert_eq!(excluded["total"], 42);
        assert_eq!(excluded["rows"][0]["artifactId"], "enhance-2");
        let restored = build_enhance_projection(
            &entry,
            0,
            &json!({ "page": 0, "sort": "expectedGain", "excludedIds": [] }),
            &labels,
            None,
        );
        assert_eq!(restored["excludedCount"], 0);
        assert_eq!(restored["total"], 45);
    }

    #[test]
    fn export_helper_writes_standard_snapshot_for_latest_uid()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = TempDb::with_uids("genshin-go-bridge-export", &["123456789"])?;
        let destination = temp.app_data().root().join("exported.json");
        assert!(super::super::export_latest_snapshot(&temp, "123456789", &destination).is_err());

        let mut inventory = Inventory {
            weapons: vec![Weapon {
                key: "StaffOfHoma".into(),
                level: 90,
                ascension: 6,
                refinement: 1,
                location: None,
                lock: Some(true),
                extra: BTreeMap::new(),
            }],
            artifacts: vec![Artifact {
                set_key: "CrimsonWitchOfFlames".into(),
                slot_key: "flower".into(),
                rarity: 5,
                main_stat_key: "hp".into(),
                level: 20,
                substats: vec![super::super::archive::Substat {
                    key: "critRate_".into(),
                    value: 15.6,
                    initial_value: Some(3.9),
                    rolls: vec![3.9, 3.9, 3.9, 3.9],
                    extra: BTreeMap::new(),
                }],
                unactivated_substats: vec![super::super::archive::Substat {
                    key: "eleMas".into(),
                    value: 16.32,
                    initial_value: None,
                    rolls: Vec::new(),
                    extra: BTreeMap::new(),
                }],
                location: None,
                lock: Some(false),
                extra: BTreeMap::new(),
            }],
            materials: BTreeMap::from([("Mora".into(), 500)]),
        };
        super::super::save_captured_inventory(&temp, "123456789", &inventory, 1_760_000_000_000)?;
        let exported = super::super::export_latest_snapshot(&temp, "123456789", &destination)?;
        assert_eq!(exported.weapons, 1);
        assert_eq!(exported.artifacts, 1);
        assert_eq!(exported.materials, 1);
        let archive = super::super::archive::Archive::read(&destination)?;
        assert_eq!(archive.uid.as_deref(), Some("123456789"));
        assert_eq!(archive.coverage, ALL);
        assert_eq!(archive.inventory.artifacts[0].substats[0].rolls.len(), 4);
        assert_eq!(archive.inventory.artifacts[0].unactivated_substats.len(), 1);
        inventory.materials.clear();
        assert_ne!(archive.inventory.weapons.len(), inventory.materials.len());
        Ok(())
    }

    fn data_pack() -> Data {
        Data::parse(include_bytes!("../../../../assets/encyclopedia-v3.json"))
            .expect("encyclopedia data")
    }

    fn sample_inventory() -> Inventory {
        Inventory {
            weapons: vec![Weapon {
                key: "StaffOfHoma".into(),
                level: 90,
                ascension: 6,
                refinement: 1,
                location: Some("HuTao".into()),
                lock: Some(true),
                extra: BTreeMap::new(),
            }],
            artifacts: vec![Artifact {
                set_key: "CrimsonWitchOfFlames".into(),
                slot_key: "flower".into(),
                rarity: 5,
                main_stat_key: "hp".into(),
                level: 8,
                substats: vec![super::super::archive::Substat {
                    key: "critRate_".into(),
                    value: 11.7,
                    initial_value: Some(3.9),
                    rolls: vec![3.9, 3.9, 3.9],
                    extra: BTreeMap::new(),
                }],
                unactivated_substats: Vec::new(),
                location: Some("HuTao".into()),
                lock: Some(false),
                extra: BTreeMap::new(),
            }],
            materials: BTreeMap::from([("Mora".into(), 100), ("HerosWit".into(), 20)]),
        }
    }

    #[test]
    fn browse_rows_project_owners_structured_columns_and_multidimensional_filters() {
        let data = data_pack();
        let inventory = sample_inventory();
        let rows = collect_rows(&inventory, DisplayCategory::Artifacts, Some(&data));
        assert_eq!(rows.len(), 1);
        let row = rows.first().expect("artifact row");
        let value = row_json(row, 0);
        assert_eq!(value["setKey"], "CrimsonWitchOfFlames");
        assert_eq!(value["ownerKey"], "HuTao");
        assert_eq!(value["ownerName"], "胡桃");
        assert_eq!(value["equipped"], true);
        assert_eq!(value["slotKey"], "flower");
        assert_eq!(value["slotLabel"], "生之花");
        assert_eq!(value["mainStatText"], "生命值");
        assert_eq!(value["locked"], false);
        assert_eq!(value["ownerIcon"]["category"], "characters");
        assert_eq!(value["ownerIcon"]["key"], "HuTao");

        let filters = BrowseFilters::from_request(&json!({
            "rarity": 5,
            "slot": "flower",
            "set": "CrimsonWitchOfFlames",
            "locked": "unlocked",
            "equipped": "equipped",
        }));
        assert!(filters.matches(row));
        let excluded = BrowseFilters::from_request(&json!({
            "rarity": 5,
            "slot": "flower",
            "set": "CrimsonWitchOfFlames",
            "locked": "locked",
            "equipped": "equipped",
        }));
        assert!(!excluded.matches(row));
        let wrong_slot = BrowseFilters::from_request(&json!({ "slot": "plume" }));
        assert!(!wrong_slot.matches(row));
        let wrong_rarity = BrowseFilters::from_request(&json!({ "rarity": "4" }));
        assert!(!wrong_rarity.matches(row));

        let options = artifact_set_options(&rows, Some(&data));
        assert_eq!(options.len(), 1);
        assert_eq!(options[0]["key"], "CrimsonWitchOfFlames");
        assert_eq!(options[0]["count"], 1);
        assert_eq!(options[0]["icon"]["category"], "artifact-sets");
        assert_eq!(options[0]["icon"]["slot"], "flower");
        assert_eq!(options[0]["label"], "炽烈的炎之魔女");

        let weapon_rows = collect_rows(&inventory, DisplayCategory::Weapons, Some(&data));
        let weapon = row_json(&weapon_rows[0], 0);
        assert_eq!(weapon["ownerKey"], "HuTao");
        assert_eq!(weapon["equipped"], true);
        assert_eq!(weapon["locked"], true);
        let weapon_filter = BrowseFilters::from_request(&json!({ "locked": "locked" }));
        assert!(weapon_filter.matches(&weapon_rows[0]));
        let polearm_filter = BrowseFilters::from_request(&json!({ "weaponType": "长柄武器" }));
        assert!(polearm_filter.is_active());
        assert!(polearm_filter.matches(&weapon_rows[0]));
        let claymore_filter = BrowseFilters::from_request(&json!({ "weaponType": "双手剑" }));
        assert!(claymore_filter.is_active());
        assert!(!claymore_filter.matches(&weapon_rows[0]));
        assert!(!BrowseFilters::from_request(&json!({ "weaponType": "all" })).is_active());
        assert!(matches!(
            parse_icon_category("characters"),
            Some(EncyclopediaCategory::Characters)
        ));
        assert!(matches!(
            parse_icon_category("artifact-sets"),
            Some(EncyclopediaCategory::ArtifactSets)
        ));
        assert!(parse_icon_category("unknown").is_none());
        let character =
            item_icon::resolve_item_entry(&data, EncyclopediaCategory::Characters, "HuTao")
                .expect("character entry");
        assert!(item_icon::character_icon_url(&data, character, None).is_some());
    }

    #[test]
    fn diff_projection_lists_mora_materials_weapons_and_artifact_upgrades()
    -> Result<(), Box<dyn std::error::Error>> {
        let data = data_pack();
        let temp = TempDb::with_uids("genshin-go-bridge-diff", &["123456789"])?;
        let mut base = sample_inventory();
        base.artifacts[0].level = 0;
        base.artifacts[0].substats = vec![super::super::archive::Substat {
            key: "critRate_".into(),
            value: 3.9,
            initial_value: Some(3.9),
            rolls: vec![3.9],
            extra: BTreeMap::new(),
        }];
        super::super::save_captured_inventory(&temp, "123456789", &base, 1_759_900_000_000)?;
        let mut target = sample_inventory();
        target.weapons.push(Weapon {
            key: "AmosBow".into(),
            level: 70,
            ascension: 4,
            refinement: 1,
            location: Some("HuTao".into()),
            lock: Some(false),
            extra: BTreeMap::new(),
        });
        target.materials = BTreeMap::from([
            ("Mora".into(), 650),
            ("HerosWit".into(), 20),
            ("Primogem".into(), 40),
        ]);
        super::super::save_captured_inventory(&temp, "123456789", &target, 1_760_000_000_000)?;
        let history = super::super::store::list(&temp, "123456789")?;
        let target_id = history.first().ok_or("target header")?.id;
        let base_id = history.get(1).ok_or("base header")?.id;
        let diff = super::super::diff_snapshots(&temp, "123456789", base_id, target_id)?;
        let value = diff_projection(&diff, Some(&data));
        assert_eq!(value["comparable"]["materials"], true);
        assert_eq!(value["comparable"]["weapons"], true);
        assert_eq!(value["comparable"]["artifacts"], true);
        assert_eq!(value["mora"]["name"], "摩拉");
        assert_eq!(value["mora"]["base"], 100);
        assert_eq!(value["mora"]["target"], 650);
        assert_eq!(value["mora"]["delta"], 550);
        let materials = value["materials"].as_array().expect("materials");
        assert_eq!(materials.len(), 1);
        assert_eq!(materials[0]["name"], "原石");
        assert_eq!(materials[0]["delta"], 40);
        let weapons = value["newWeapons"].as_array().expect("weapons");
        assert!(weapons.iter().any(|weapon| weapon["name"] == "阿莫斯之弓"));
        assert!(weapons.iter().any(|weapon| weapon["ownerName"] == "胡桃"));
        let upgrades = value["upgradedArtifacts"].as_array().expect("upgrades");
        assert_eq!(upgrades.len(), 1);
        assert_eq!(upgrades[0]["transitionKind"], "upgrade");
        assert_eq!(upgrades[0]["oldLevel"], 0);
        assert_eq!(upgrades[0]["newLevel"], 8);
        assert_eq!(upgrades[0]["ownerName"], "胡桃");
        assert_eq!(
            upgrades[0]["artifact"]["substats"]
                .as_array()
                .expect("substats")
                .len(),
            1
        );

        Ok(())
    }

    #[test]
    fn triage_row_exposes_artifact_substats_owner_and_filter_icons()
    -> Result<(), Box<dyn std::error::Error>> {
        let data = data_pack();
        let labels = triage_labels(Some(&data));
        let result = TriageResult {
            artifact_id: ArtifactId::new("artifact-0").expect("id"),
            category: TriageCategory::Keep,
            target_id: Some("default:HuTao:main-dps".into()),
            character_key: Some(CharacterKey::from_key("HuTao").expect("character")),
            purpose: Some("main-dps".into()),
            score: Some(artifact_engine::TriageScore {
                normalized_score: 70.0,
                weighted_rolls: 4.5,
                main_stat_match: 1.0,
            }),
            rules: vec![TriageRule {
                kind: TriageRuleKind::LockState,
                text: "加锁状态：当前已锁定".into(),
            }],
        };
        let mut artifact = engine_artifact(0);
        artifact.level = 8;
        artifact.location = Some(CharacterKey::from_key("HuTao").expect("character"));
        artifact.substats = vec![
            artifact_engine::ArtifactSubstat {
                key: StatKey::CritRate,
                value: 11.7,
                initial_value: Some(3.9),
                rolls: vec![3.9, 3.9, 3.9],
            },
            artifact_engine::ArtifactSubstat {
                key: StatKey::CritDamage,
                value: 7.0,
                initial_value: Some(7.0),
                rolls: vec![7.0],
            },
        ];
        let row = triage_row_json(0, 0, &artifact, &result, Some(&data), &labels);
        assert_eq!(row["ownerKey"], "HuTao");
        assert_eq!(row["ownerName"], "胡桃");
        assert_eq!(row["equipped"], true);
        assert_eq!(row["slotKey"], "flower");
        assert_eq!(row["locked"], false);
        assert_eq!(
            row["artifact"]["substats"]
                .as_array()
                .expect("substats")
                .len(),
            2
        );
        assert_eq!(
            row["artifact"]["substats"][0]["text"],
            "暴击率 11.7% · 成长 3 次"
        );
        assert_eq!(row["ownerIcon"]["category"], "characters");

        let plan = FilterPlan {
            sets: vec![SetFilter {
                set_key: Some(ArtifactSetKey::from_key("CrimsonWitchOfFlames").expect("set")),
                slots: vec![SlotFilter {
                    slot: SlotKey::Flower,
                    main_stats: vec![StatKey::Hp],
                    key_substats: vec![StatKey::CritRate],
                    targets: vec![artifact_engine::builds::filters::FilterTarget {
                        target_id: "default:HuTao:main-dps".into(),
                        character_key: CharacterKey::from_key("HuTao").expect("character"),
                        purpose: "main-dps".into(),
                        priority: 10,
                    }],
                }],
                targets: vec![],
            }],
            target_count: 1,
            clause_count: 1,
        };
        let filter_json = filters_json(&plan, &labels, Some(&data));
        assert_eq!(
            filter_json["sets"][0]["setIcon"]["category"],
            "artifact-sets"
        );
        assert_eq!(filter_json["sets"][0]["setIcon"]["slot"], "flower");
        assert_eq!(
            filter_json["sets"][0]["slots"][0]["slotIcon"]["slot"],
            "flower"
        );
        assert_eq!(
            filter_json["sets"][0]["slots"][0]["targets"][0]["characterName"],
            "胡桃"
        );
        assert_eq!(
            filter_json["sets"][0]["slots"][0]["targets"][0]["icon"]["category"],
            "characters"
        );

        let temp = TempDb::with_uids("genshin-go-bridge-reset-triage", &["123456789"])?;
        let custom = TriageSettings {
            protect_four_star: false,
            protect_high_level: true,
            high_level_min: 20,
            protect_equipped: false,
        };
        genshin_go_core::artifact::save_triage_settings(&temp, "123456789", &custom)?;
        assert_eq!(
            reset_triage_settings_for(&temp, "123456789")?,
            TriageSettings::default()
        );
        assert_eq!(
            genshin_go_core::artifact::load_triage_settings(&temp, "123456789")?,
            TriageSettings::default()
        );
        Ok(())
    }
}
