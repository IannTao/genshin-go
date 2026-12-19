use super::{
    CapturedStock, Catalog, Experience, Growth, GrowthContext, Kind, Plan, Progress, Requirements,
    requirements, store, weapon,
};
use crate::encyclopedia::{Data, EntryRef};
use crate::error_text::{
    Notice, danger, local_db, notice_banner, notice_banner_with_id, status_notice,
};
use crate::local_db::LocalDb;
use genshin_go_ui::components::{
    action_button, action_row, button, compact_input, empty_state, property_line_tabular,
    search_input, selectable_button, tone_badge,
};
use genshin_go_ui::pagination::{PageState, PagerLayout, PagerProps, page_status_text, pager};
use genshin_go_ui::tokens::Tone;
use genshin_go_ui::typography::{body_text, card_heading, item_title, meta_text, muted_text};
use nsh_core::prelude::*;
use std::{collections::BTreeMap, rc::Rc, sync::Arc};

#[cfg(test)]
mod tests;

const PAGE_SIZE: usize = 8;
const PROGRESS_FIELDS: [(&str, &str); 5] = [
    ("level", "等级"),
    ("phase", "突破阶段"),
    ("normal", "普通攻击"),
    ("skill", "元素战技"),
    ("burst", "元素爆发"),
];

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
                return empty_state(
                    format!("尚未选择游戏 UID，暂无{subject}养成计划"),
                    format!(
                        "下一步：在上方输入 9 至 10 位游戏 UID 并点击「创建 UID 数据空间」，即可为该 UID 创建{subject}养成计划。"
                    ),
                    None,
                );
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
    catalog: Rc<Catalog>,
    data: Arc<Data>,
    db: LocalDb,
    uid: Rc<str>,
    plans: Signal<BTreeMap<String, Plan>>,
    selected: Signal<Option<usize>>,
    inventory_revision: Signal<u64>,
    open_inventory: Rc<dyn Fn()>,
    open_library: Rc<dyn Fn(EntryRef)>,
}

fn planner(kind: Kind, uid: &str, query: Signal<String>, context: &GrowthContext) -> View {
    let Some(encyclopedia) = context.encyclopedia.as_ref() else {
        return view().child(meta_text("游戏资料包暂不可用，无法读取养成规则"));
    };
    let Ok(data) = encyclopedia.data() else {
        return view().child(meta_text("游戏资料包暂不可用，无法读取成长规划"));
    };
    let loaded = context.db.as_ref().map_err(Clone::clone).and_then(|db| {
        Ok((
            Rc::new(Catalog::from_data(&data, kind)),
            store::load(db, uid, kind)?,
            db.clone(),
        ))
    });
    let (catalog, saved, db) = match loaded {
        Ok(loaded) => loaded,
        Err(error) => return view().child(notice_banner(&danger(error))),
    };
    let planner = Planner {
        kind,
        catalog,
        data,
        db,
        uid: Rc::from(uid),
        plans: signal(saved.plans),
        selected: signal(None),
        inventory_revision: context.inventory_revision,
        open_inventory: context.open_inventory.clone(),
        open_library: context.open_library.clone(),
    };
    let edit = planner.clone();
    view()
        .key(format!("{}-{uid}", kind.field_prefix()))
        .gap_2()
        .child(card_heading(format!("UID {uid} 的{}养成计划", kind.subject())).tabular_nums())
        .child(dynamic(move || {
            edit.selected.get().map(|index| editor(&edit, index))
        }))
        .child(planner.saved_plans())
        .child(planner.item_picker(query))
}

