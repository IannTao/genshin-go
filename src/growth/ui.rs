use super::{
    Catalog, Experience, Growth, GrowthContext, ImportedStock, Item, Kind, MaterialCounts, Plan,
    Progress, Requirements, requirements, store, weapon,
};
use crate::launcher::{button, selectable_button};
use nsh_base::theme;
use nsh_core::{element::input, prelude::*};
use std::{collections::BTreeMap, path::PathBuf, rc::Rc};

const PAGE_SIZE: usize = 8;
const PROGRESS_FIELDS: [(&str, &str); 5] = [
    ("level", "等级"),
    ("phase", "突破阶段"),
    ("normal", "普通攻击"),
    ("skill", "元素战技"),
    ("burst", "元素爆发"),
];

/// Adds a planner that reloads when the active UID or its history changes.
pub(super) fn section(context: GrowthContext) -> View {
    let selected_kind = signal(Kind::Character);
    let character_query = signal(String::new());
    let weapon_query = signal(String::new());
    let active_uid = computed(move || context.profile.get().active_uid);
    view()
        .gap_2()
        .child(button_row().children(Kind::ALL.map(|kind| {
            let meta = kind.meta();
            selectable_button(
                meta.tab_test_id,
                format!("{}养成计划", kind.subject()),
                move || selected_kind.get() == kind,
                move || selected_kind.set(kind),
            )
            .into_element()
        })))
        .child(dynamic(move || {
            let kind = selected_kind.get();
            let subject = kind.subject();
            let Some(uid) = active_uid.get() else {
                return view()
                    .gap_2()
                    .child(
                        text(format!("尚未选择游戏 UID，暂无{subject}养成计划"))
                            .font_weight(FontWeight::BOLD),
                    )
                    .child(text(format!(
                        "下一步：在上方输入 9 至 10 位游戏 UID 并点击「创建 UID 数据空间」，即可为该 UID 创建{subject}养成计划。"
                    )));
            };
            context.plan_revision.get();
            let query = match kind {
                Kind::Character => character_query,
                Kind::Weapon => weapon_query,
            };
            planner(kind, &uid, query, &context)
        }))
}

#[derive(Clone, Copy)]
struct KindMeta {
    field_prefix: &'static str,
    tab_test_id: &'static str,
    empty_step: &'static str,
    progress_fields: &'static [(&'static str, &'static str)],
}

impl Kind {
    const ALL: [Self; 2] = [Self::Character, Self::Weapon];

    fn meta(self) -> KindMeta {
        match self {
            Self::Character => KindMeta {
                field_prefix: "growth",
                tab_test_id: "growth-tab-character",
                empty_step: "在下方搜索角色名称或 ID，点击「规划」填写等级、突破与天赋后保存。",
                progress_fields: &PROGRESS_FIELDS,
            },
            Self::Weapon => KindMeta {
                field_prefix: "weapon-growth",
                tab_test_id: "growth-tab-weapon",
                empty_step: "在下方搜索武器名称或 ID，点击「规划」填写等级与突破阶段后保存。",
                progress_fields: &PROGRESS_FIELDS[..2],
            },
        }
    }

    fn field_prefix(self) -> &'static str {
        self.meta().field_prefix
    }

    fn progress_fields(self) -> &'static [(&'static str, &'static str)] {
        self.meta().progress_fields
    }
}

#[derive(Clone)]
struct Planner {
    kind: Kind,
    catalog: &'static Catalog,
    path: Rc<PathBuf>,
    uid: Rc<str>,
    plans: Signal<BTreeMap<String, Plan>>,
    stock: Signal<MaterialCounts>,
    selected: Signal<Option<usize>>,
    inventory_revision: Signal<u64>,
    open_inventory: Rc<dyn Fn()>,
}

