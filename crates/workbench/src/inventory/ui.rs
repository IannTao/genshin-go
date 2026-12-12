use super::{
    ALL, ARTIFACTS, MATERIALS, WEAPONS,
    archive::{Archive, Artifact, CaptureTime, Inventory, Weapon},
    slot_label, stat_label,
    store::{self, Header, ImportEffect},
};
use crate::{
    archive_json::file_button,
    encyclopedia::{Category as EncyclopediaCategory, Data, EntryRef},
    launcher::MiyoushePort,
    local_db::{GrantScope, LocalDb},
    profile::{Profile, VerifiedAccount},
};
use genshin_go_ui::components::{
    action_button, button, card_surface, quiet_badge, secondary_button_style, segment_button,
    segmented_control, status_strip_with_id,
};
use genshin_go_ui::keyboard::register_input;
use genshin_go_ui::tokens::{BODY_INK, BORDER, CARD, CONTROL, INK, MUTED_INK};
use nsh_core::element::Styled;
use nsh_core::{element::input, prelude::*};
use std::{rc::Rc, sync::Arc};

const PAGE_SIZE: usize = 30;

pub(super) fn section(context: super::InventoryContext) -> View {
    let super::InventoryContext {
        db,
        profile,
        revision,
        encyclopedia,
        miyoushe,
        open_profile,
        open_library,
    } = context;
    match db {
        Ok(db) => warehouse(
            &db,
            profile,
            revision,
            encyclopedia.as_ref(),
            miyoushe,
            open_profile,
            open_library,
        ),
        Err(error) => view().child(text(error)),
    }
}

fn warehouse(
    db: &LocalDb,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    encyclopedia: Option<&crate::encyclopedia::Encyclopedia>,
    miyoushe: Rc<dyn MiyoushePort>,
    open_profile: Rc<dyn Fn()>,
    open_library: Rc<dyn Fn(EntryRef)>,
) -> View {
    let db = db.clone();
    let data = encyclopedia.and_then(|encyclopedia| encyclopedia.data().ok());
    let import = ImportControls::new(db.clone(), profile, revision, open_profile);
    let sync = SyncControls {
        db: db.clone(),
        profile,
        revision,
        miyoushe,
        syncing: signal(false),
        message: signal(None),
        data: data.clone(),
    };
    let import_open = signal(false);
    let sync_open = signal(false);
    let import_toggle = import_open;
    let sync_toggle = sync_open;
    let import_panel = import.clone();
    let sync_panel = sync.clone();
    view()
        .gap_3()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    secondary_button_style(action_button("导入背包快照", move || {
                        import_toggle.update(|open| *open = !*open);
                    }))
                    .test_id("inventory-import-toggle"),
                )
                .child(
                    secondary_button_style(action_button("从米游社同步材料", move || {
                        sync_toggle.update(|open| *open = !*open);
                    }))
                    .test_id("inventory-sync-toggle"),
                ),
        )
        .child(dynamic(move || {
            import_open.get().then(|| import_panel.panel())
        }))
        .child(dynamic(move || {
            sync_open.get().then(|| sync_panel.section())
        }))
        .child(browser(
            db.clone(),
            profile,
            revision,
            data.clone(),
            open_library,
        ))
}