impl Planner {
    fn saved_plans(&self) -> impl IntoElement + use<> {
        let plans = self.plans;
        let selected = self.selected;
        let catalog = self.catalog.clone();
        let kind = self.kind;
        let subject = kind.subject();
        let meta = kind.meta();
        let uid = self.uid.clone();
        let page = PageState::new();
        dynamic(move || {
            plans.with(|plans| {
                let saved = catalog
                    .items
                    .iter()
                    .enumerate()
                    .filter_map(|(index, item)| {
                        let plan = plans.get(&item.key)?;
                        Some((index, plan.current.level, plan.target.level))
                    })
                    .collect::<Vec<_>>();
                if saved.is_empty() {
                    return view().gap_2().child(empty_state(
                        format!("暂无{subject}养成计划"),
                        format!(
                            "UID {uid} 暂无{subject}养成计划。下一步：{}",
                            meta.empty_step
                        ),
                        None,
                    ));
                }
                // One page of plan links at a time keeps a long plan list from
                // mounting every focus stop; turning the page only slices the
                // saved plans instead of rebuilding them (issue #185).
                let window = page.window(saved.len(), PAGE_SIZE);
                let buttons = window
                    .slice(&saved)
                    .iter()
                    .map(|&(index, current_level, target_level)| {
                        let name = &catalog.items[index].name;
                        action_button(
                            format!("查看{name}的计划（等级 {current_level} → {target_level}）"),
                            move || selected.set(Some(index)),
                        )
                        .test_id(&format!(
                            "growth-plan-{}-{}",
                            kind.field_prefix(),
                            catalog.items[index].key
                        ))
                        .into_element()
                    })
                    .collect::<Vec<_>>();
                let mut column = view().gap_2().child(button_row().children(buttons));
                if window.pages > 1 {
                    column = column.child(pager(
                        &PagerProps::new(window)
                            .id_prefix("growth-plan")
                            .status_text(format!(
                                "{} · 共 {} 项",
                                page_status_text(window),
                                saved.len()
                            ))
                            .status_test_id("growth-plan-status")
                            .previous_label("上一页计划")
                            .next_label("下一页计划")
                            .layout(PagerLayout::Inline)
                            .hide_unavailable(),
                        move |target| page.set(target),
                    ));
                }
                column
            })
        })
    }

    fn item_picker(&self, query: Signal<String>) -> View {
        let page = PageState::new();
        let selected = self.selected;
        let catalog = self.catalog.clone();
        let subject = self.kind.subject();
        let kind = self.kind;
        // The keyword filter reruns only when the keyword changes; turning a
        // page only slices the matches instead of rebuilding them.
        let matches = computed({
            let catalog = self.catalog.clone();
            move || {
                let keyword = query.get();
                let keyword = keyword.trim().to_owned();
                Rc::new(
                    catalog
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(_, item)| {
                            item.name.contains(&keyword) || item.key.contains(&keyword)
                        })
                        .map(|(index, _)| index)
                        .collect::<Vec<_>>(),
                )
            }
        });
        view()
            .gap_2()
            .child(
                search_input()
                    .test_id(&format!("{}-search", self.kind.field_prefix()))
                    .label(format!("搜索{subject}名称或 ID"))
                    .placeholder(format!("搜索{subject}名称或 ID"))
                    .value(move || query.get())
                    .on_change(move |value: &str| {
                        page.reset();
                        query.set(value.to_owned());
                    }),
            )
            .child(dynamic(move || {
                let matches = matches.get();
                let window = page.window(matches.len(), PAGE_SIZE);
                let choices = window
                    .slice(&matches)
                    .iter()
                    .map(|&index| {
                        button(format!("规划{}", catalog.items[index].name), move || {
                            selected.set(Some(index));
                        })
                        .into_element()
                    })
                    .collect::<Vec<_>>();
                let clear_search = (!query.get().trim().is_empty()).then(|| {
                    button("清除搜索", move || {
                        page.reset();
                        query.set(String::new());
                    })
                });
                let empty = choices.is_empty().then(|| {
                    empty_state(
                        format!("没有匹配的{subject}"),
                        "可以调整名称或 ID 关键词后重试。",
                        clear_search,
                    )
                });
                let pager_row = (window.pages > 1).then(|| {
                    pager(
                        &PagerProps::new(window)
                            .id_prefix(&format!("{}-picker", kind.field_prefix()))
                            .previous_label(format!("上一页{subject}"))
                            .next_label(format!("下一页{subject}"))
                            .layout(PagerLayout::Inline)
                            .hide_unavailable(),
                        move |target| page.set(target),
                    )
                });
                view()
                    .gap_2()
                    .child(empty)
                    .child(button_row().children(choices))
                    .child(pager_row)
            }))
    }
}