fn planner(kind: Kind, uid: &str, query: Signal<String>, context: &GrowthContext) -> View {
    let data = context
        .database
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|path| Ok((Catalog::load(kind)?, store::load(path, uid, kind)?, path)));
    let (catalog, saved, path) = match data {
        Ok(loaded) => loaded,
        Err(error) => return view().child(text(error)),
    };
    let planner = Planner {
        kind,
        catalog,
        path: Rc::new(path.to_owned()),
        uid: Rc::from(uid),
        plans: signal(saved.plans),
        stock: signal(saved.stock),
        selected: signal(None),
        inventory_revision: context.inventory_revision,
        open_inventory: context.open_inventory.clone(),
    };
    let edit = planner.clone();
    view()
        .key(format!("{}-{uid}", kind.field_prefix()))
        .gap_2()
        .child(
            text(format!("UID {uid} 的{}养成计划", kind.subject())).font_weight(FontWeight::BOLD),
        )
        .child(dynamic(move || {
            edit.selected
                .get()
                .map(|index| editor(&edit, &catalog.items[index]))
        }))
        .child(planner.saved_plans())
        .child(planner.item_picker(query))
}

impl Planner {
    fn saved_plans(&self) -> impl IntoElement + use<> {
        let plans = self.plans;
        let selected = self.selected;
        let catalog = self.catalog;
        let subject = self.kind.subject();
        let meta = self.kind.meta();
        let uid = self.uid.clone();
        dynamic(move || {
            plans.with(|plans| {
                let buttons = catalog
                    .items
                    .iter()
                    .enumerate()
                    .filter_map(|(index, item)| {
                        let plan = plans.get(&item.key)?;
                        Some(
                            button(
                                format!(
                                    "查看{}的计划（等级 {} → {}）",
                                    item.name, plan.current.level, plan.target.level
                                ),
                                move || selected.set(Some(index)),
                            )
                            .into_element(),
                        )
                    })
                    .collect::<Vec<_>>();
                view().gap_2().child(if buttons.is_empty() {
                    view()
                        .gap_1()
                        .child(text(format!("暂无{subject}养成计划")))
                        .child(text(format!(
                            "UID {uid} 暂无{subject}养成计划。下一步：{}",
                            meta.empty_step
                        )))
                        .into_element()
                } else {
                    button_row().children(buttons).into_element()
                })
            })
        })
    }

    fn item_picker(&self, query: Signal<String>) -> View {
        let page = signal(0_usize);
        let selected = self.selected;
        let catalog = self.catalog;
        let subject = self.kind.subject();
        view()
            .gap_2()
            .child(
                field(
                    format!("{}-search", self.kind.field_prefix()),
                    format!("搜索{subject}名称或 ID"),
                )
                .value(move || query.get())
                .on_change(move |value: &str| {
                    page.set(0);
                    query.set(value.to_owned());
                }),
            )
            .child(dynamic(move || {
                let query = query.get();
                let query = query.trim();
                let matches = catalog
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| item.name.contains(query) || item.key.contains(query))
                    .collect::<Vec<_>>();
                let page_index = page.get();
                let choices = matches
                    .iter()
                    .skip(page_index * PAGE_SIZE)
                    .take(PAGE_SIZE)
                    .map(|&(index, item)| {
                        button(format!("规划{}", item.name), move || {
                            selected.set(Some(index));
                        })
                        .into_element()
                    })
                    .collect::<Vec<_>>();
                view()
                    .gap_2()
                    .child(
                        choices
                            .is_empty()
                            .then(|| text(format!("没有匹配的{subject}"))),
                    )
                    .child(button_row().children(choices))
                    .child(
                        button_row()
                            .child((page_index > 0).then(|| {
                                button(format!("上一页{subject}"), move || {
                                    page.set(page_index - 1);
                                })
                            }))
                            .child(((page_index + 1) * PAGE_SIZE < matches.len()).then(|| {
                                button(format!("下一页{subject}"), move || {
                                    page.set(page_index + 1);
                                })
                            })),
                    )
            }))
    }
}

#[derive(Clone, Copy)]
struct Draft {
    kind: Kind,
    current: Signal<[String; 5]>,
    target: Signal<[String; 5]>,
    stock_edits: Signal<BTreeMap<i32, String>>,
    uses_imported: Signal<bool>,
    message: Signal<String>,
}