fn browser(
    db: LocalDb,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    data: Option<Arc<Data>>,
    open_library: Rc<dyn Fn(EntryRef)>,
) -> impl IntoElement {
    dynamic(move || {
        revision.get();
        let Some(uid) = profile.get().active_uid else {
            return view()
                .test_id("inventory-empty-state")
                .child(text("请在角色资料中选择游戏 UID"));
        };
        let heading = view()
            .gap_1()
            .child(
                text(format!("UID {uid} 的背包仓库"))
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(INK),
            )
            .child(
                text("按类别读取最新可用快照；旧快照保留原采集时间与来源。")
                    .text_size(px(13.0))
                    .text_color(MUTED_INK),
            );
        match store::list(&db, &uid) {
            Ok(history) if history.is_empty() => heading
                .child(text("暂无背包快照"))
                .child(text(
                    "下一步：在「首页」常规启动游戏交给内置抓包同步，或用上方「导入背包快照」读取背包快照文件。",
                )),
            Ok(history) => heading.child(snapshot_browser(
                db.clone(),
                uid,
                history,
                data.clone(),
                open_library.clone(),
            )),
            Err(error) => heading.child(text(error)),
        }
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "one snapshot browser keeps category, search, sort, history, and detail wiring together"
)]
fn snapshot_browser(
    db: LocalDb,
    uid: String,
    history: Vec<Header>,
    data: Option<Arc<Data>>,
    open_library: Rc<dyn Fn(EntryRef)>,
) -> View {
    let selected = signal(0);
    let position = signal((Category::Weapons, 0_usize));
    let history_open = signal(false);
    let query = signal(String::new());
    let order = signal(Order::Rarity);
    let history = Rc::new(history);
    let options = history.clone();
    view()
        .gap_2()
        .child((history.len() > 1).then(|| {
            secondary_button_style(action_button("背包快照历史", move || {
                history_open.update(|open| *open = !*open);
            }))
            .test_id("inventory-history-toggle")
        }))
        .child(dynamic(move || {
            history_open.get().then(|| {
                view()
                    .gap_1()
                    .children(options.iter().enumerate().map(|(index, header)| {
                        let label = if index == 0 {
                            format!("最新背包快照 · {} · {}", header.source, header.captured_at)
                        } else {
                            format!(
                                "旧快照：{} · {} · {}",
                                header.captured_at,
                                header.source,
                                categories_label(header.coverage)
                            )
                        };
                        secondary_button_style(action_button(label, move || {
                            selected.set(index);
                            position.update(|(_, page)| *page = 0);
                        }))
                        .test_id(&format!("inventory-history-{index}"))
                        .into_element()
                    }))
            })
        }))
        .child(segmented_control(Category::ALL.into_iter().map(
            |category| {
                segment_button(
                    category.test_id(),
                    category.label(),
                    move || position.get().0 == category,
                    move || {
                        position.set((category, 0));
                        if !category.orders().contains(&order.get()) {
                            order.set(Order::Rarity);
                        }
                    },
                )
            },
        )))
        .child(register_input(
            input()
                .test_id("inventory-search")
                .label("查找背包物品")
                .placeholder("按名称、类型或品质查找")
                .h(px(36.0))
                .px_3()
                .rounded(px(6.0))
                .bg(CARD)
                .border_1()
                .border_color(BORDER)
                .value(move || query.get())
                .on_change(move |value: &str| {
                    query.set(value.to_owned());
                    position.update(|(_, page)| *page = 0);
                }),
        ))
        .child(dynamic(move || {
            let category = position.get().0;
            segmented_control(category.orders().iter().copied().map(|candidate| {
                segment_button(
                    candidate.test_id(),
                    candidate.label(),
                    move || order.get() == candidate,
                    move || {
                        order.set(candidate);
                        position.update(|(_, page)| *page = 0);
                    },
                )
            }))
        }))
        .child(dynamic(move || {
            let index = selected.get();
            let (category, page) = position.get();
            let bit = category as u8;
            let header = if index == 0 {
                let Some(header) = history.iter().find(|header| header.coverage & bit != 0) else {
                    return view().child(text(format!("{}记录尚未采集", category.label())));
                };
                header
            } else {
                &history[index]
            };
            let content = if header.coverage & bit == 0 {
                view().child(text(format!("此旧快照未包含{}记录", category.label())))
            } else {
                match store::read(&db, &uid, header.id) {
                    Ok(inventory) => inventory_rows(
                        inventory,
                        category,
                        page,
                        position,
                        query,
                        order,
                        data.clone(),
                        open_library.clone(),
                    ),
                    Err(error) => view().child(text(error)),
                }
            };
            let timezone = CaptureTime::parse(&header.captured_at)
                .map_or_else(|_| "未知".into(), |time| time.timezone());
            view()
                .gap_3()
                .child(status_strip_with_id(
                    "inventory-status-strip",
                    [
                        ("UID".into(), uid.clone().into()),
                        (
                            "来源".into(),
                            format!("{} · 格式 v{}", header.source, header.version).into(),
                        ),
                        ("采集时间".into(), header.captured_at.clone().into()),
                        ("时区".into(), timezone.into()),
                        (
                            "快照".into(),
                            match (index, header.coverage) {
                                (0, ALL) => "最新完整快照".into(),
                                (0, _) => "最新分类快照".into(),
                                _ => "历史快照".into(),
                            },
                        ),
                    ],
                ))
                .child(
                    text(format!("原始采集时间：{}", header.captured_at))
                        .test_id("inventory-view-captured-at")
                        .text_size(px(13.0))
                        .text_color(MUTED_INK),
                )
                .child(content)
        }))
}

#[derive(Clone, Copy, PartialEq)]
enum Category {
    Weapons = WEAPONS as isize,
    Artifacts = ARTIFACTS as isize,
    Materials = MATERIALS as isize,
}

impl Category {
    const ALL: [Self; 3] = [Self::Weapons, Self::Artifacts, Self::Materials];

    fn label(self) -> &'static str {
        match self {
            Self::Weapons => "武器",
            Self::Artifacts => "圣遗物",
            Self::Materials => "材料",
        }
    }

    fn test_id(self) -> &'static str {
        match self {
            Self::Weapons => "inventory-category-weapons",
            Self::Artifacts => "inventory-category-artifacts",
            Self::Materials => "inventory-category-materials",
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
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    Rarity,
    Name,
    Level,
    Quantity,
}

impl Order {
    fn label(self) -> &'static str {
        match self {
            Self::Rarity => "品质",
            Self::Name => "名称",
            Self::Level => "等级",
            Self::Quantity => "数量",
        }
    }

    fn test_id(self) -> &'static str {
        match self {
            Self::Rarity => "inventory-sort-rarity",
            Self::Name => "inventory-sort-name",
            Self::Level => "inventory-sort-level",
            Self::Quantity => "inventory-sort-quantity",
        }
    }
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
    target: Option<EntryRef>,
}