#[derive(Clone, Copy)]
struct Draft {
    kind: Kind,
    current: Signal<[String; 5]>,
    target: Signal<[String; 5]>,
    message: Signal<Option<Notice>>,
}

fn editor(planner: &Planner, index: usize) -> View {
    let item = &planner.catalog.items[index];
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
        message: signal(None),
    };
    let preview = planner.clone();
    let stock_planner = planner.clone();
    let selected = planner.selected;
    let captured = computed({
        let db = planner.db.clone();
        let uid = planner.uid.clone();
        let data = planner.data.clone();
        let revision = planner.inventory_revision;
        move || {
            revision.get();
            CapturedStock::load(&db, &uid, &data).map(|stock| stock.map(Rc::new))
        }
    });
    view()
        .key(item.key.clone())
        .gap_2()
        .child(card_heading(format!("{}的养成计划", item.name)))
        .child(muted_text(match &item.growth {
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
            snapshot_source(&stock_planner, &captured.get())
        }))
        .child(dynamic(move || {
            let item = &preview.catalog.items[index];
            let captured = captured.get();
            let stock = captured.as_ref().ok().and_then(|stock| stock.as_deref());
            match draft
                .plan()
                .and_then(|plan| requirements(&preview.catalog, item, plan))
            {
                Ok(needed) => materials(&preview, &needed, stock, draft),
                Err(error) => view().child(notice_banner(&danger(error))),
            }
        }))
        .child(
            button_row()
                .child(button("保存养成计划", {
                    let planner = planner.clone();
                    move || save(&planner, index, draft)
                }))
                .child(button("关闭计划编辑", move || {
                    selected.set(None);
                })),
        )
        .child(status_notice(draft.message))
}

