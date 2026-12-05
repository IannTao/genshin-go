use super::{
    ALL, ARTIFACTS, MATERIALS, WEAPONS,
    archive::{Artifact, Inventory, Weapon},
    store::{self, Header},
};
use crate::{
    encyclopedia::{Category as EncyclopediaCategory, Data, EntryRef},
    launcher::{MUTED_INK, action_button, button},
    local_db::LocalDb,
    profile::Profile,
};
use nsh_base::theme;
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
            .child(text(format!("UID {uid} 的背包仓库")).font_weight(FontWeight::BOLD))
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
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .children(Category::ALL.into_iter().map(|category| {
                    button(category.label(), move || position.set((category, 0))).into_element()
                })),
        )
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
                .gap_2()
                .child(text(match (index, header.coverage) {
                    (0, ALL) => "最新完整快照",
                    (0, _) => "最新分类快照",
                    _ => "正在查看旧快照",
                }))
                .child(text(format!("采集时间：{}", header.captured_at)))
                .child(text("来源：内置抓包导入"))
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
        return view().child(text(format!("此快照无{label}记录")));
    }
    view()
        .gap_2()
        .child(text(format!(
            "{label} · 共 {total} 项 · 第 {}/{} 页",
            page + 1,
            total.div_ceil(PAGE_SIZE)
        )))
        .children(rows.into_iter().map(IntoElement::into_element))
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
    let label = format!(
        "{name} · 等级 {} · 突破 {} · 精炼 {}{}",
        weapon.level,
        weapon.ascension,
        weapon.refinement,
        equipment_status(weapon.location.as_deref(), weapon.lock),
    );
    item_row(label, "weapon", index, target, data, open_library)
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
    let mut label = format!(
        "{name} · {} · {} 星 · +{} · 主词条 {}{}",
        slot_label(&artifact.slot_key),
        artifact.rarity,
        artifact.level,
        stat_label(&artifact.main_stat_key),
        equipment_status(artifact.location.as_deref(), artifact.lock),
    );
    if !stats.is_empty() {
        label.push_str(" · 副词条 ");
        label.push_str(&stats);
    }
    item_row(label, "artifact", index, target, data, open_library)
}

fn material_row(
    key: &str,
    amount: u32,
    index: usize,
    data: Option<&Data>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let (name, target) = resolved(data, key, Category::Materials);
    let label = format!("{name} · 数量 {amount}");
    item_row(label, "material", index, target, data, open_library)
}

fn item_row(
    label: String,
    kind: &str,
    index: usize,
    target: Option<EntryRef>,
    data: Option<&Data>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let mut row = view().gap_1().child(text(label).w_full().min_w(px(0.0)));
    if let (Some(entry), Some(data)) = (target, data) {
        let open_library = open_library.clone();
        row = row.child(
            action_button(format!("查看{}资料", data.name(entry)), move || {
                open_library(entry);
            })
            .test_id(&format!(
                "inventory-{kind}-link-{}-{index}",
                data.entry(entry).slug()
            ))
            .h(px(30.0))
            .px_2()
            .py_1()
            .bg(move || theme().secondary),
        );
    } else {
        row = row.child(
            text("暂无对应资料")
                .text_size(px(12.0))
                .text_color(MUTED_INK),
        );
    }
    row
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

fn slot_label(slot: &str) -> &str {
    match slot {
        "flower" => "生之花",
        "plume" => "死之羽",
        "sands" => "时之沙",
        "goblet" => "空之杯",
        "circlet" => "理之冠",
        other => other,
    }
}

fn stat_label(key: &str) -> &str {
    match key {
        "hp" => "生命值",
        "hp_" => "生命值百分比",
        "atk" => "攻击力",
        "atk_" => "攻击力百分比",
        "def" => "防御力",
        "def_" => "防御力百分比",
        "eleMas" => "元素精通",
        "enerRech_" => "元素充能效率",
        "critRate_" => "暴击率",
        "critDMG_" => "暴击伤害",
        "heal_" => "治疗加成",
        "pyro_dmg_" => "火元素伤害加成",
        "electro_dmg_" => "雷元素伤害加成",
        "cryo_dmg_" => "冰元素伤害加成",
        "hydro_dmg_" => "水元素伤害加成",
        "anemo_dmg_" => "风元素伤害加成",
        "geo_dmg_" => "岩元素伤害加成",
        "dendro_dmg_" => "草元素伤害加成",
        "physical_dmg_" => "物理伤害加成",
        other => other,
    }
}

fn equipment_status(location: Option<&str>, locked: Option<bool>) -> String {
    let mut status = String::new();
    if let Some(owner) = location.filter(|owner| !owner.is_empty()) {
        status.push_str(" · 装备于 ");
        status.push_str(owner);
    }
    if locked == Some(true) {
        status.push_str(" · 已锁定");
    }
    status
}