#[expect(
    clippy::too_many_arguments,
    reason = "one category view keeps its signal position, search, order, data, and link callback"
)]
fn inventory_rows(
    inventory: Inventory,
    category: Category,
    page: usize,
    position: Signal<(Category, usize)>,
    query: Signal<String>,
    order: Signal<Order>,
    data: Option<Arc<Data>>,
    open_library: Rc<dyn Fn(EntryRef)>,
) -> View {
    view().child(dynamic(move || {
        let query = query.get();
        let order = order.get();
        let mut rows = collect_rows(&inventory, category, data.as_deref())
            .into_iter()
            .filter(|row| matches(row, category, query.trim()))
            .collect::<Vec<_>>();
        sort_rows(&mut rows, order);
        let total = rows.len();
        if total == 0 {
            return if query.trim().is_empty() {
                card_surface().child(
                    text(format!("此快照无{}记录", category.label()))
                        .text_size(px(14.0))
                        .text_color(MUTED_INK),
                )
            } else {
                card_surface().child(
                    text(format!(
                        "没有匹配的{}。请调整名称、类型或品质关键词。",
                        category.label()
                    ))
                    .test_id("inventory-empty-filter")
                    .text_size(px(14.0))
                    .text_color(MUTED_INK),
                )
            };
        }
        let start = page * PAGE_SIZE;
        let visible = rows
            .iter()
            .skip(start)
            .take(PAGE_SIZE)
            .enumerate()
            .map(|(offset, row)| item_card(row, start + offset, data.as_deref(), &open_library))
            .collect::<Vec<_>>();
        view()
            .gap_2()
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        text(format!(
                            "{} · 共 {total} 项 · 第 {}/{} 页 · {}",
                            category.label(),
                            page + 1,
                            total.div_ceil(PAGE_SIZE),
                            order.label()
                        ))
                        .test_id("inventory-summary")
                        .text_size(px(13.0))
                        .text_color(MUTED_INK)
                        .tabular_nums(),
                    ),
            )
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .items_stretch()
                    .gap_3()
                    .children(visible.into_iter().map(IntoElement::into_element)),
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child((page > 0).then(|| {
                        button("上一页背包", move || {
                            position.set((category, page - 1));
                        })
                    }))
                    .child((start + PAGE_SIZE < total).then(|| {
                        button("下一页背包", move || {
                            position.set((category, page + 1));
                        })
                    })),
            )
    }))
}

fn collect_rows(inventory: &Inventory, category: Category, data: Option<&Data>) -> Vec<Row> {
    match category {
        Category::Weapons => inventory
            .weapons
            .iter()
            .enumerate()
            .map(|(index, weapon)| weapon_row(weapon, index, data))
            .collect(),
        Category::Artifacts => inventory
            .artifacts
            .iter()
            .enumerate()
            .map(|(index, artifact)| artifact_row(artifact, index, data))
            .collect(),
        Category::Materials => inventory
            .materials
            .iter()
            .enumerate()
            .map(|(index, (key, amount))| material_row(key, *amount, index, data))
            .collect(),
    }
}

fn matches(row: &Row, category: Category, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let lowered = query.to_lowercase();
    row.name.to_lowercase().contains(&lowered)
        || row.key.to_lowercase().contains(&lowered)
        || row.type_label.contains(query)
        || category.label().contains(query)
        || row.subtitle.contains(query)
        || row.detail.contains(query)
        || row.rarity.to_string() == query
        || format!("{}星", row.rarity) == query
}

fn sort_rows(rows: &mut [Row], order: Order) {
    rows.sort_by(|first, second| {
        let by_name = || first.name.cmp(&second.name);
        match order {
            Order::Rarity => second.rarity.cmp(&first.rarity).then_with(by_name),
            Order::Name => by_name(),
            Order::Level => second.level.cmp(&first.level).then_with(by_name),
            Order::Quantity => second.quantity.cmp(&first.quantity).then_with(by_name),
        }
    });
}

fn weapon_row(weapon: &Weapon, index: usize, data: Option<&Data>) -> Row {
    let (name, target) = resolved(data, &weapon.key, Category::Weapons);
    let rarity = rarity_of(data, target);
    let type_label = entry_text(data, target, "weaponText")
        .unwrap_or("武器")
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
            |owner| format!("装备于 {owner}"),
        );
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
        target,
    }
}

