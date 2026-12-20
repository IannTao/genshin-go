use super::{
    ALL, ARTIFACTS, MATERIALS, WEAPONS,
    archive::{Archive, Artifact, CaptureTime, Inventory, Weapon},
    slot_label, stat_label,
    store::{self, Header, ImportEffect},
};
use crate::{
    archive_json::file_button,
    encyclopedia::{Category as EncyclopediaCategory, Data, EntryRef},
    error_text::{
        Notice, danger, local_db, notice_banner, notice_banner_with_id, status_notice_with_id,
    },
    image_cache::{ImageCache, ImageCategory, Placeholder},
    item_icon::IconSlot,
    launcher::MiyoushePort,
    local_db::{GrantScope, LocalDb},
    profile::{Profile, VerifiedAccount, snapshot_time_from_raw},
};
use genshin_go_ui::components::{
    DisclosureProps, action_button, action_button_with, action_row, button, card_surface,
    disclosure_section_with, empty_state, path_input, primary_button, quiet_badge, search_input,
    segment_button, segmented_control, styled_input, tone_badge,
};
use genshin_go_ui::dialog::{DialogContent, PanelDialogProps, panel_dialog};
use genshin_go_ui::icons;
use genshin_go_ui::pagination::{
    PageState, PagerLayout, PagerProps, page_status_text, page_status_text_compact, pager,
    pager_buttons,
};
use genshin_go_ui::spacing::{RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3};
use genshin_go_ui::tokens::{BORDER, CARD, Tone};
use genshin_go_ui::typography::{
    body_text, card_heading, control_text, meta_text, muted_text, tabular_value,
};
use nsh_core::element::Styled;
use nsh_core::prelude::*;
use std::{rc::Rc, sync::Arc};

#[cfg(test)]
mod tests;

const PAGE_SIZE: usize = 30;
/// Snapshot history entries mounted at once; long histories keep their old
/// snapshots reachable through paging instead of mounting every button.
const HISTORY_PAGE_SIZE: usize = 20;
const DISPLAY_TIMEZONE: &str = "UTC+8";

/// Maps a stored snapshot source to the player-facing name.
fn source_label(source: &str) -> &'static str {
    match source {
        "Genshin-Go" => "内置抓包",
        "米游社养成计算器" => "米游社材料同步",
        _ => "导入的背包快照文件",
    }
}

/// Formats a stored capture timestamp in the page's unified display timezone.
fn capture_display(raw: &str) -> String {
    snapshot_time_from_raw(raw)
        .map_or_else(|| CaptureTime::format_display(raw), |time| time.display)
}

pub(super) fn section(context: super::InventoryContext) -> View {
    let super::InventoryContext {
        db,
        profile,
        revision,
        encyclopedia,
        image_cache,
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
            image_cache,
            miyoushe,
            open_profile,
            open_library,
        ),
        Err(error) => view().child(notice_banner(&danger(format!(
            "无法读取背包数据：{}",
            local_db(&error)
        )))),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "the warehouse page shares its data services and navigation callbacks with the browser"
)]
fn warehouse(
    db: &LocalDb,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    encyclopedia: Option<&crate::encyclopedia::Encyclopedia>,
    image_cache: Option<ImageCache>,
    miyoushe: Rc<dyn MiyoushePort>,
    open_profile: Rc<dyn Fn()>,
    open_library: Rc<dyn Fn(EntryRef)>,
) -> View {
    let db = db.clone();
    let data = encyclopedia.and_then(|encyclopedia| encyclopedia.data().ok());
    let browser_open_profile = open_profile.clone();
    let import = ImportControls::new(db.clone(), profile, revision, open_profile);
    let sync = SyncControls {
        db: db.clone(),
        profile,
        revision,
        miyoushe,
        syncing: signal(false),
        generation: signal(0_u64),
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
            action_row()
                .child(
                    action_button("导入背包快照", move || {
                        import_toggle.update(|open| *open = !*open);
                    })
                    .test_id("inventory-import-toggle"),
                )
                .child(
                    action_button("同步养成材料", move || {
                        sync_toggle.update(|open| *open = !*open);
                    })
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
            image_cache,
            open_library,
            browser_open_profile,
            import_open,
        ))
}