fn editor(planner: &Planner, item: &'static Item) -> View {
    let plan = planner
        .plans
        .with_untracked(|plans| plans.get(&item.key).copied())
        .unwrap_or_else(|| Plan::new(item));
    let display = |state: Progress| {
        let [normal, skill, burst] = state.talents.unwrap_or_default();
        [state.level, state.phase, normal, skill, burst].map(|number| number.to_string())
    };
    let draft = Draft {
        kind: planner.kind,
        current: signal(display(plan.current)),
        target: signal(display(plan.target)),
        stock_edits: signal(BTreeMap::new()),
        uses_imported: signal(false),
        message: signal(String::new()),
    };
    let preview = planner.clone();
    let stock_planner = planner.clone();
    let selected = planner.selected;
    let imported = computed({
        let path = planner.path.clone();
        let uid = planner.uid.clone();
        let revision = planner.inventory_revision;
        move || {
            revision.get();
            ImportedStock::load(&path, &uid).map(|stock| stock.map(Rc::new))
        }
    });
    view()
        .key(item.key.clone())
        .gap_2()
        .child(text(format!("{}的养成计划", item.name)).font_weight(FontWeight::BOLD))
        .child(text(match &item.growth {
            Growth::Character {
                wonderland: true, ..
            } => "达到千星奇域等级 10 后可突破奇偶，各阶段自动提升至对应等级与天赋。".to_owned(),
            Growth::Character { .. } => {
                "突破阶段填已完成的次数（0 至 6）。天赋填基础等级。".to_owned()
            }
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
        }))
        .child(progress_fields("current", "当前", draft.current, draft))
        .child(progress_fields("target", "目标", draft.target, draft))
        .child(dynamic(move || {
            stock_source(&stock_planner, draft, &imported.get())
        }))
        .child(dynamic(move || {
            let stock = if draft.uses_imported.get() {
                let Ok(Some(imported)) = imported.get() else {
                    return view();
                };
                Stock::Imported(imported)
            } else {
                Stock::Manual(preview.stock)
            };
            match draft
                .plan()
                .and_then(|plan| requirements(preview.catalog, item, plan))
            {
                Ok(needed) => materials(preview.catalog, &needed, &stock, draft),
                Err(error) => view().child(text(error)),
            }
        }))
        .child(
            button_row()
                .child(button("保存养成计划", {
                    let planner = planner.clone();
                    move || save(&planner, item, draft)
                }))
                .child(button("关闭计划编辑", move || {
                    selected.set(None);
                })),
        )
        .child(text(move || draft.message.get()))
}

fn stock_source(
    planner: &Planner,
    draft: Draft,
    imported: &Result<Option<Rc<ImportedStock>>, String>,
) -> View {
    let active = draft.uses_imported.get();
    let status = if active {
        "库存来源：导入库存"
    } else {
        "库存来源：手填库存"
    };
    let toggle = (active || matches!(imported, Ok(Some(_)))).then(|| {
        let label = if active {
            "使用手填库存"
        } else {
            "使用导入库存"
        };
        button(label, move || draft.uses_imported.set(!active))
    });
    let mut column = view().gap_1().child(
        button_row()
            .items_center()
            .child(text(status))
            .child(toggle),
    );
    match imported {
        Ok(Some(stock)) if active => {
            column = column.child(text(format!("导入库存采集时间：{}", stock.captured_at)));
        }
        Ok(None) => {
            let open_inventory = planner.open_inventory.clone();
            column = column
                .child(text("当前 UID 暂无可用的背包快照"))
                .child(text(format!(
                    "UID {} 暂无可用的材料背包快照。下一步：前往「背包仓库」导入含材料的 GOOD 快照，或继续使用手填库存。",
                    planner.uid
                )))
                .child(button("前往背包仓库", move || open_inventory()));
        }
        Err(error) => {
            column = column.child(text(format!("无法读取导入库存：{error}")));
        }
        Ok(Some(_)) => {}
    }
    column
}

