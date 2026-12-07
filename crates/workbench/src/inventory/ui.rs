use super::{
    ALL, ARTIFACTS, MATERIALS, WEAPONS,
    archive::{Artifact, Inventory, Weapon},
    slot_label, stat_label,
    store::{self, Header},
};
use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Data, EntryRef},
    launcher::{
        BODY_INK, CONTROL, INK, MUTED_INK, action_button, button, card_surface, quiet_badge,
        secondary_button_style, segment_button, segmented_control, status_strip,
    },
    local_db::LocalDb,
    profile::Profile,
};
use nsh_core::prelude::*;
use std::{rc::Rc, sync::Arc};

const PAGE_SIZE: usize = 30;

pub(super) fn section(context: super::InventoryContext) -> View {
    let super::InventoryContext {
        db,
        profile,
        revision,
        encyclopedia,
        open_library,
    } = context;
    match db {
        Ok(db) => warehouse(&db, profile, revision, encyclopedia.as_ref(), open_library),
        Err(error) => view().child(text(error)),
    }
}

fn warehouse(
    db: &LocalDb,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    encyclopedia: Option<&crate::encyclopedia::Encyclopedia>,
    open_library: Rc<dyn Fn(EntryRef)>,
) -> View {
    let data = encyclopedia.map(crate::encyclopedia::Encyclopedia::data);
    let db = db.clone();
    view()
        .gap_2()
        .child(browser(db, profile, revision, data, open_library))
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
            return view().child(text("请在角色资料中选择游戏 UID"));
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
                text("数据来源：内置抓包导入")
                    .text_size(px(13.0))
                    .text_color(MUTED_INK),
            );
        match store::list(&db, &uid) {
            Ok(history) if history.is_empty() => heading
                .child(text("暂无背包快照"))
                .child(text(
                    "下一步：在「首页」点击「普通启动」并登录游戏，内置抓包会自动同步武器、圣遗物与材料。",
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
    let history = Rc::new(history);
    let options = history.clone();
    view()
        .gap_2()
        .child((history.len() > 1).then(|| {
            button("背包快照历史", move || {
                history_open.update(|open| *open = !*open);
            })
        }))
        .child(dynamic(move || {
            history_open.get().then(|| {
                view()
                    .gap_2()
                    .children(options.iter().enumerate().map(|(index, header)| {
                        let label = if index == 0 {
                            format!("查看最新背包快照 · 内置抓包导入 · {}", header.captured_at)
                        } else {
                            format!("查看旧快照：{} · 内置抓包导入", header.captured_at)
                        };
                        button(label, move || {
                            selected.set(index);
                            position.update(|(_, page)| *page = 0);
                        })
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
                    move || position.set((category, 0)),
                )
            },
        )))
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
                        &inventory,
                        category,
                        page,
                        position,
                        data.as_deref(),
                        &open_library,
                    ),
                    Err(error) => view().child(text(error)),
                }
            };
            view()
                .gap_3()
                .child(status_strip([
                    ("UID".into(), uid.clone().into()),
                    ("来源".into(), "内置抓包导入".into()),
                    ("采集时间".into(), header.captured_at.clone().into()),
                    (
                        "快照".into(),
                        match (index, header.coverage) {
                            (0, ALL) => "最新完整快照".into(),
                            (0, _) => "最新分类快照".into(),
                            _ => "历史快照".into(),
                        },
                    ),
                ]))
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
            Self::Artifacts => EncyclopediaCategory::Artifacts,
            Self::Materials => EncyclopediaCategory::Materials,
        }
    }
}