#[expect(
    clippy::too_many_arguments,
    reason = "the browser view keeps the shared database, profile, cache, and navigation bindings together"
)]
fn browser(
    db: LocalDb,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    data: Option<Arc<Data>>,
    image_cache: Option<ImageCache>,
    open_library: Rc<dyn Fn(EntryRef)>,
    open_profile: Rc<dyn Fn()>,
    import_open: Signal<bool>,
) -> impl IntoElement {
    dynamic(move || {
        revision.get();
        let Some(uid) = profile.get().active_uid else {
            return empty_state(
                "请在账号管理中选择游戏 UID",
                "选择游戏 UID 后，才能查看该 UID 的背包仓库快照。",
                Some(
                    primary_button("前往账号管理", {
                        let open_profile = open_profile.clone();
                        move || open_profile()
                    })
                    .test_id("inventory-empty-cta"),
                ),
            )
            .test_id("inventory-empty-state");
        };
        let heading = view()
            .gap_1()
            .child(card_heading(format!("UID {uid} 的背包仓库")).tabular_nums())
            .child(muted_text(
                "按类别读取最新可用快照；旧快照保留原采集时间与来源。",
            ));
        match store::list(&db, &uid) {
            Ok(history) if history.is_empty() => heading.child(
                empty_state(
                    "暂无背包快照",
                    "下一步：点击「导入背包快照」读取背包快照文件，或在「首页」启动游戏交给内置抓包同步。",
                    Some(
                        primary_button("导入背包快照", move || {
                            import_open.update(|open| *open = true);
                        })
                        .test_id("inventory-empty-import"),
                    ),
                )
                .test_id("inventory-empty-snapshot"),
            ),
            Ok(history) => heading.child(snapshot_browser(
                db.clone(),
                uid,
                history,
                data.clone(),
                image_cache.clone(),
                open_library.clone(),
                import_open,
            )),
            Err(error) => heading.child(notice_banner(&danger(error))),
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
    image_cache: Option<ImageCache>,
    open_library: Rc<dyn Fn(EntryRef)>,
    import_open: Signal<bool>,
) -> View {
    let selected = signal(0);
    let category = signal(Category::Weapons);
    let page = PageState::new();
    let history_open = signal(false);
    let history_page = PageState::new();
    let query = signal(String::new());
    let order = signal(Order::Rarity);
    let history_count = history.len();
    let history = Rc::new(history);
    let options = history.clone();
    view()
        .gap_2()
        .child((history_count > 1).then(|| {
            disclosure_section_with(
                DisclosureProps {
                    toggle_test_id: "inventory-history-toggle",
                    content_test_id: "inventory-history",
                    title: "背包快照历史".into(),
                    summary: Some(format!("共 {history_count} 份快照").into()),
                    default_open: false,
                },
                history_open,
                move || {
                    let window = history_page.window(options.len(), HISTORY_PAGE_SIZE);
                    let mut list =
                        view()
                            .gap_1()
                            .children(window.slice(&options).iter().enumerate().map(
                                |(offset, header)| {
                                    let index = window.start + offset;
                                    let display_time = capture_display(&header.captured_at);
                                    let source = source_label(&header.source);
                                    let label = if index == 0 {
                                        format!("最新背包快照 · {source} · {display_time}")
                                    } else {
                                        format!(
                                            "旧快照：{display_time} · {source} · {}",
                                            categories_label(header.coverage)
                                        )
                                    };
                                    action_row()
                                        .child(
                                            action_button(label, move || {
                                                selected.set(index);
                                                page.reset();
                                            })
                                            .test_id(&format!("inventory-history-{index}")),
                                        )
                                        .into_element()
                                },
                            ));
                    if window.pages > 1 {
                        list = list.child(pager(
                            &PagerProps::new(window)
                                .id_prefix("inventory-history")
                                .status_text(page_status_text(window))
                                .status_test_id("inventory-history-status")
                                .previous_label("上一页快照")
                                .next_label("下一页快照")
                                .layout(PagerLayout::Inline),
                            move |target| history_page.set(target),
                        ));
                    }
                    card_surface()
                        .test_id("inventory-history-panel")
                        .gap_1()
                        .child(list)
                },
            )
        }))
        .child(segmented_control(Category::ALL.into_iter().map(|target| {
            segment_button(
                target.test_id(),
                target.label(),
                move || category.get() == target,
                move || {
                    category.set(target);
                    page.reset();
                    if !target.orders().contains(&order.get()) {
                        order.set(Order::Rarity);
                    }
                },
            )
        })))
        .child(
            search_input()
                .test_id("inventory-search")
                .label("查找背包物品")
                .placeholder("按名称、类型或品质查找")
                .value(move || query.get())
                .on_change(move |value: &str| {
                    query.set(value.to_owned());
                    page.reset();
                }),
        )
        .child(dynamic(move || {
            let category = category.get();
            segmented_control(category.orders().iter().copied().map(|candidate| {
                segment_button(
                    candidate.test_id(),
                    candidate.label(),
                    move || order.get() == candidate,
                    move || {
                        order.set(candidate);
                        page.reset();
                    },
                )
            }))
        }))
        .child(dynamic(move || {
            let index = selected.get();
            let category = category.get();
            let bit = category as u8;
            let header = if index == 0 {
                let Some(header) = history.iter().find(|header| header.coverage & bit != 0) else {
                    return view().child(control_text(format!("{}记录尚未采集", category.label())));
                };
                header
            } else {
                &history[index]
            };
            let content = if header.coverage & bit == 0 {
                view().child(control_text(format!(
                    "此旧快照未包含{}记录",
                    category.label()
                )))
            } else {
                match store::read(&db, &uid, header.id) {
                    Ok(inventory) => inventory_rows(
                        &inventory,
                        category,
                        page,
                        query,
                        order,
                        data.clone(),
                        image_cache.clone(),
                        open_library.clone(),
                    ),
                    Err(error) => view().child(notice_banner(&danger(format!(
                        "无法读取背包快照：{}",
                        local_db(&error)
                    )))),
                }
            };
            view()
                .gap_3()
                .child(snapshot_status(&uid, header, index, import_open))
                .child(content)
        }))
}

fn snapshot_status(uid: &str, header: &Header, index: usize, import_open: Signal<bool>) -> View {
    let time = snapshot_time_from_raw(&header.captured_at);
    let stale = time.as_ref().is_some_and(|time| time.stale);
    let source = source_label(&header.source);
    let kind = match (index, header.coverage) {
        (0, ALL) => "最新完整快照",
        (0, _) => "最新分类快照",
        _ => "历史快照",
    };
    let mut details = view()
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_3));
    if stale {
        details =
            details.child(tone_badge("数据已过期", Tone::Warning).test_id("inventory-stale-badge"));
    }
    details = details
        .child(status_field(
            meta_text("UID"),
            tabular_value(uid.to_owned()),
        ))
        .child(status_field(meta_text("来源"), body_text(source)))
        .child(match &time {
            Some(time) => status_field(
                meta_text("上次采集"),
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(SPACE_1))
                    .child(tabular_value(time.display.clone()))
                    .child(meta_text(time.relative.clone()).tabular_nums()),
            ),
            None => status_field(meta_text("上次采集"), body_text("未知时间")),
        })
        .child(status_field(meta_text("快照"), body_text(kind)));
    let mut strip = view()
        .test_id("inventory-status-strip")
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(SPACE_3))
        .px(px(SPACE_3))
        .py(px(SPACE_2))
        .rounded(px(RADIUS_CONTROL))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .child(details);
    if stale {
        strip = strip.child(
            action_button("导入新快照", move || {
                import_open.update(|open| *open = true);
            })
            .test_id("inventory-stale-import"),
        );
    }
    strip
}