fn artifact_row(artifact: &Artifact, index: usize, data: Option<&Data>) -> Row {
    let (name, target) = resolved(data, &artifact.set_key, Category::Artifacts);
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
        detail.push_str(owner);
    }
    if artifact.lock == Some(true) {
        detail.push_str(" · 已锁定");
    }
    if !stats.is_empty() {
        detail.push_str(" · 副词条 ");
        detail.push_str(&stats);
    }
    Row {
        index,
        key: artifact.set_key.clone(),
        name,
        subtitle,
        detail,
        type_label: slot_label(&artifact.slot_key).to_owned(),
        // The slot label already distinguishes the artifact type.
        tag: "圣遗物",
        kind: "artifact",
        rarity: artifact.rarity,
        level: artifact.level,
        quantity: 0,
        target,
    }
}

fn material_row(key: &str, amount: u32, index: usize, data: Option<&Data>) -> Row {
    let (name, target) = resolved(data, key, Category::Materials);
    let rarity = rarity_of(data, target);
    let type_label = entry_text(data, target, "typeText")
        .unwrap_or("材料")
        .to_owned();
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
        target,
    }
}

fn rarity_of(data: Option<&Data>, target: Option<EntryRef>) -> u8 {
    let (Some(data), Some(entry)) = (data, target) else {
        return 0;
    };
    data.rarity(entry)
        .map_or(0, genshin_go_core::encyclopedia::entities::Rarity::value)
}

fn entry_text<'a>(data: Option<&'a Data>, target: Option<EntryRef>, key: &str) -> Option<&'a str> {
    let (data, entry) = (data?, target?);
    match key {
        "typeText" => data
            .material(entry)
            .map(|material| material.category_text.as_str()),
        "weaponText" => data
            .weapon(entry)
            .map(|weapon| weapon_type_label(weapon.weapon_type)),
        _ => None,
    }
}

const fn weapon_type_label(weapon_type: crate::encyclopedia::entities::WeaponType) -> &'static str {
    match weapon_type {
        crate::encyclopedia::entities::WeaponType::Sword => "单手剑",
        crate::encyclopedia::entities::WeaponType::Claymore => "双手剑",
        crate::encyclopedia::entities::WeaponType::Polearm => "长柄武器",
        crate::encyclopedia::entities::WeaponType::Bow => "弓",
        crate::encyclopedia::entities::WeaponType::Catalyst => "法器",
    }
}