fn snapshot_source(
    planner: &Planner,
    captured: &Result<Option<Rc<CapturedStock>>, String>,
) -> View {
    let mut column = view()
        .gap_1()
        .child(property_line_tabular("库存来源", "最新材料快照").test_id("growth-stock-source"));
    match captured {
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
            let mut row = view().gap_1().child(
                property_line_tabular("采集时间", captured).test_id("growth-stock-captured-at"),
            );
            if time.as_ref().is_some_and(|time| time.stale) {
                row = row
                    .child(tone_badge("数据已过期", Tone::Warning).test_id("growth-stock-stale"));
            }
            column = column.child(row);
        }
        Ok(None) => {
            let open_inventory = planner.open_inventory.clone();
            column = column
                .child(item_title("当前 UID 暂无可用的材料快照").test_id("growth-stock-empty"))
                .child(
                    meta_text(format!(
                        "UID {} 暂无可用的材料快照。下一步：前往「背包仓库」导入或同步材料。",
                        planner.uid
                    ))
                    .tabular_nums(),
                )
                .child(action_row().child(button("前往背包仓库", move || open_inventory())));
        }
        Err(error) => {
            column = column.child(notice_banner_with_id(
                "growth-stock-error",
                &danger(format!("无法读取材料快照：{}", local_db(error))),
            ));
        }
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

fn save(planner: &Planner, index: usize, draft: Draft) {
    let item = &planner.catalog.items[index];
    let result = (|| {
        let plan = draft.plan()?;
        requirements(&planner.catalog, item, plan)?;
        store::save(&planner.db, &planner.uid, planner.kind, &item.key, plan)?;
        planner.plans.update(|plans| {
            plans.insert(item.key.clone(), plan);
        });
        Ok::<_, String>(())
    })();
    draft.message.set(Some(match result {
        Ok(()) => Notice::success(format!("已保存{}的养成计划", item.name)),
        Err(error) => danger(local_db(&error)),
    }));
}

fn progress_fields(key: &str, state: &str, fields: Signal<[String; 5]>, draft: Draft) -> View {
    button_row().children(draft.kind.progress_fields().iter().enumerate().map(
        |(index, (field_key, label))| {
            let label = format!("{state}{label}");
            view()
                .gap_1()
                .child(item_title(label.clone()))
                .child(
                    compact_input()
                        .test_id(&format!("{}-{key}-{field_key}", draft.kind.field_prefix()))
                        .label(label.clone())
                        .placeholder(label)
                        .w(px(112.0))
                        .value(move || fields.with(|fields| fields[index].clone()))
                        .on_change(move |value: &str| {
                            fields.update(|fields| value.clone_into(&mut fields[index]));
                            draft.message.set(None);
                        }),
                )
                .into_element()
        },
    ))
}

fn materials(
    planner: &Planner,
    needed: &Requirements,
    stock: Option<&CapturedStock>,
    draft: Draft,
) -> View {
    let rows = needed
        .materials
        .iter()
        .map(|(&id, &amount)| {
            let name = planner.catalog.material_name(id).to_owned();
            let available = stock.map_or(0, |stock| stock.quantity(id));
            let shortfall = amount.saturating_sub(available);
            let mut row = view()
                .gap_1()
                .test_id(&format!("growth-material-{id}"))
                .child(
                    body_text(format!(
                        "{name} · 需求 {amount} · 库存 {available} · 缺口 {shortfall}"
                    ))
                    .tabular_nums(),
                );
            if shortfall > 0
                && let Some(target) = planner.data.find_linked(Some(i64::from(id)), &name)
            {
                row = row.child(material_link(planner, id, &name, target));
            }
            row.into_element()
        })
        .collect::<Vec<_>>();
    view()
        .gap_2()
        .child(rows.is_empty().then(|| meta_text("无需养成材料")))
        .child(
            (needed.experience.needed > 0)
                .then(|| experience_fields(planner, needed.experience, stock, draft)),
        )
        .child(button_row().children(rows))
}

fn material_link(planner: &Planner, id: i32, name: &str, target: EntryRef) -> View {
    let open = planner.open_library.clone();
    action_button(format!("查看{name}资料"), move || {
        open(target);
    })
    .test_id(&format!("growth-material-link-{id}"))
    .h(px(32.0))
    .px_2()
    .py_1()
}

fn experience_fields(
    planner: &Planner,
    experience: Experience,
    stock: Option<&CapturedStock>,
    draft: Draft,
) -> View {
    let (label, unit, instruction) = match draft.kind {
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
    let materials = draft.kind.experience_materials();
    let shortfall = experience.shortfall(materials, |id| {
        Ok(stock.map_or(0, |stock| stock.quantity(id)))
    });
    let missing = matches!(&shortfall, Ok(value) if *value > 0);
    view()
        .gap_2()
        .child(property_line_tabular(
            "升级经验",
            format!("{}经验 · 需求 {}", draft.kind.subject(), experience.needed),
        ))
        .child(property_line_tabular(
            "折算估算",
            match shortfall {
                Ok(shortfall) => format!(
                    "{label}折算 · 需求 {} · 缺口 {shortfall}",
                    experience.rounded
                ),
                Err(error) => format!("{label}折算 · {error}"),
            },
        ))
        .child(meta_text(instruction))
        .child(
            button_row().children(materials.iter().map(|&(id, name, exp)| {
                let available = stock.map_or(0, |stock| stock.quantity(id));
                let mut row = view()
                    .gap_1()
                    .test_id(&format!("growth-experience-{id}"))
                    .child(
                        item_title(format!("{name}（每{unit} {exp}） · 库存 {available}"))
                            .tabular_nums(),
                    );
                if missing && let Some(target) = planner.data.find_linked(Some(i64::from(id)), name)
                {
                    row = row.child(action_row().child(material_link(planner, id, name, target)));
                }
                row.into_element()
            })),
        )
}

fn button_row() -> View {
    action_row()
}