fn status_field(label: impl IntoElement, value: impl IntoElement) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_1))
        .child(label.into_element())
        .child(value.into_element())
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
    icon_url: Option<String>,
}

#[expect(
    clippy::too_many_arguments,
    reason = "one row renderer binds the snapshot, category, paging, filters, cache, and library link"
)]
fn inventory_rows(
    inventory: &Inventory,
    category: Category,
    page: PageState,
    query: Signal<String>,
    order: Signal<Order>,
    data: Option<Arc<Data>>,
    images: Option<ImageCache>,
    open_library: Rc<dyn Fn(EntryRef)>,
) -> View {
    let query_signal = query;
    // Resolving each entry against the encyclopedia is the expensive part, so
    // rows are collected once per snapshot/category instead of on every
    // keystroke and page turn.
    let rows = Rc::new(collect_rows(inventory, category, data.as_deref()));
    // Filtering and sorting rerun only when the keyword or order changes;
    // turning a page only slices the index list.
    let indexed = computed({
        let rows = rows.clone();
        move || {
            let text = query.get();
            let text = text.trim().to_owned();
            let order = order.get();
            let mut indices = rows
                .iter()
                .enumerate()
                .filter(|(_, row)| matches(row, category, &text))
                .map(|(index, _)| index)
                .collect::<Vec<_>>();
            sort_rows(&mut indices, &rows, order);
            Rc::new(indices)
        }
    });
    view().child(dynamic(move || {
        let indices = indexed.get();
        let total = indices.len();
        let window = page.window(total, PAGE_SIZE);
        let order = order.get();
        if total == 0 {
            return if query.get().trim().is_empty() {
                empty_state(
                    format!("此快照无{}记录", category.label()),
                    "该快照未包含这一类别的条目；可切换类别或导入覆盖该类别的快照。",
                    None,
                )
            } else {
                empty_state(
                    format!("没有匹配的{}", category.label()),
                    "请调整名称、类型或品质关键词；也可以清除当前搜索条件。",
                    Some(button("清除搜索", move || {
                        query_signal.set(String::new());
                    })),
                )
                .test_id("inventory-empty-filter")
            };
        }
        let visible = window
            .slice(&indices)
            .iter()
            .enumerate()
            .map(|(offset, &index)| {
                item_card(
                    &rows[index],
                    window.start + offset,
                    data.as_deref(),
                    images.as_ref(),
                    &open_library,
                )
            })
            .collect::<Vec<_>>();
        let pager = PagerProps::new(window)
            .id_prefix("inventory-page")
            .previous_label("上一页背包")
            .next_label("下一页背包")
            .hide_unavailable();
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
                        muted_text(format!(
                            "{} · 共 {total} 项 · {} · {}",
                            category.label(),
                            page_status_text_compact(window),
                            order.label()
                        ))
                        .test_id("inventory-summary")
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
            .child(pager_buttons(&pager, move |target| page.set(target)))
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

fn weapon_row(weapon: &Weapon, index: usize, data: Option<&Data>) -> Row {
    let (name, target) = resolved(data, &weapon.key, Category::Weapons);
    let rarity = rarity_of(data, target);
    let icon_url = target
        .zip(data)
        .and_then(|(entry, data)| crate::item_icon::entry_icon_url(data, entry));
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
            |owner| format!("装备于 {}", equipped_owner_name(data, owner)),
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
        icon_url,
    }
}

fn artifact_row(artifact: &Artifact, index: usize, data: Option<&Data>) -> Row {
    let (name, target) = resolved(data, &artifact.set_key, Category::Artifacts);
    let icon_url = target.zip(data).and_then(|(entry, data)| {
        crate::item_icon::entry_icon_url_for_slot(data, entry, Some(&artifact.slot_key))
    });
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
        icon_url,
    }
}

fn material_row(key: &str, amount: u32, index: usize, data: Option<&Data>) -> Row {
    let (name, target) = resolved(data, key, Category::Materials);
    let rarity = rarity_of(data, target);
    let icon_url = target
        .zip(data)
        .and_then(|(entry, data)| crate::item_icon::entry_icon_url(data, entry));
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
        icon_url,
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

fn kind_icon(kind: &str) -> &'static str {
    match kind {
        "weapon" => icons::SWORD,
        "artifact" => icons::GEM,
        _ => icons::PACKAGE,
    }
}

fn item_card(
    row: &Row,
    position: usize,
    data: Option<&Data>,
    images: Option<&ImageCache>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let placeholder = Placeholder::new(match row.kind {
        "weapon" => ImageCategory::Weapon,
        "artifact" => ImageCategory::Artifact,
        _ => ImageCategory::Material,
    })
    .with_rarity(row.rarity);
    let mut card = card_surface()
        .test_id(&format!("inventory-{}-card-{position}", row.kind))
        .flex_1()
        .min_w(px(220.0))
        .max_w(px(260.0))
        .min_h(px(192.0))
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .items_start()
                .gap_2()
                .child(
                    IconSlot {
                        images,
                        url: row.icon_url.clone(),
                        placeholder,
                        fallback_icon: kind_icon(row.kind),
                        size: 36.0,
                        test_id: format!("inventory-{}-icon-{position}", row.kind),
                        image_test_id: None,
                        placeholder_test_id: None,
                    }
                    .view(),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1()
                        .child(
                            card_heading(row.name.clone())
                                .test_id(&format!("inventory-{}-title-{position}", row.kind))
                                .w_full()
                                .min_w(px(0.0))
                                .truncate(),
                        )
                        .child(
                            body_text(row.subtitle.clone())
                                .tabular_nums()
                                .test_id(&format!("inventory-{}-subtitle-{position}", row.kind))
                                .w_full()
                                .min_w(px(0.0)),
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
            meta_text(row.detail.clone())
                .tabular_nums()
                .test_id(&format!("inventory-{}-detail-{position}", row.kind))
                .w_full()
                .min_w(px(0.0)),
        )
        .child(view().flex_1());
    if let (Some(entry), Some(data)) = (row.target, data) {
        let open_library = open_library.clone();
        card = card.child(
            action_button("查看资料", move || {
                open_library(entry);
            })
            .test_id(&format!(
                "inventory-{}-link-{}-{}",
                row.kind,
                data.slug(entry),
                row.index
            ))
            .h(px(32.0))
            .px_2()
            .py_1(),
        );
    } else {
        card = card.child(meta_text("暂无对应资料"));
    }
    card
}

fn resolve(data: Option<&Data>, key: &str, category: Category) -> Option<(String, EntryRef)> {
    let data = data?;
    let entry = crate::item_icon::resolve_item_entry(data, category.encyclopedia_category(), key)?;
    Some((data.name(entry).to_owned(), entry))
}

fn resolved(data: Option<&Data>, key: &str, category: Category) -> (String, Option<EntryRef>) {
    resolve(data, key, category).map_or_else(
        || ("未识别的物品".to_owned(), None),
        |(name, entry)| (name, Some(entry)),
    )
}

fn equipped_owner_name(data: Option<&Data>, owner: &str) -> String {
    let owner = owner.trim();
    data.and_then(|data| {
        crate::item_icon::resolve_item_entry(data, EncyclopediaCategory::Characters, owner)
            .map(|entry| data.name(entry).to_owned())
    })
    .unwrap_or_else(|| "已装备角色".to_owned())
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
    message: Signal<Option<Notice>>,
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
            message: signal(None),
        }
    }

    fn panel(&self) -> View {
        let content = self.clone();
        let cancel = self.clone();
        panel_dialog(
            PanelDialogProps {
                test_id: "inventory-import-panel",
                title: "导入背包快照".into(),
                cancel_test_id: "inventory-import-cancel",
                cancel_label: "取消导入".into(),
            },
            move || cancel.cancel(),
            move || {
                DialogContent::new(
                    view()
                        .gap_2()
                        .child(muted_text(
                            "读取背包快照文件，核对 UID、采集时间、时区与覆盖类别；确认后先备份再写入。",
                        ))
                        .child(content.file_input())
                        .child(content.captured_at_field())
                        .child(content.target_options())
                        .child(content.confirmation())
                        .child(status_notice_with_id(
                            "inventory-import-message",
                            content.message,
                        )),
                    Vec::new(),
                )
            },
        )
    }

    fn file_input(&self) -> View {
        let path = self.path;
        let edit = self.clone();
        let pick = self.clone();
        let read = self.clone();
        view()
            .gap_2()
            .child(
                path_input()
                    .test_id("inventory-file")
                    .label("背包快照文件路径")
                    .placeholder("背包快照文件路径")
                    .value(move || path.get())
                    .on_change(move |value: &str| {
                        path.set(value.to_owned());
                        edit.clear_file();
                    }),
            )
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
                        Err(error) => pick.message.set(Some(danger(error))),
                    }))
                    .child(
                        action_button("读取文件", move || {
                            read.load();
                        })
                        .test_id("inventory-import-read"),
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
                muted_text("请输入原始采集时间及其时区。Inventory Kamera 或 GGScanner 的原始文件名可提供本地时间。"),
            )
            .child(
                styled_input()
                    .test_id("inventory-captured-at")
                    .label("原始采集时间（含时区）")
                    .placeholder("2026-10-09T08:00:00+08:00")
                    .value(move || timestamp.get())
                    .on_change(move |value: &str| {
                        timestamp.set(value.to_owned());
                        if preview.get_untracked().is_some() {
                            preview.set(None);
                        }
                        message.set(None);
                    }),
            )
    }

    fn clear_file(&self) {
        if self.preview.get_untracked().is_some() {
            self.preview.set(None);
        }
        if self.archive.get_untracked().is_some() {
            self.archive.set(None);
        }
        self.omitted_confirmed.set(false);
        self.message.set(None);
    }

    fn cancel(&self) {
        if self.archive.get_untracked().is_none() && self.preview.get_untracked().is_none() {
            return;
        }
        self.clear_file();
        self.timestamp.set(String::new());
        self.message
            .set(Some(Notice::info("已取消背包快照导入，本机背包记录未变更")));
    }

    fn load(&self) {
        self.clear_file();
        let path = self.path.get_untracked();
        let path = path.trim().trim_matches('"');
        if path.is_empty() {
            self.message
                .set(Some(Notice::warning("请先选择背包快照文件")));
            return;
        }
        let path = std::path::Path::new(path);
        match Archive::read(path) {
            Ok(archive) => {
                self.timestamp.set(archive.suggested_time(path));
                self.archive.set(Some(Rc::new(archive)));
            }
            Err(error) => self.message.set(Some(danger(error))),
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
                        muted_text(format!("来源：{}", source_label(&archive.source)))
                            .test_id("inventory-import-source"),
                    )
                    .child(
                        body_text(label)
                            .tabular_nums()
                            .test_id("inventory-import-uid"),
                    )
                    .child(
                        muted_text(format!("覆盖类别：{}", categories_label(archive.coverage)))
                            .test_id("inventory-import-coverage"),
                    )
                    .child((archive.coverage != ALL && !include_empty).then(|| {
                        muted_text(format!(
                            "文件包含：{}。未提供的类别保留本机记录。",
                            categories_label(archive.coverage)
                        ))
                    }))
                    .child((!archive.omitted_categories.is_empty()).then(|| {
                        view()
                            .gap_2()
                            .child(control_text(format!(
                                "文件未列出{}。请核对游戏内库存和扫描范围。",
                                archive.omitted_categories.join("、")
                            )))
                            .child(action_row().child(button(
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
                            )))
                    }))
                    .child(captured_at.map(|time| {
                        let formatted = snapshot_time_from_raw(&time);
                        let content = formatted.as_ref().map_or_else(
                            || format!("采集时间：{}", CaptureTime::format_display(&time)),
                            |time| format!("采集时间：{} · {}", time.display, time.relative),
                        );
                        view()
                            .gap_1()
                            .child(
                                body_text(content)
                                    .tabular_nums()
                                    .test_id("inventory-import-captured-at"),
                            )
                            .child(
                                muted_text(format!("时区：{DISPLAY_TIMEZONE}"))
                                    .test_id("inventory-import-timezone"),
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
                                    action_button(label, move || {
                                        controls.preview_import(&target, archive.clone());
                                    })
                                    .test_id(&test_id)
                                    .into_element()
                                }),
                        ),
                    )
                    .child(missing_target.then(|| {
                        let open_profile = controls.open_profile.clone();
                        action_row().child(
                            action_button("前往账号管理创建 UID 数据空间", move || {
                                open_profile();
                            })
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
                self.message.set(None);
                self.preview.set(Some(Rc::new(pending)));
            }
            Err(error) => self.message.set(Some(danger(error))),
        }
    }

    fn confirmation(&self) -> impl IntoElement {
        let controls = self.clone();
        dynamic(move || {
            let pending = controls.preview.get()?;
            if pending.inventory_revision != controls.revision.get() {
                return Some(view().child(control_text("本机历史已变化，请重新预览")));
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
            Some(
                view()
                    .gap_2()
                    .child(
                        control_text(format!("UID {} · {counts}", pending.plan.uid))
                            .tabular_nums()
                            .test_id("inventory-import-preview-summary"),
                    )
                    .child(
                        body_text(format!(
                            "待导入采集时间：{}",
                            capture_display(&pending.captured_at.original)
                        ))
                        .tabular_nums()
                        .test_id("inventory-import-preview-time"),
                    )
                    .child(current_summary.map(|summary| control_text(summary).tabular_nums()))
                    .child(control_text(match effect {
                        ImportEffect::Latest => "导入后，各类别按采集时间显示最新记录。",
                        ImportEffect::Historical => "这份快照较旧，导入后可在历史中主动选择。",
                        ImportEffect::Duplicate => "这份背包快照已保存。",
                    }))
                    .child((effect != ImportEffect::Duplicate).then(|| {
                        view()
                            .gap_2()
                            .child(control_text(if coverage == ALL {
                                "请确认三类数据均已完整采集，且扫描时未筛掉装备。"
                            } else {
                                "请确认文件提供的类别已经完整采集。"
                            }))
                            .child(
                                action_row().child(
                                    action_button(
                                        if coverage == ALL {
                                            "备份并确认完整导入"
                                        } else {
                                            "备份并确认导入所含类别"
                                        },
                                        move || {
                                            confirm.commit(&pending);
                                        },
                                    )
                                    .test_id("inventory-import-confirm"),
                                ),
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
                self.message.set(Some(Notice::success(format!(
                    "已导入 UID {} 的背包快照。导入前备份：{paths}",
                    pending.plan.uid,
                ))));
            }
            Err(error) => self
                .message
                .set(Some(danger(format!("导入失败：{}", local_db(&error))))),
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
    generation: Signal<u64>,
    message: Signal<Option<(String, Notice)>>,
    data: Option<Arc<Data>>,
}

impl SyncControls {
    fn section(&self) -> View {
        let status = self.clone();
        let action = self.clone();
        let gate = self.clone();
        view()
            .gap_2()
            .child(card_heading("米游社材料同步"))
            .child(dynamic(move || status.status()))
            .child(dynamic(move || {
                if gate.matching_account().is_none() {
                    return view();
                }
                let action = action.clone();
                let cancel = action.clone();
                let syncing = action.syncing;
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        action_button_with(
                            "同步养成材料",
                            move || {
                                if action.syncing.get_untracked() {
                                    return;
                                }
                                if let Some(account) = action.matching_account() {
                                    action.run(account);
                                }
                            },
                            Some(Rc::new(move || !syncing.get())),
                        )
                        .0
                        .test_id("inventory-sync-materials")
                        .disabled(move || syncing.get())
                        .disabled_style(|style| style.opacity(0.5)),
                    )
                    .child(when(
                        move || syncing.get(),
                        move || {
                            let cancel = cancel.clone();
                            action_button("取消同步", move || {
                                cancel.cancel();
                            })
                            .test_id("inventory-sync-cancel")
                        },
                    ))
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
                    muted_text("只有浏览 UID 与米游社授权 UID 一致时，才能同步材料。武器和圣遗物仍可从快照独立查看。"),
                );
        };
        let syncing = self.syncing;
        let status = if syncing.get() {
            None
        } else {
            self.message
                .get()
                .filter(|(uid, _)| *uid == account.uid)
                .map(|(_, notice)| notice)
        };
        view()
            .gap_1()
            .child(
                muted_text("通过当前米游社授权的养成计算器同步角色与武器培养材料，自动备份并保留已有武器与圣遗物记录。"),
            )
            .child(dynamic(move || match status.clone() {
                Some(notice) => Some(
                    notice_banner_with_id("inventory-sync-status", &notice).into_element(),
                ),
                None => Some(
                    body_text(if syncing.get() {
                        "正在同步养成材料…"
                    } else {
                        "尚未同步养成材料。"
                    })
                    .test_id("inventory-sync-status")
                    .into_element(),
                ),
            }))
            .child(
                meta_text(format!("同步目标 UID：{}", account.uid))
                    .tabular_nums(),
            )
    }

    fn cancel(&self) {
        if !self.syncing.get_untracked() {
            return;
        }
        self.generation.update(|value| *value += 1);
        self.syncing.set(false);
        if let Some(account) = self.matching_account() {
            self.message.set(Some((
                account.uid,
                Notice::info("已取消材料同步，本次结果不会写入。"),
            )));
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one material sync keeps its authorization guard, revision checks, save, and status copy together"
    )]
    fn run(&self, account: VerifiedAccount) {
        let uid = account.uid.clone();
        let request = {
            let grant = match self.db.grant(GrantScope::VerifiedWeb(&account)) {
                Ok(grant) => grant,
                Err(error) => {
                    self.message.set(Some((
                        uid,
                        danger(format!("米游社材料同步失败：{}", local_db(&error))),
                    )));
                    return;
                }
            };
            let Some(auth) = grant.authorization else {
                self.message.set(Some((
                    uid,
                    Notice::danger("米游社材料同步失败：米游社授权已变化或移除，请先重新检查授权"),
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
        let generation = self.generation;
        let message = self.message;
        let miyoushe = self.miyoushe.clone();
        let starting_revision = revision.get_untracked();
        let starting_generation = generation.get_untracked();
        syncing.set(true);
        message.set(None);
        {
            spawn(async move {
                let result = miyoushe.sync_mihoyo_materials(request).await;
                if generation.get_untracked() != starting_generation {
                    return;
                }
                syncing.set(false);
                if profile.get_untracked().account.as_ref() != Some(&account) {
                    message.set(Some((
                        uid,
                        Notice::warning("米游社授权已变化，本次材料同步结果未写入。"),
                    )));
                    return;
                }
                if revision.get_untracked() != starting_revision {
                    message.set(Some((
                        uid,
                        Notice::warning("本机历史已变化，本次材料同步结果未写入，请重新同步。"),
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
                                    Notice::success(format!(
                                        "已从米游社同步 UID {} 的 {count} 种材料{note}。同步前备份：{paths}",
                                        account.uid
                                    )),
                                )));
                            }
                            Err(error) => {
                                message.set(Some((
                                    uid,
                                    danger(format!("保存米游社材料失败：{}", local_db(&error))),
                                )));
                            }
                        }
                    }
                    Err(error) => {
                        message.set(Some((
                            uid,
                            danger(format!("米游社材料同步失败：{}", local_db(&error))),
                        )));
                    }
                }
            });
        }
    }
}