fn inventory_rows(
    inventory: &Inventory,
    category: Category,
    page: usize,
    position: Signal<(Category, usize)>,
    data: Option<&Data>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let start = page * PAGE_SIZE;
    let label = category.label();
    let (total, rows): (_, Vec<_>) = match category {
        Category::Weapons => (
            inventory.weapons.len(),
            inventory
                .weapons
                .iter()
                .enumerate()
                .skip(start)
                .take(PAGE_SIZE)
                .map(|(index, weapon)| weapon_row(weapon, index, data, open_library))
                .collect(),
        ),
        Category::Artifacts => (
            inventory.artifacts.len(),
            inventory
                .artifacts
                .iter()
                .enumerate()
                .skip(start)
                .take(PAGE_SIZE)
                .map(|(index, artifact)| artifact_row(artifact, index, data, open_library))
                .collect(),
        ),
        Category::Materials => (
            inventory.materials.len(),
            inventory
                .materials
                .iter()
                .enumerate()
                .skip(start)
                .take(PAGE_SIZE)
                .map(|(index, (key, amount))| material_row(key, *amount, index, data, open_library))
                .collect(),
        ),
    };
    if total == 0 {
        return card_surface().child(
            text(format!("此快照无{label}记录"))
                .text_size(px(14.0))
                .text_color(MUTED_INK),
        );
    }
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
                        "{label} · 共 {total} 项 · 第 {}/{} 页",
                        page + 1,
                        total.div_ceil(PAGE_SIZE)
                    ))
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
                .children(rows.into_iter().map(IntoElement::into_element)),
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
}

fn weapon_row(
    weapon: &Weapon,
    index: usize,
    data: Option<&Data>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let (name, target) = resolved(data, &weapon.key, Category::Weapons);
    let subtitle = format!(
        "等级 {} · 突破 {} · 精炼 {}",
        weapon.level, weapon.ascension, weapon.refinement
    );
    let detail = weapon.location.as_deref().map_or_else(
        || {
            if weapon.lock == Some(true) {
                "未装备 · 已锁定".to_owned()
            } else {
                "未装备".to_owned()
            }
        },
        |owner| format!("装备于 {owner}"),
    );
    item_card(
        name,
        subtitle,
        detail,
        "武器",
        "weapon",
        index,
        target,
        data,
        open_library,
    )
}

fn artifact_row(
    artifact: &Artifact,
    index: usize,
    data: Option<&Data>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> View {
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
    item_card(
        name,
        subtitle,
        detail,
        "圣遗物",
        "artifact",
        index,
        target,
        data,
        open_library,
    )
}

fn material_row(
    key: &str,
    amount: u32,
    index: usize,
    data: Option<&Data>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let (name, target) = resolved(data, key, Category::Materials);
    item_card(
        name,
        format!("数量 {amount}"),
        "背包材料".to_owned(),
        "材料",
        "material",
        index,
        target,
        data,
        open_library,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "one item card keeps its identity, kind, page index, and library target together"
)]
fn item_card(
    title: String,
    subtitle: String,
    detail: String,
    tag: &'static str,
    kind: &str,
    index: usize,
    target: Option<EntryRef>,
    data: Option<&Data>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let symbol = title.chars().next().unwrap_or('·').to_string();
    let mut card = card_surface()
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
                            text(title)
                                .w_full()
                                .min_w(px(0.0))
                                .text_size(px(16.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(INK)
                                .truncate(),
                        )
                        .child(
                            text(subtitle)
                                .w_full()
                                .min_w(px(0.0))
                                .text_size(px(13.0))
                                .text_color(BODY_INK),
                        ),
                ),
        )
        .child(view().flex_row().child(quiet_badge(tag)))
        .child(
            text(detail)
                .w_full()
                .min_w(px(0.0))
                .text_size(px(12.0))
                .text_color(MUTED_INK),
        )
        .child(view().flex_1());
    if let (Some(entry), Some(data)) = (target, data) {
        let open_library = open_library.clone();
        card = card.child(
            secondary_button_style(action_button("查看资料", move || {
                open_library(entry);
            }))
            .test_id(&format!(
                "inventory-{kind}-link-{}-{index}",
                data.entry(entry).slug()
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
        || (key.to_owned(), None),
        |(name, entry)| (name, Some(entry)),
    )
}