impl Draft {
    fn plan(self) -> Result<Plan, String> {
        Ok(Plan {
            current: self
                .current
                .with(|fields| parse_progress(self.kind, "当前", fields))?,
            target: self
                .target
                .with(|fields| parse_progress(self.kind, "目标", fields))?,
        })
    }

    fn quantity(self, id: i32, stock: Signal<MaterialCounts>) -> Result<u32, String> {
        self.stock_edits.with(|edits| {
            edits.get(&id).map_or_else(
                || Ok(stock.with(|counts| counts.get(&id).copied().unwrap_or_default())),
                |value| parse_quantity(value),
            )
        })
    }
}

fn parse_progress(kind: Kind, state: &str, fields: &[String; 5]) -> Result<Progress, String> {
    let mut numbers = [0; 5];
    for ((number, value), (_, label)) in numbers.iter_mut().zip(fields).zip(kind.progress_fields())
    {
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

fn parse_quantity(value: &str) -> Result<u32, String> {
    if value.trim().is_empty() {
        return Ok(0);
    }
    value
        .trim()
        .parse()
        .map_err(|_| "库存须为 0 至 4294967295 的整数".into())
}

fn save(planner: &Planner, item: &Item, draft: Draft) {
    let result = (|| {
        let plan = draft.plan()?;
        let needed = requirements(planner.catalog, item, plan)?;
        let uses_imported = draft.uses_imported.get_untracked();
        let stock = if uses_imported {
            MaterialCounts::new()
        } else {
            draft.stock_edits.with_untracked(|edits| {
                edits
                    .iter()
                    .filter(|&(&id, _)| {
                        needed.materials.contains_key(&id)
                            || (needed.experience.needed > 0
                                && draft
                                    .kind
                                    .experience_materials()
                                    .iter()
                                    .any(|&(material, _, _)| material == id))
                    })
                    .map(|(&id, value)| Ok((id, parse_quantity(value)?)))
                    .collect::<Result<MaterialCounts, String>>()
            })?
        };
        store::save(
            &planner.path,
            &planner.uid,
            planner.kind,
            &item.key,
            plan,
            &stock,
        )?;
        planner.plans.update(|plans| {
            plans.insert(item.key.clone(), plan);
        });
        if !uses_imported {
            planner.stock.update(|counts| counts.extend(stock));
            draft.stock_edits.set(BTreeMap::new());
        }
        Ok::<_, String>(())
    })();
    draft.message.set(match result {
        Ok(()) => format!("已保存{}的养成计划", item.name),
        Err(error) => error,
    });
}

fn progress_fields(key: &str, state: &str, fields: Signal<[String; 5]>, draft: Draft) -> View {
    button_row().children(draft.kind.progress_fields().iter().enumerate().map(
        |(index, (field_key, label))| {
            let label = format!("{state}{label}");
            view()
                .gap_1()
                .child(text(label.clone()))
                .child(
                    field(
                        format!("{}-{key}-{field_key}", draft.kind.field_prefix()),
                        label,
                    )
                    .w(px(110.0))
                    .value(move || fields.with(|fields| fields[index].clone()))
                    .on_change(move |value: &str| {
                        fields.update(|fields| value.clone_into(&mut fields[index]));
                        draft.message.set(String::new());
                    }),
                )
                .into_element()
        },
    ))
}

#[derive(Clone)]
enum Stock {
    Manual(Signal<MaterialCounts>),
    Imported(Rc<ImportedStock>),
}

impl Stock {
    fn quantity(&self, id: i32, draft: Draft) -> Result<u32, String> {
        match self {
            Self::Manual(stock) => draft.quantity(id, *stock),
            Self::Imported(stock) => Ok(stock.quantity(id)),
        }
    }

    fn field(&self, id: i32, name: &str, draft: Draft) -> Option<Input> {
        match self {
            Self::Manual(stock) => Some(stock_field(id, name, *stock, draft)),
            Self::Imported(_) => None,
        }
    }
}

fn materials(catalog: &Catalog, needed: &Requirements, stock: &Stock, draft: Draft) -> View {
    let rows = needed
        .materials
        .iter()
        .map(|(&id, &amount)| {
            let name = catalog.material_name(id).to_owned();
            view()
                .gap_1()
                .child(text({
                    let name = name.clone();
                    let stock = stock.clone();
                    move || match stock.quantity(id, draft) {
                        Ok(available) => {
                            let shortfall = amount.saturating_sub(available);
                            match stock {
                                Stock::Manual(_) => format!("{name} · 需求 {amount} · 缺口 {shortfall}"),
                                Stock::Imported(_) => format!("{name} · 需求 {amount} · 导入库存 {available} · 缺口 {shortfall}"),
                            }
                        }
                        Err(error) => format!("{name} · {error}"),
                    }
                }))
                .child(stock.field(id, &name, draft))
                .into_element()
        })
        .collect::<Vec<_>>();
    view()
        .gap_2()
        .child(rows.is_empty().then(|| text("无需养成材料")))
        .child(
            (needed.experience.needed > 0)
                .then(|| experience_fields(needed.experience, stock, draft)),
        )
        .child(button_row().children(rows))
}

fn experience_fields(experience: Experience, stock: &Stock, draft: Draft) -> View {
    let (label, unit, instruction) = match draft.kind {
        Kind::Character => (
            "经验书",
            "本",
            "跨突破时按各段向上取整到 1000 经验。升级摩拉按折算量估算，实际用量受已有经验和用书方式影响。".to_owned(),
        ),
        Kind::Weapon => (
            "强化矿",
            "个",
            format!("跨突破时按各段向上取整到 {} 经验。强化摩拉按折算量估算，实际用量受已有经验和用矿方式影响。", weapon::ORE_EXP_UNIT),
        ),
    };
    let materials = draft.kind.experience_materials();
    view()
        .gap_2()
        .child(text(format!(
            "{}经验 · 需求 {}",
            draft.kind.subject(),
            experience.needed
        )))
        .child(text({
            let stock = stock.clone();
            move || match experience.shortfall(materials, |id| stock.quantity(id, draft)) {
                Ok(shortfall) => format!(
                    "{label}折算 · 需求 {} · 缺口 {shortfall}",
                    experience.rounded
                ),
                Err(error) => format!("{label}折算 · {error}"),
            }
        }))
        .child(text(instruction))
        .child(
            button_row().children(materials.iter().map(|&(id, name, exp)| {
                let imported = match stock {
                    Stock::Manual(_) => None,
                    Stock::Imported(stock) => {
                        Some(text(format!("导入库存 {}", stock.quantity(id))))
                    }
                };
                view()
                    .gap_1()
                    .child(text(format!("{name}（每{unit} {exp}）")))
                    .child(stock.field(id, name, draft))
                    .child(imported)
                    .into_element()
            })),
        )
}

fn stock_field(id: i32, name: &str, stock: Signal<MaterialCounts>, draft: Draft) -> Input {
    field(
        format!("{}-stock-{id}", draft.kind.field_prefix()),
        format!("{name}手填库存"),
    )
    .w(px(140.0))
    .placeholder("手填库存（默认 0）")
    .value(move || {
        draft
            .stock_edits
            .with(|edits| edits.get(&id).cloned())
            .unwrap_or_else(|| {
                stock.with(|counts| {
                    counts
                        .get(&id)
                        .filter(|&&count| count > 0)
                        .map_or_else(String::new, u32::to_string)
                })
            })
    })
    .on_change(move |value: &str| {
        draft.stock_edits.update(|edits| {
            edits.insert(id, value.to_owned());
        });
        draft.message.set(String::new());
    })
}

fn field(id: impl Into<String>, label: impl Into<String>) -> Input {
    let label = label.into();
    input()
        .test_id(&id.into())
        .label(label.clone())
        .placeholder(label)
        .h_10()
        .px_3()
        .bg(move || theme().secondary)
}

fn button_row() -> View {
    view().flex_row().flex_wrap().gap_2()
}