fn item_card(
    row: &Row,
    position: usize,
    data: Option<&Data>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let symbol = row.name.chars().next().unwrap_or('·').to_string();
    let mut card = card_surface()
        .test_id(&format!("inventory-{}-card-{position}", row.kind))
        .flex_1()
        .min_w(px(220.0))
        .max_w(px(260.0))
        .min_h(px(190.0))
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .items_start()
                .gap_2()
                .child(
                    view()
                        .w(px(36.0))
                        .h(px(36.0))
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .bg(CONTROL)
                        .child(
                            text(symbol)
                                .text_size(px(16.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(INK),
                        ),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1()
                        .child(
                            text(row.name.clone())
                                .test_id(&format!("inventory-{}-title-{position}", row.kind))
                                .w_full()
                                .min_w(px(0.0))
                                .text_size(px(16.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(INK)
                                .truncate(),
                        )
                        .child(
                            text(row.subtitle.clone())
                                .test_id(&format!("inventory-{}-subtitle-{position}", row.kind))
                                .w_full()
                                .min_w(px(0.0))
                                .text_size(px(13.0))
                                .text_color(BODY_INK),
                        ),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(quiet_badge(row.tag))
                .child(quiet_badge(row.type_label.clone())),
        )
        .child(
            text(row.detail.clone())
                .test_id(&format!("inventory-{}-detail-{position}", row.kind))
                .w_full()
                .min_w(px(0.0))
                .text_size(px(12.0))
                .text_color(MUTED_INK),
        )
        .child(view().flex_1());
    if let (Some(entry), Some(data)) = (row.target, data) {
        let open_library = open_library.clone();
        card = card.child(
            secondary_button_style(action_button("查看资料", move || {
                open_library(entry);
            }))
            .test_id(&format!(
                "inventory-{}-link-{}-{}",
                row.kind,
                data.slug(entry),
                row.index
            ))
            .h(px(30.0))
            .px_2()
            .py_1(),
        );
    } else {
        card = card.child(
            text("暂无对应资料")
                .text_size(px(12.0))
                .text_color(MUTED_INK),
        );
    }
    card
}

fn resolve(data: Option<&Data>, key: &str, category: Category) -> Option<(String, EntryRef)> {
    let data = data?;
    let entry = data.by_good_key(key)?;
    (entry.category() == category.encyclopedia_category())
        .then(|| (data.name(entry).to_owned(), entry))
}

fn resolved(data: Option<&Data>, key: &str, category: Category) -> (String, Option<EntryRef>) {
    resolve(data, key, category).map_or_else(
        || ("未识别的物品".to_owned(), None),
        |(name, entry)| (name, Some(entry)),
    )
}

fn categories_label(coverage: u8) -> String {
    Category::ALL
        .into_iter()
        .filter(|category| coverage & *category as u8 != 0)
        .map(Category::label)
        .collect::<Vec<_>>()
        .join("、")
}

#[derive(Clone)]
struct ImportControls {
    db: LocalDb,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    open_profile: Rc<dyn Fn()>,
    path: Signal<String>,
    timestamp: Signal<String>,
    archive: Signal<Option<Rc<Archive>>>,
    omitted_confirmed: Signal<bool>,
    preview: Signal<Option<Rc<PendingImport>>>,
    message: Signal<String>,
}

struct PendingImport {
    archive: Rc<Archive>,
    captured_at: CaptureTime,
    plan: store::Preview,
    inventory_revision: u64,
}

impl ImportControls {
    fn new(
        db: LocalDb,
        profile: Signal<Profile>,
        revision: Signal<u64>,
        open_profile: Rc<dyn Fn()>,
    ) -> Self {
        Self {
            db,
            profile,
            revision,
            open_profile,
            path: signal(String::new()),
            timestamp: signal(String::new()),
            archive: signal_with(None, SignalEquals::Never),
            omitted_confirmed: signal(false),
            preview: signal_with(None, SignalEquals::Never),
            message: signal(String::new()),
        }
    }

    fn panel(&self) -> View {
        let message = self.message;
        view()
            .gap_2()
            .child(self.file_input())
            .child(self.captured_at_field())
            .child(self.target_options())
            .child(self.confirmation())
            .child(text(move || message.get()).test_id("inventory-import-message"))
    }

    fn file_input(&self) -> View {
        let path = self.path;
        let edit = self.clone();
        let pick = self.clone();
        let read = self.clone();
        let cancel = self.clone();
        view()
            .gap_2()
            .child(
                text("导入背包快照")
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(INK),
            )
            .child(
                text("读取背包快照文件，核对 UID、采集时间、时区与覆盖类别；确认后先备份再写入。")
                    .text_size(px(13.0))
                    .text_color(MUTED_INK),
            )
            .child(register_input(
                input()
                    .test_id("inventory-file")
                    .label("背包快照文件路径")
                    .placeholder("背包快照文件路径")
                    .h(px(36.0))
                    .px_3()
                    .rounded(px(6.0))
                    .bg(CARD)
                    .border_1()
                    .border_color(BORDER)
                    .value(move || path.get())
                    .on_change(move |value: &str| {
                        path.set(value.to_owned());
                        edit.clear_file();
                    }),
            ))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(file_button("背包快照文件", move |result| match result {
                        Ok(path) => {
                            pick.path.set(path.to_string_lossy().into_owned());
                            pick.load();
                        }
                        Err(error) => pick.message.set(error),
                    }))
                    .child(
                        secondary_button_style(action_button("读取文件", move || {
                            read.load();
                        }))
                        .test_id("inventory-import-read"),
                    )
                    .child(
                        secondary_button_style(action_button("取消导入", move || {
                            cancel.cancel();
                        }))
                        .test_id("inventory-import-cancel"),
                    ),
            )
    }

    fn captured_at_field(&self) -> View {
        let archive = self.archive;
        let has_archive = computed(move || archive.get().is_some());
        let has_captured = computed(move || {
            archive
                .get()
                .and_then(|archive| archive.captured_at.clone())
                .is_some()
        });
        let timestamp = self.timestamp;
        let preview = self.preview;
        let message = self.message;
        view()
            .gap_2()
            .style_when(
                move || !has_archive.get() || has_captured.get(),
                Styled::hidden,
            )
            .child(
                text("请输入原始采集时间及其时区。Inventory Kamera 或 GGScanner 的原始文件名可提供本地时间。")
                    .text_size(px(13.0))
                    .text_color(MUTED_INK),
            )
            .child(register_input(
                input()
                    .test_id("inventory-captured-at")
                    .label("原始采集时间（含时区）")
                    .placeholder("2026-10-09T08:00:00+08:00")
                    .h(px(36.0))
                    .px_3()
                    .rounded(px(6.0))
                    .bg(CARD)
                    .border_1()
                    .border_color(BORDER)
                    .value(move || timestamp.get())
                    .on_change(move |value: &str| {
                        timestamp.set(value.to_owned());
                        if preview.get_untracked().is_some() {
                            preview.set(None);
                        }
                        message.set(String::new());
                    }),
            ))
    }

    fn clear_file(&self) {
        if self.preview.get_untracked().is_some() {
            self.preview.set(None);
        }
        if self.archive.get_untracked().is_some() {
            self.archive.set(None);
        }
        self.omitted_confirmed.set(false);
        self.message.set(String::new());
    }

    fn cancel(&self) {
        if self.archive.get_untracked().is_none() && self.preview.get_untracked().is_none() {
            return;
        }
        self.clear_file();
        self.timestamp.set(String::new());
        self.message
            .set("已取消背包快照导入，本机背包记录未变更".into());
    }

    fn load(&self) {
        self.clear_file();
        let path = self.path.get_untracked();
        let path = path.trim().trim_matches('"');
        if path.is_empty() {
            self.message.set("请先选择背包快照文件".into());
            return;
        }
        let path = std::path::Path::new(path);
        match Archive::read(path) {
            Ok(archive) => {
                self.timestamp.set(archive.suggested_time(path));
                self.archive.set(Some(Rc::new(archive)));
            }
            Err(error) => self.message.set(error),
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one import review keeps identity, time, timezone, coverage, targets, and omissions visible"
    )]
    fn target_options(&self) -> impl IntoElement {
        let controls = self.clone();
        dynamic(move || {
            let archive = controls.archive.get()?;
            let profile = controls.profile.get();
            let targets = profile.uids;
            let missing_target = targets_missing(&archive, &targets);
            let label = match archive.uid.as_deref() {
                Some(uid) if targets.iter().any(|candidate| candidate == uid) => {
                    format!("文件声明游戏 UID：{uid}（仅写入该 UID）")
                }
                Some(uid) => format!("请先创建文件声明的 UID {uid} 数据空间"),
                None if targets.is_empty() => "请先创建导入目标的 UID 数据空间".to_owned(),
                None => "文件未声明 UID，请明确选择导入目标".to_owned(),
            };
            let omitted_confirmed = controls.omitted_confirmed;
            let include_empty = omitted_confirmed.get();
            let preview = controls.preview;
            let captured_at = archive.captured_at.clone();
            Some(
                view()
                    .gap_2()
                    .child(
                        text(format!(
                            "来源：{} · 格式 v{}",
                            archive.source, archive.version
                        ))
                        .test_id("inventory-import-source")
                        .text_size(px(13.0))
                        .text_color(MUTED_INK),
                    )
                    .child(
                        text(label)
                            .test_id("inventory-import-uid")
                            .text_size(px(13.0))
                            .text_color(BODY_INK),
                    )
                    .child(
                        text(format!("覆盖类别：{}", categories_label(archive.coverage)))
                            .test_id("inventory-import-coverage")
                            .text_size(px(13.0))
                            .text_color(MUTED_INK),
                    )
                    .child((archive.coverage != ALL && !include_empty).then(|| {
                        text(format!(
                            "文件包含：{}。未提供的类别保留本机记录。",
                            categories_label(archive.coverage)
                        ))
                        .text_size(px(13.0))
                        .text_color(MUTED_INK)
                    }))
                    .child((!archive.omitted_categories.is_empty()).then(|| {
                        view()
                            .gap_2()
                            .child(text(format!(
                                "文件未列出{}。请核对游戏内库存和扫描范围。",
                                archive.omitted_categories.join("、")
                            )))
                            .child(button(
                                if include_empty {
                                    "撤回空库存确认"
                                } else {
                                    "确认缺失类别的库存为空"
                                },
                                move || {
                                    omitted_confirmed.set(!include_empty);
                                    if preview.get_untracked().is_some() {
                                        preview.set(None);
                                    }
                                },
                            ))
                    }))
                    .child(captured_at.map(|time| {
                        view()
                            .gap_1()
                            .child(
                                text(format!("采集时间：{time}"))
                                    .test_id("inventory-import-captured-at")
                                    .text_size(px(13.0))
                                    .text_color(BODY_INK),
                            )
                            .child(
                                text(format!(
                                    "时区：{}",
                                    CaptureTime::parse(&time)
                                        .map_or_else(|_| "未知".into(), |time| time.timezone())
                                ))
                                .test_id("inventory-import-timezone")
                                .text_size(px(13.0))
                                .text_color(MUTED_INK),
                            )
                            .into_element()
                    }))
                    .child(
                        view().flex_row().flex_wrap().gap_2().children(
                            targets
                                .into_iter()
                                .filter(|uid| {
                                    archive.uid.as_ref().is_none_or(|expected| uid == expected)
                                })
                                .map(|uid| {
                                    let controls = controls.clone();
                                    let archive = archive.clone();
                                    let label = format!("预览背包导入至 UID {uid}");
                                    let test_id = format!("inventory-import-preview-{uid}");
                                    let target = uid;
                                    secondary_button_style(action_button(label, move || {
                                        controls.preview_import(&target, archive.clone());
                                    }))
                                    .test_id(&test_id)
                                    .into_element()
                                }),
                        ),
                    )
                    .child(missing_target.then(|| {
                        let open_profile = controls.open_profile.clone();
                        view().child(
                            secondary_button_style(action_button(
                                "前往角色资料创建 UID 数据空间",
                                move || {
                                    open_profile();
                                },
                            ))
                            .test_id("inventory-import-open-profile"),
                        )
                    })),
            )
        })
    }

    fn preview_import(&self, uid: &str, archive: Rc<Archive>) {
        self.preview.set(None);
        let time = self.timestamp.get_untracked();
        let coverage = if self.omitted_confirmed.get_untracked() {
            ALL
        } else {
            archive.coverage
        };
        let result = CaptureTime::parse(archive.captured_at.as_deref().unwrap_or(&time)).and_then(
            |captured_at| {
                let plan = store::preview(&self.db, uid, &archive, &captured_at, coverage)?;
                Ok(PendingImport {
                    archive,
                    captured_at,
                    plan,
                    inventory_revision: self.revision.get_untracked(),
                })
            },
        );
        match result {
            Ok(pending) => {
                self.message.set(String::new());
                self.preview.set(Some(Rc::new(pending)));
            }
            Err(error) => self.message.set(error),
        }
    }

    fn confirmation(&self) -> impl IntoElement {
        let controls = self.clone();
        dynamic(move || {
            let pending = controls.preview.get()?;
            if pending.inventory_revision != controls.revision.get() {
                return Some(view().child(text("本机历史已变化，请重新预览")));
            }
            let inventory = &pending.archive.inventory;
            let coverage = pending.plan.coverage;
            let effect = pending.plan.effect;
            let confirm = controls.clone();
            let counts = Category::ALL
                .into_iter()
                .filter(|category| coverage & *category as u8 != 0)
                .map(|category| match category {
                    Category::Weapons => format!("武器 {} 件", inventory.weapons.len()),
                    Category::Artifacts => format!("圣遗物 {} 件", inventory.artifacts.len()),
                    Category::Materials => format!("材料 {} 种", inventory.materials.len()),
                })
                .collect::<Vec<_>>()
                .join(" · ");
            let current_summary = match pending.plan.replaced.as_slice() {
                [] => None,
                [single] => Some(format!(
                    "目标 UID 最新相关快照：{} · {}",
                    single.captured_at,
                    categories_label(single.coverage)
                )),
                multiple => Some(format!(
                    "目标 UID 当前相关快照：{}",
                    multiple
                        .iter()
                        .map(|header| {
                            format!(
                                "{}（{}）",
                                header.captured_at,
                                categories_label(header.coverage)
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("、")
                )),
            };
            Some(
                view()
                    .gap_2()
                    .child(
                        text(format!("UID {} · {counts}", pending.plan.uid))
                            .test_id("inventory-import-preview-summary")
                            .text_size(px(14.0))
                            .text_color(INK),
                    )
                    .child(
                        text(format!("待导入采集时间：{}", pending.captured_at.original))
                            .test_id("inventory-import-preview-time")
                            .text_size(px(13.0))
                            .text_color(BODY_INK),
                    )
                    .child(current_summary.map(text))
                    .child(text(match effect {
                        ImportEffect::Latest => "导入后，各类别按采集时间显示最新记录。",
                        ImportEffect::Historical => "这份快照较旧，导入后可在历史中主动选择。",
                        ImportEffect::Duplicate => "这份背包快照已保存。",
                    }))
                    .child((effect != ImportEffect::Duplicate).then(|| {
                        view()
                            .gap_2()
                            .child(text(if coverage == ALL {
                                "请确认三类数据均已完整采集，且扫描时未筛掉装备。"
                            } else {
                                "请确认文件提供的类别已经完整采集。"
                            }))
                            .child(
                                secondary_button_style(action_button(
                                    if coverage == ALL {
                                        "备份并确认完整导入"
                                    } else {
                                        "备份并确认导入所含类别"
                                    },
                                    move || {
                                        confirm.commit(&pending);
                                    },
                                ))
                                .test_id("inventory-import-confirm"),
                            )
                    })),
            )
        })
    }

    fn commit(&self, pending: &Rc<PendingImport>) {
        if pending.inventory_revision != self.revision.get_untracked()
            || !self
                .preview
                .get_untracked()
                .is_some_and(|current| Rc::ptr_eq(&current, pending))
        {
            return;
        }
        self.preview.set(None);
        match store::import(
            &self.db,
            &pending.archive,
            &pending.captured_at,
            &pending.plan,
        ) {
            Ok(backups) => {
                self.revision.update(|revision| *revision += 1);
                let paths = backups
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join("、");
                self.message.set(format!(
                    "已导入 UID {} 的背包快照。导入前备份：{paths}",
                    pending.plan.uid,
                ));
            }
            Err(error) => self.message.set(format!("导入失败：{error}")),
        }
    }
}

fn targets_missing(archive: &Archive, uids: &[String]) -> bool {
    archive
        .uid
        .as_deref()
        .is_some_and(|uid| !uids.iter().any(|candidate| candidate == uid))
}

#[derive(Clone)]
struct SyncControls {
    db: LocalDb,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    miyoushe: Rc<dyn MiyoushePort>,
    syncing: Signal<bool>,
    message: Signal<Option<(String, String)>>,
    data: Option<Arc<Data>>,
}

impl SyncControls {
    fn section(&self) -> View {
        let status = self.clone();
        let action = self.clone();
        let gate = self.clone();
        view()
            .gap_2()
            .child(
                text("米游社材料同步")
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(INK),
            )
            .child(dynamic(move || status.status()))
            .child(dynamic(move || {
                if gate.matching_account().is_none() {
                    return view();
                }
                let action = action.clone();
                secondary_button_style(action_button("从米游社同步材料", move || {
                    if action.syncing.get_untracked() {
                        return;
                    }
                    if let Some(account) = action.matching_account() {
                        action.run(account);
                    }
                }))
                .test_id("inventory-sync-materials")
            }))
    }

    fn matching_account(&self) -> Option<VerifiedAccount> {
        let state = self.profile.get();
        state
            .active_uid
            .as_deref()
            .zip(state.account.as_ref())
            .filter(|(uid, account)| *uid == account.uid.as_str())
            .map(|(_, account)| account.clone())
    }

    fn status(&self) -> View {
        let Some(account) = self.matching_account() else {
            return view()
                .test_id("inventory-sync-unavailable")
                .child(
                    text("只有浏览 UID 与米游社授权 UID 一致时，才能同步材料。武器和圣遗物仍可从快照独立查看。")
                        .text_size(px(13.0))
                        .text_color(MUTED_INK),
                );
        };
        let status = if self.syncing.get() {
            "正在从米游社同步材料…".to_owned()
        } else {
            self.message
                .get()
                .filter(|(uid, _)| *uid == account.uid)
                .map_or_else(|| "尚未从米游社同步材料。".to_owned(), |(_, text)| text)
        };
        view()
            .gap_1()
            .child(
                text("通过当前米游社授权的养成计算器同步角色与武器培养材料，自动备份并保留已有武器与圣遗物记录。")
                    .text_size(px(13.0))
                    .text_color(MUTED_INK),
            )
            .child(
                text(status)
                    .test_id("inventory-sync-status")
                    .text_size(px(13.0))
                    .text_color(BODY_INK),
            )
            .child(
                text(format!("同步目标 UID：{}", account.uid))
                    .text_size(px(12.0))
                    .text_color(MUTED_INK)
                    .tabular_nums(),
            )
    }

    fn run(&self, account: VerifiedAccount) {
        let uid = account.uid.clone();
        let request = {
            let grant = match self.db.grant(GrantScope::VerifiedWeb(&account)) {
                Ok(grant) => grant,
                Err(error) => {
                    self.message
                        .set(Some((uid, format!("米游社材料同步失败：{error}"))));
                    return;
                }
            };
            let Some(auth) = grant.authorization else {
                self.message.set(Some((
                    uid,
                    "米游社材料同步失败：米游社授权已变化或移除，请先重新检查授权".into(),
                )));
                return;
            };
            crate::launcher::MaterialSyncRequest {
                account: account.clone(),
                web_cookie: auth.cookie_header,
                data: self.data.clone(),
            }
        };
        let db = self.db.clone();
        let profile = self.profile;
        let revision = self.revision;
        let syncing = self.syncing;
        let message = self.message;
        let miyoushe = self.miyoushe.clone();
        let starting_revision = revision.get_untracked();
        syncing.set(true);
        message.set(None);
        {
            spawn(async move {
                let result = miyoushe.sync_mihoyo_materials(request).await;
                syncing.set(false);
                if profile.get_untracked().account.as_ref() != Some(&account) {
                    message.set(Some((
                        uid,
                        "米游社授权已变化，本次材料同步结果未写入。".into(),
                    )));
                    return;
                }
                if revision.get_untracked() != starting_revision {
                    message.set(Some((
                        uid,
                        "本机历史已变化，本次材料同步结果未写入，请重新同步。".into(),
                    )));
                    return;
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
                                revision.update(|value| *value += 1);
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
                                message.set(Some((
                                    uid,
                                    format!(
                                        "已从米游社同步 UID {} 的 {count} 种材料{note}。同步前备份：{paths}",
                                        account.uid
                                    ),
                                )));
                            }
                            Err(error) => {
                                message.set(Some((uid, format!("保存米游社材料失败：{error}"))));
                            }
                        }
                    }
                    Err(error) => {
                        message.set(Some((uid, format!("米游社材料同步失败：{error}"))));
                    }
                }
            });
        }
    }
}
