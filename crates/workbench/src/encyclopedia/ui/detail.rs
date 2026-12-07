//! Player-facing detail pages with live stat calculation and a return stack.
//!
//! Every cross-reference keeps the source page on the stack, so opening a
//! material from a character and then a domain from that material still walks
//! back through the same pages in reverse order.

use super::super::trim_float;
use super::{
    ACCENT, BORDER, CARD, Category, Data, Entry, EntryRef, INK, ImageCache, MUTED_INK,
    NAV_ACTIVE_BG, NAV_ACTIVE_INK, Rc, action_button, blurb, display_name, entry_facts, image_slot,
    player_blurb, px, rarity_badge, readable, text, view,
};
use crate::launcher::CONTROL;
use nsh_core::prelude::*;
use serde_json::Value;

const LEVELS: [u8; 8] = [1, 20, 40, 50, 60, 70, 80, 90];

const CHARACTER_COSTS: [(&str, &str); 6] = [
    ("ascend1", "1 阶突破"),
    ("ascend2", "2 阶突破"),
    ("ascend3", "3 阶突破"),
    ("ascend4", "4 阶突破"),
    ("ascend5", "5 阶突破"),
    ("ascend6", "6 阶突破"),
];

const TALENT_COSTS: [(&str, &str); 9] = [
    ("lvl2", "天赋 2 级"),
    ("lvl3", "天赋 3 级"),
    ("lvl4", "天赋 4 级"),
    ("lvl5", "天赋 5 级"),
    ("lvl6", "天赋 6 级"),
    ("lvl7", "天赋 7 级"),
    ("lvl8", "天赋 8 级"),
    ("lvl9", "天赋 9 级"),
    ("lvl10", "天赋 10 级"),
];

const ARTIFACT_PIECES: [(&str, &str); 5] = [
    ("flower", "生之花"),
    ("plume", "死之羽"),
    ("sands", "时之沙"),
    ("goblet", "空之杯"),
    ("circlet", "理之冠"),
];

const ENEMY_TYPES: [(&str, &str); 3] = [("COMMON", "普通"), ("ELITE", "精英"), ("BOSS", "首领")];

/// One open detail page and its live calculation state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Detail {
    pub(super) entry: EntryRef,
    pub(super) level: u8,
    pub(super) phase: u8,
    pub(super) rank: u8,
    pub(super) talent_level: u8,
}

impl Detail {
    pub(super) const fn new(entry: EntryRef) -> Self {
        Self {
            entry,
            level: 1,
            phase: 0,
            rank: 1,
            talent_level: 1,
        }
    }
}

/// The shared data, image cache, route and link callback used by every detail page.
struct DetailContext<'a> {
    data: &'a Data,
    images: Option<&'a ImageCache>,
    route: Signal<Vec<Detail>>,
    open: &'a Rc<dyn Fn(EntryRef)>,
    columns: u16,
}

/// Everything the detail page needs to render one route.
#[derive(Clone, Copy)]
pub(super) struct PageRequest<'a> {
    pub(super) data: &'a Data,
    pub(super) images: Option<&'a ImageCache>,
    pub(super) stack: &'a [Detail],
    pub(super) route: Signal<Vec<Detail>>,
    pub(super) open: &'a Rc<dyn Fn(EntryRef)>,
    pub(super) back: &'a Rc<dyn Fn()>,
    pub(super) origin: Option<crate::launcher::Page>,
    pub(super) columns: u16,
}

impl DetailContext<'_> {
    fn entry(&self, reference: EntryRef) -> &Entry {
        self.data.entry(reference)
    }

    fn slug(&self, reference: EntryRef) -> &str {
        self.entry(reference).slug()
    }

    fn name(&self, reference: EntryRef) -> &str {
        self.data.name(reference)
    }
}

/// Renders the top detail page together with its breadcrumb and back control.
pub(super) fn page(request: PageRequest<'_>) -> View {
    let PageRequest {
        data,
        images,
        stack,
        route,
        open,
        back,
        origin,
        columns,
    } = request;
    let Some(top) = stack.last().copied() else {
        return view().test_id("encyclopedia-detail-empty");
    };
    let entry = top.entry;
    let item = data.entry(entry);
    let context = DetailContext {
        data,
        images,
        route,
        open,
        columns,
    };
    let body = match entry.category() {
        Category::Characters => character(&context, top),
        Category::Weapons => weapon(&context, top),
        Category::Materials => material(&context, top),
        Category::Artifacts => artifact(&context, top),
        Category::Domains => domain(&context, top),
        Category::Enemies => enemy(&context, top),
        Category::Foods => food(&context, top),
        Category::Crafts => craft(&context, top),
        Category::Achievements => achievement(&context, top),
        Category::AchievementGroups => achievement_group(&context, top),
        Category::Talents => related(&context, top, Some(talents(&context, top))),
        Category::Constellations => related(&context, top, Some(constellations(&context, top))),
    };
    view()
        .test_id(&format!(
            "encyclopedia-detail-{}-{}",
            entry.category().key(),
            item.slug()
        ))
        .gap_3()
        .child(back_bar(data, stack, back, origin))
        .child(body)
}

fn back_bar(
    data: &Data,
    stack: &[Detail],
    back: &Rc<dyn Fn()>,
    origin: Option<crate::launcher::Page>,
) -> View {
    let trail = stack
        .iter()
        .map(|detail| {
            format!(
                "{} {}",
                detail.entry.category().label(),
                data.name(detail.entry)
            )
        })
        .collect::<Vec<_>>()
        .join(" → ");
    let label = if stack.len() > 1 {
        "返回上一级".to_owned()
    } else if let Some(origin) = origin {
        format!("返回{}", origin.label())
    } else {
        "返回资料库列表".to_owned()
    };
    let trail = format!(
        "{} → {trail}",
        origin.map_or("资料库列表", |page| page.label())
    );
    let back = back.clone();
    view()
        .test_id("encyclopedia-detail-bar")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            action_button(label, move || back())
                .test_id("encyclopedia-detail-back")
                .h(px(32.0))
                .px_3()
                .py_1()
                .bg(CARD)
                .text_color(INK)
                .border_1()
                .border_color(BORDER),
        )
        .child(
            text(trail)
                .test_id("encyclopedia-detail-trail")
                .text_size(px(12.0))
                .text_color(MUTED_INK)
                .min_w(px(0.0)),
        )
}

fn archive_card(context: &DetailContext, entry: EntryRef) -> View {
    let item = context.entry(entry);
    let mut info = view().flex_1().min_w(px(0.0)).gap_1().child(
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                text(display_name(item))
                    .text_size(px(20.0))
                    .font_weight(FontWeight::BOLD)
                    .min_w(px(0.0)),
            )
            .child(rarity_badge(item)),
    );
    let facts = entry_facts(context.data, entry);
    if !facts.is_empty() {
        info = info.child(text(facts).text_size(px(12.0)).text_color(MUTED_INK));
    }
    let blurb = player_blurb(&blurb(context.data, entry));
    if !blurb.is_empty() {
        info = info.child(text(blurb).text_size(px(13.0)).text_color(INK));
    }
    section_card("encyclopedia-detail-archive", "档案").child(
        view()
            .flex_row()
            .items_start()
            .gap_3()
            .child(image_slot(context.images, item, entry.category(), 72.0))
            .child(info),
    )
}

fn split_columns(left: View, right: View, columns: u16) -> View {
    view()
        .test_id("encyclopedia-detail-columns")
        .grid()
        .grid_cols(columns)
        .gap_3()
        .child(
            view()
                .test_id("encyclopedia-detail-left")
                .w_full()
                .min_w(px(0.0))
                .gap_3()
                .child(left),
        )
        .child(
            view()
                .test_id("encyclopedia-detail-right")
                .w_full()
                .min_w(px(0.0))
                .gap_3()
                .child(right),
        )
}

fn section_card(test_id: &str, title: &str) -> View {
    view()
        .test_id(test_id)
        .gap_2()
        .p_3()
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .child(
            text(title.to_owned())
                .font_weight(FontWeight::BOLD)
                .text_color(ACCENT),
        )
}

fn stat_row(label: &str, value: String, test_id: &str) -> View {
    view()
        .flex_row()
        .justify_between()
        .gap_2()
        .py_1()
        .child(
            text(label.to_owned())
                .text_size(px(12.0))
                .text_color(MUTED_INK)
                .min_w(px(0.0)),
        )
        .child(
            text(value)
                .test_id(test_id)
                .font_weight(FontWeight::BOLD)
                .text_size(px(13.0)),
        )
}

fn value_text(value: f64, percent: bool) -> String {
    if percent {
        format!("{:.1}%", value * 100.0)
    } else {
        format!("{value:.1}")
    }
}

fn chip(label: String, test_id: &str, selected: bool, action: impl Fn() + 'static) -> View {
    action_button(label, action)
        .test_id(test_id)
        .h(px(26.0))
        .px_2()
        .py_1()
        .rounded(px(6.0))
        .border_1()
        .border_color(BORDER)
        .bg(if selected { NAV_ACTIVE_BG } else { CARD })
        .text_color(if selected { NAV_ACTIVE_INK } else { MUTED_INK })
}

fn update_top(route: Signal<Vec<Detail>>, entry: EntryRef, update: impl FnOnce(&mut Detail)) {
    route.update(|stack| {
        if let Some(top) = stack.last_mut()
            && top.entry == entry
        {
            update(top);
        }
    });
}

fn phase_bounds(caps: &[u8], phase: u8) -> (u8, u8) {
    let index = usize::from(phase).min(caps.len().saturating_sub(1));
    let maximum = caps.get(index).copied().unwrap_or(90);
    let minimum = index
        .checked_sub(1)
        .and_then(|previous| caps.get(previous).copied())
        .unwrap_or(1);
    (minimum, maximum)
}

fn level_selector(
    context: &DetailContext,
    entry: EntryRef,
    caps: &Rc<Vec<u8>>,
    top: Detail,
) -> View {
    let mut selector = view()
        .test_id("encyclopedia-level-controls")
        .gap_2()
        .child(
            text(format!("等级 {} · 突破 {} 阶", top.level, top.phase))
                .test_id("encyclopedia-stats-status")
                .font_weight(FontWeight::BOLD),
        )
        .child(
            view()
                .test_id("encyclopedia-level-options")
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(step_chip(
                    context,
                    entry,
                    caps,
                    -1,
                    "−1 级",
                    "encyclopedia-level-prev",
                ))
                .children(LEVELS.map(|level| level_chip(context, entry, caps, top.level, level)))
                .child(step_chip(
                    context,
                    entry,
                    caps,
                    1,
                    "+1 级",
                    "encyclopedia-level-next",
                )),
        );
    selector = selector.child(
        view()
            .test_id("encyclopedia-phase-options")
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .children((0..caps.len()).map(|phase| {
                phase_chip(
                    context,
                    entry,
                    caps,
                    top.phase,
                    u8::try_from(phase).unwrap_or_default(),
                )
            })),
    );
    selector
}

fn select_level(route: Signal<Vec<Detail>>, caps: &[u8], entry: EntryRef, level: u8) {
    let phase = caps
        .iter()
        .position(|cap| *cap >= level)
        .unwrap_or_else(|| caps.len().saturating_sub(1));
    update_top(route, entry, |top| {
        top.level = level;
        top.phase = u8::try_from(phase).unwrap_or_default();
    });
}

fn select_phase(route: Signal<Vec<Detail>>, caps: &[u8], entry: EntryRef, phase: u8) {
    let (minimum, maximum) = phase_bounds(caps, phase);
    update_top(route, entry, |top| {
        top.phase = phase;
        top.level = top.level.clamp(minimum, maximum);
    });
}

fn step_level(route: Signal<Vec<Detail>>, caps: &[u8], entry: EntryRef, delta: i16) {
    update_top(route, entry, |top| {
        let (minimum, maximum) = phase_bounds(caps, top.phase);
        let next = i16::from(top.level).saturating_add(delta);
        top.level =
            u8::try_from(next.clamp(i16::from(minimum), i16::from(maximum))).unwrap_or(top.level);
    });
}

fn level_chip(
    context: &DetailContext,
    entry: EntryRef,
    caps: &Rc<Vec<u8>>,
    current: u8,
    level: u8,
) -> View {
    let caps = caps.clone();
    let route = context.route;
    chip(
        format!("{level}"),
        &format!("encyclopedia-level-{level}"),
        current == level,
        move || select_level(route, &caps, entry, level),
    )
}

fn phase_chip(
    context: &DetailContext,
    entry: EntryRef,
    caps: &Rc<Vec<u8>>,
    current: u8,
    phase: u8,
) -> View {
    let caps = caps.clone();
    let route = context.route;
    chip(
        format!("{phase} 阶"),
        &format!("encyclopedia-phase-{phase}"),
        current == phase,
        move || select_phase(route, &caps, entry, phase),
    )
}

fn step_chip(
    context: &DetailContext,
    entry: EntryRef,
    caps: &Rc<Vec<u8>>,
    delta: i16,
    label: &str,
    test_id: &str,
) -> View {
    let caps = caps.clone();
    let route = context.route;
    chip(label.to_owned(), test_id, false, move || {
        step_level(route, &caps, entry, delta);
    })
}

fn character(context: &DetailContext, top: Detail) -> View {
    let item = context.entry(top.entry);
    let slug = item.slug();
    let mut body = view().gap_3().child(archive_card(context, top.entry));
    match context.data.character_level_caps(slug) {
        Ok(caps) => {
            let caps = Rc::new(caps);
            body = body.child(
                section_card("encyclopedia-detail-stats", "属性试算")
                    .child(level_selector(context, top.entry, &caps, top))
                    .child(character_stats(context, slug, top)),
            );
        }
        Err(error) => body = body.child(error_card(error)),
    }
    let talent_item = context
        .data
        .by_slug(Category::Talents, slug)
        .map_or(item, |entry| context.entry(entry));
    let materials = view()
        .gap_3()
        .child(cost_section(
            context,
            item,
            "突破材料",
            "encyclopedia-detail-ascension-materials",
            &CHARACTER_COSTS,
        ))
        .child(cost_section(
            context,
            talent_item,
            "天赋材料",
            "encyclopedia-detail-talent-materials",
            &TALENT_COSTS,
        ));
    body = body
        .child(split_columns(
            talents(context, top),
            materials,
            context.columns,
        ))
        .child(constellations(context, top));
    body
}

fn character_stats(context: &DetailContext, slug: &str, top: Detail) -> View {
    match context.data.character_stats(slug, top.level, top.phase) {
        Ok(stats) => {
            let specialized = stats.specialized.map_or_else(
                || "—".to_owned(),
                |specialized| {
                    format!(
                        "{} {}",
                        specialized.label,
                        value_text(specialized.value, specialized.percent)
                    )
                },
            );
            view()
                .gap_1()
                .child(stat_row(
                    "生命值",
                    format!("{:.1}", stats.hp),
                    "encyclopedia-stat-hp",
                ))
                .child(stat_row(
                    "攻击力",
                    format!("{:.1}", stats.attack),
                    "encyclopedia-stat-attack",
                ))
                .child(stat_row(
                    "防御力",
                    format!("{:.1}", stats.defense),
                    "encyclopedia-stat-defense",
                ))
                .child(stat_row(
                    "暴击率",
                    value_text(stats.crit_rate, true),
                    "encyclopedia-stat-crit-rate",
                ))
                .child(stat_row(
                    "暴击伤害",
                    value_text(stats.crit_damage, true),
                    "encyclopedia-stat-crit-damage",
                ))
                .child(stat_row(
                    "突破加成",
                    specialized,
                    "encyclopedia-stat-specialized",
                ))
        }
        Err(error) => error_card(error),
    }
}

fn talents(context: &DetailContext, top: Detail) -> View {
    let mut card = section_card("encyclopedia-detail-talents", "天赋与倍率");
    let Some(talents) = context
        .data
        .by_slug(Category::Talents, context.slug(top.entry))
        .map(|entry| context.entry(entry))
    else {
        return card.child(text("暂无天赋资料").text_color(MUTED_INK));
    };
    card = card.child(talent_level_selector(context, top));
    for talent in [
        super::super::Talent::NormalAttack,
        super::super::Talent::ElementalSkill,
        super::super::Talent::ElementalBurst,
    ] {
        let Some(value) = talents.detail(talent.key()) else {
            continue;
        };
        let name = value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(talent.label());
        let description = value
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let mut block = view()
            .gap_1()
            .p_2()
            .rounded(px(6.0))
            .bg(CARD)
            .child(text(name.to_owned()).font_weight(FontWeight::BOLD))
            .child(
                text(player_blurb(description))
                    .text_size(px(12.0))
                    .text_color(MUTED_INK),
            );
        match context
            .data
            .talent_rows(context.slug(top.entry), talent, top.talent_level)
        {
            Ok(rows) => {
                block = block.children(rows.iter().map(talent_row));
            }
            Err(error) => {
                block = block.child(text(error).text_size(px(12.0)).text_color(MUTED_INK));
            }
        }
        card = card.child(block);
    }
    for key in ["passive1", "passive2", "passive3", "passive4"] {
        let Some(value) = talents.detail(key) else {
            continue;
        };
        let name = value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("固有天赋");
        let description = value
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        card = card.child(
            view()
                .gap_1()
                .p_2()
                .rounded(px(6.0))
                .bg(CARD)
                .child(text(format!("固有天赋 · {name}")).font_weight(FontWeight::BOLD))
                .child(
                    text(player_blurb(description))
                        .text_size(px(12.0))
                        .text_color(MUTED_INK),
                ),
        );
    }
    card
}

fn talent_level_selector(context: &DetailContext, top: Detail) -> View {
    let route = context.route;
    view()
        .test_id("encyclopedia-talent-levels")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(text("天赋等级").text_size(px(12.0)).text_color(MUTED_INK))
        .children((1..=15_u8).map(|level| {
            chip(
                format!("{level}"),
                &format!("encyclopedia-talent-level-{level}"),
                top.talent_level == level,
                move || {
                    update_top(route, top.entry, |current| {
                        current.talent_level = level;
                    });
                },
            )
        }))
}

fn talent_row(row: &super::super::TalentRow) -> View {
    view()
        .flex_row()
        .justify_between()
        .gap_2()
        .child(
            text(row.label.clone())
                .text_size(px(12.0))
                .text_color(MUTED_INK)
                .min_w(px(0.0)),
        )
        .child(text(row.value.clone()).text_size(px(12.0)))
}

fn constellations(context: &DetailContext, top: Detail) -> View {
    let mut card = section_card("encyclopedia-detail-constellations", "命座");
    let Some(constellations) = context
        .data
        .by_slug(Category::Constellations, context.slug(top.entry))
        .map(|entry| context.entry(entry))
    else {
        return card.child(text("暂无命座资料").text_color(MUTED_INK));
    };
    for (index, key) in ["c1", "c2", "c3", "c4", "c5", "c6"].iter().enumerate() {
        let Some(value) = constellations.detail(key) else {
            continue;
        };
        let name = value.get("name").and_then(Value::as_str).unwrap_or("命座");
        let description = value
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        card = card.child(
            view()
                .gap_1()
                .p_2()
                .rounded(px(6.0))
                .bg(CARD)
                .child(text(format!("{} 命 · {name}", index + 1)).font_weight(FontWeight::BOLD))
                .child(
                    text(player_blurb(description))
                        .text_size(px(12.0))
                        .text_color(MUTED_INK),
                ),
        );
    }
    card
}

fn weapon(context: &DetailContext, top: Detail) -> View {
    let item = context.entry(top.entry);
    let slug = item.slug();
    let mut body = view().gap_3().child(archive_card(context, top.entry));
    match context.data.weapon_level_caps(slug) {
        Ok(caps) => {
            let caps = Rc::new(caps);
            body = body.child(
                section_card("encyclopedia-detail-stats", "属性试算")
                    .child(level_selector(context, top.entry, &caps, top))
                    .child(weapon_stats(context, slug, top)),
            );
        }
        Err(error) => body = body.child(error_card(error)),
    }
    let materials = cost_section(
        context,
        item,
        "突破材料",
        "encyclopedia-detail-materials",
        &CHARACTER_COSTS,
    );
    body = body.child(split_columns(
        refinement(context, top),
        materials,
        context.columns,
    ));
    body
}

fn weapon_stats(context: &DetailContext, slug: &str, top: Detail) -> View {
    match context.data.weapon_stats(slug, top.level, top.phase) {
        Ok(stats) => {
            let specialized = stats.specialized.map_or_else(
                || "—".to_owned(),
                |specialized| {
                    format!(
                        "{} {}",
                        specialized.label,
                        value_text(specialized.value, specialized.percent)
                    )
                },
            );
            view()
                .gap_1()
                .child(stat_row(
                    "基础攻击力",
                    format!("{:.1}", stats.attack),
                    "encyclopedia-weapon-attack",
                ))
                .child(stat_row(
                    "副属性",
                    specialized,
                    "encyclopedia-weapon-specialized",
                ))
        }
        Err(error) => error_card(error),
    }
}

fn refinement(context: &DetailContext, top: Detail) -> View {
    let route = context.route;
    let mut card = section_card("encyclopedia-detail-refinement", "精炼效果");
    card = card.child(
        view()
            .test_id("encyclopedia-refinement-levels")
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(text("精炼阶数").text_size(px(12.0)).text_color(MUTED_INK))
            .children((1..=5_u8).map(|rank| {
                chip(
                    format!("{rank} 阶"),
                    &format!("encyclopedia-refinement-{rank}"),
                    top.rank == rank,
                    move || {
                        update_top(route, top.entry, |current| {
                            current.rank = rank;
                        });
                    },
                )
            })),
    );
    match context
        .data
        .weapon_refinement(context.slug(top.entry), top.rank)
    {
        Ok(refinement) => {
            let mut block = card.child(
                text(refinement.description)
                    .test_id("encyclopedia-refinement-description")
                    .text_size(px(13.0))
                    .text_color(INK),
            );
            if !refinement.values.is_empty() {
                block = block.child(
                    text(format!("数值：{}", refinement.values.join(" · ")))
                        .test_id("encyclopedia-refinement-values")
                        .text_size(px(12.0))
                        .text_color(MUTED_INK),
                );
            }
            block
        }
        Err(error) => card.child(text(error).text_color(MUTED_INK)),
    }
}

fn material(context: &DetailContext, top: Detail) -> View {
    let item = context.entry(top.entry);
    let left = view()
        .gap_3()
        .child(sources(item))
        .child(material_domain(context, item));
    let right = view()
        .gap_3()
        .child(recipe(context, item))
        .child(material_users_card(context, top.entry));
    view()
        .gap_3()
        .child(archive_card(context, top.entry))
        .child(split_columns(left, right, context.columns))
}

fn sources(item: &Entry) -> View {
    let values = item
        .detail("sources")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|value| readable(value) && !value.contains('{') && !value.contains("占位"))
                .map(str::to_owned)
                .collect()
        });
    let mut card = section_card("encyclopedia-detail-sources", "获取来源");
    if values.is_empty() {
        card = card.child(text("暂无来源资料").text_color(MUTED_INK));
    }
    card.children(
        values
            .iter()
            .map(|value| text(format!("· {value}")).text_size(px(12.0))),
    )
}

fn material_domain(context: &DetailContext, item: &Entry) -> View {
    let name = item
        .detail_text("dropDomainName")
        .filter(|value| readable(value));
    let days = days_of_week(item);
    let Some(name) = name else {
        return section_card("encyclopedia-detail-domain", "对应秘境")
            .child(text("该材料不来自秘境掉落。").text_color(MUTED_INK));
    };
    let target = item
        .detail("dropDomainId")
        .and_then(Value::as_i64)
        .and_then(|id| context.data.by_internal_id(Category::Domains, id))
        .or_else(|| context.data.find_name(Category::Domains, name));
    let mut card = section_card("encyclopedia-detail-domain", "对应秘境");
    card = card.child(match target {
        Some(target) => link_chip(
            context,
            context.name(target).to_owned(),
            &format!("encyclopedia-link-domains-{}", context.slug(target)),
            target,
        ),
        None => view().child(text(name.to_owned()).font_weight(FontWeight::BOLD)),
    });
    if !days.is_empty() {
        card = card.child(
            text(format!("开放日：{}", days.join(" · ")))
                .test_id("encyclopedia-material-days")
                .text_size(px(12.0))
                .text_color(MUTED_INK),
        );
    }
    card
}

fn days_of_week(item: &Entry) -> Vec<String> {
    item.detail("daysOfWeek")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
}

fn recipe(context: &DetailContext, item: &Entry) -> View {
    let craft = context
        .data
        .by_slug(Category::Crafts, item.slug())
        .or_else(|| context.data.find_name(Category::Crafts, item.name()))
        .map(|entry| context.entry(entry));
    let Some(craft) = craft else {
        return section_card("encyclopedia-detail-recipe", "合成配方")
            .child(text("该材料没有合成配方。").text_color(MUTED_INK));
    };
    let mut card = section_card("encyclopedia-detail-recipe", "合成配方");
    if let Some(mora) = craft.detail("moraCost").and_then(Value::as_u64) {
        card = card.child(
            text(format!("消耗 {mora} 摩拉"))
                .text_size(px(12.0))
                .text_color(MUTED_INK),
        );
    }
    card.child(item_row(
        context,
        craft.detail("recipe"),
        "encyclopedia-craft-recipe",
    ))
}

fn material_users_card(context: &DetailContext, entry: EntryRef) -> View {
    let users = context.data.material_users(entry);
    let mut card = section_card("encyclopedia-detail-users", "适用角色与武器");
    if users.characters.is_empty() && users.weapons.is_empty() {
        return card.child(text("暂未收录适用角色或武器。").text_color(MUTED_INK));
    }
    if !users.characters.is_empty() {
        card = card.child(
            view()
                .gap_1()
                .child(text("角色").text_size(px(12.0)).text_color(MUTED_INK))
                .child(link_row(context, &users.characters, "characters")),
        );
    }
    if !users.weapons.is_empty() {
        card = card.child(
            view()
                .gap_1()
                .child(text("武器").text_size(px(12.0)).text_color(MUTED_INK))
                .child(link_row(context, &users.weapons, "weapons")),
        );
    }
    card
}

fn artifact(context: &DetailContext, top: Detail) -> View {
    let item = context.entry(top.entry);
    let mut body = view().gap_3().child(archive_card(context, top.entry));
    body = body.child(
        section_card("encyclopedia-detail-set-effects", "套装效果")
            .child(effect_line("2 件套", item, "effect2Pc"))
            .child(effect_line("4 件套", item, "effect4Pc")),
    );
    let mut pieces = section_card("encyclopedia-detail-pieces", "部位");
    for (key, label) in ARTIFACT_PIECES {
        let Some(value) = item.detail(key) else {
            continue;
        };
        let name = value.get("name").and_then(Value::as_str).unwrap_or(label);
        let relic = value
            .get("relicText")
            .and_then(Value::as_str)
            .unwrap_or(label);
        let description = value
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        pieces = pieces.child(
            view()
                .gap_1()
                .p_2()
                .rounded(px(6.0))
                .bg(CARD)
                .child(text(format!("{relic} · {name}")).font_weight(FontWeight::BOLD))
                .child(
                    text(player_blurb(description))
                        .text_size(px(12.0))
                        .text_color(MUTED_INK),
                ),
        );
    }
    body.child(pieces)
        .child(artifact_domains(context, top.entry))
}

fn effect_line(label: &str, item: &Entry, key: &str) -> View {
    view()
        .gap_1()
        .child(
            text(label.to_owned())
                .text_size(px(12.0))
                .text_color(MUTED_INK),
        )
        .child(
            text(item.detail_text(key).unwrap_or("暂无效果说明").to_owned())
                .text_size(px(13.0))
                .text_color(INK),
        )
}

fn artifact_domains(context: &DetailContext, artifact: EntryRef) -> View {
    let card = section_card("encyclopedia-detail-artifact-domains", "产出秘境");
    let found = context.data.artifact_domains(artifact);
    if found.is_empty() {
        return card.child(text("暂无秘境产出记录。").text_color(MUTED_INK));
    }
    card.child(link_row(context, &found, "domains"))
}

fn domain(context: &DetailContext, top: Detail) -> View {
    let item = context.entry(top.entry);
    let mut body = view().gap_3().child(archive_card(context, top.entry));
    let days = days_of_week(item);
    let elements = item
        .detail("recommendedElements")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        });
    let mut schedule = section_card("encyclopedia-detail-schedule", "开放与推荐");
    if days.is_empty() {
        schedule = schedule.child(text("该秘境全天开放。").text_color(MUTED_INK));
    } else {
        schedule = schedule.child(
            text(format!("开放日：{}", days.join(" · ")))
                .test_id("encyclopedia-domain-days")
                .font_weight(FontWeight::BOLD),
        );
    }
    if !elements.is_empty() {
        schedule = schedule.child(
            text(format!("推荐元素：{}", elements.join(" · ")))
                .text_size(px(12.0))
                .text_color(MUTED_INK),
        );
    }
    body = body.child(schedule);
    body = body.child(reward_section(
        context,
        "encyclopedia-detail-drops",
        "掉落预览",
        item.detail("rewardPreview"),
    ));
    body = body.child(monster_section(context, item));
    body = body.child(text_section(
        "encyclopedia-detail-disorder",
        "秘境效果",
        item.detail("disorder"),
    ));
    body
}

fn monster_section(context: &DetailContext, item: &Entry) -> View {
    let card = section_card("encyclopedia-detail-monsters", "敌人");
    let Some(values) = item.detail("monsterList").and_then(Value::as_array) else {
        return card.child(text("暂无敌人资料").text_color(MUTED_INK));
    };
    let mut links = Vec::new();
    for value in values {
        let Some(name) = value.get("name").and_then(Value::as_str) else {
            continue;
        };
        if let Some(target) = context.data.find_name(Category::Enemies, name) {
            links.push(link_chip(
                context,
                name.to_owned(),
                &format!("encyclopedia-link-enemies-{}", context.slug(target)),
                target,
            ));
        } else {
            links.push(view().child(text(name.to_owned()).text_size(px(12.0))));
        }
    }
    card.child(view().flex_row().flex_wrap().gap_2().children(links))
}

fn enemy(context: &DetailContext, top: Detail) -> View {
    let item = context.entry(top.entry);
    let mut body = view().gap_3().child(archive_card(context, top.entry));
    if let Some(enemy_type) = item.detail_text("enemyType")
        && let Some((_, label)) = ENEMY_TYPES.iter().find(|(key, _)| *key == enemy_type)
    {
        body = body.child(
            section_card("encyclopedia-detail-enemy-type", "敌人类型")
                .child(text((*label).to_owned()).font_weight(FontWeight::BOLD)),
        );
    }
    body = body.child(resistances(context, item));
    body = body.child(reward_section(
        context,
        "encyclopedia-detail-drops",
        "掉落预览",
        item.detail("rewardPreview"),
    ));
    body
}

fn resistances(context: &DetailContext, item: &Entry) -> View {
    let mut card = section_card("encyclopedia-detail-resistances", "元素抗性");
    match context.data.enemy_resistances(item.slug()) {
        Ok(values) => {
            if values.is_empty() {
                card = card.child(text("暂无抗性资料").text_color(MUTED_INK));
            }
            card.children(values.iter().map(|resistance| {
                stat_row(
                    resistance.label,
                    value_text(resistance.value, true),
                    &format!("encyclopedia-resistance-{}", resistance.key),
                )
            }))
        }
        Err(error) => card.child(text(error).text_color(MUTED_INK)),
    }
}

fn food(context: &DetailContext, top: Detail) -> View {
    let item = context.entry(top.entry);
    let mut body = view().gap_3().child(archive_card(context, top.entry));
    body = body.child(
        section_card("encyclopedia-detail-effect", "食物效果").child(
            text(
                item.detail_text("effect")
                    .unwrap_or("暂无效果说明")
                    .to_owned(),
            )
            .text_size(px(13.0))
            .text_color(INK),
        ),
    );
    let mut qualities = section_card("encyclopedia-detail-quality", "品质与配方");
    for (key, label) in [
        ("suspicious", "奇怪的"),
        ("normal", "普通的"),
        ("delicious", "美味的"),
    ] {
        let Some(value) = item.detail(key) else {
            continue;
        };
        let effect = value
            .get("effect")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let description = value
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        qualities = qualities.child(
            view()
                .gap_1()
                .p_2()
                .rounded(px(6.0))
                .bg(CARD)
                .child(text(format!("{label}品质")).font_weight(FontWeight::BOLD))
                .child(text(effect.to_owned()).text_size(px(12.0)).text_color(INK))
                .child(
                    text(player_blurb(description))
                        .text_size(px(12.0))
                        .text_color(MUTED_INK),
                ),
        );
    }
    body = body.child(qualities);
    body = body.child(
        section_card("encyclopedia-detail-ingredients", "所需食材").child(item_row(
            context,
            item.detail("ingredients"),
            "encyclopedia-food-ingredient",
        )),
    );
    body
}

fn craft(context: &DetailContext, top: Detail) -> View {
    let item = context.entry(top.entry);
    let body = view().gap_3().child(archive_card(context, top.entry));
    let mut card = section_card("encyclopedia-detail-recipe", "合成配方");
    if let Some(count) = item.detail("resultCount").and_then(Value::as_u64) {
        card = card.child(
            text(format!("产出数量：{count}"))
                .text_size(px(12.0))
                .text_color(MUTED_INK),
        );
    }
    if let Some(mora) = item.detail("moraCost").and_then(Value::as_u64) {
        card = card.child(
            text(format!("消耗 {mora} 摩拉"))
                .text_size(px(12.0))
                .text_color(MUTED_INK),
        );
    }
    card = card.child(item_row(
        context,
        item.detail("recipe"),
        "encyclopedia-craft-recipe",
    ));
    if let Some(target) = context
        .data
        .find_name(Category::Materials, item.name())
        .or_else(|| context.data.by_slug(Category::Materials, item.slug()))
    {
        card = card.child(
            view()
                .gap_1()
                .child(text("产物").text_size(px(12.0)).text_color(MUTED_INK))
                .child(link_chip(
                    context,
                    context.name(target).to_owned(),
                    &format!("encyclopedia-link-materials-{}", context.slug(target)),
                    target,
                )),
        );
    }
    body.child(card)
}

fn achievement(context: &DetailContext, top: Detail) -> View {
    let item = context.entry(top.entry);
    let body = view().gap_3().child(archive_card(context, top.entry));
    let mut card = section_card("encyclopedia-detail-achievement", "成就信息");
    if let Some(group) = item
        .detail_text("achievementGroupName")
        .filter(|value| readable(value))
    {
        card = card.child(
            text(format!("所属合辑：{group}"))
                .text_size(px(12.0))
                .text_color(MUTED_INK),
        );
    }
    if let Some(reward) = item.detail("reward").and_then(Value::as_u64) {
        card = card.child(
            text(format!("完成奖励：{reward} 原石"))
                .text_size(px(12.0))
                .text_color(MUTED_INK),
        );
    }
    if item.detail("hidden").and_then(Value::as_bool) == Some(true) {
        card = card.child(text("隐藏成就").text_size(px(12.0)).text_color(MUTED_INK));
    }
    if let Some(stage) = item.detail("stage") {
        let number = stage.get("number").and_then(Value::as_u64).unwrap_or(1);
        let target = stage.get("target").and_then(Value::as_u64).unwrap_or(1);
        card = card.child(
            text(format!("阶段 {number} · 目标 {target}"))
                .text_size(px(12.0))
                .text_color(MUTED_INK),
        );
    }
    body.child(card)
}

fn achievement_group(context: &DetailContext, top: Detail) -> View {
    let body = view().gap_3().child(archive_card(context, top.entry));
    let mut card = section_card("encyclopedia-detail-achievement-group", "合辑成就");
    let members = context.data.achievement_group_members(top.entry);
    if members.is_empty() {
        card = card.child(text("暂无成就资料").text_color(MUTED_INK));
    } else {
        card = card.child(link_row(context, &members, "achievements"));
    }
    body.child(card)
}

fn related(context: &DetailContext, top: Detail, section: Option<View>) -> View {
    let mut body = view().gap_3().child(archive_card(context, top.entry));
    if let Some(section) = section {
        body = body.child(section);
    }
    if let Some(character) = context
        .data
        .by_slug(Category::Characters, context.slug(top.entry))
    {
        body = body.child(
            section_card("encyclopedia-detail-character-link", "所属角色").child(link_chip(
                context,
                context.name(character).to_owned(),
                &format!("encyclopedia-link-characters-{}", context.slug(character)),
                character,
            )),
        );
    }
    body
}

fn reward_section(
    context: &DetailContext,
    test_id: &str,
    title: &str,
    value: Option<&Value>,
) -> View {
    let card = section_card(test_id, title);
    let Some(values) = value.and_then(Value::as_array) else {
        return card.child(text("暂无掉落资料").text_color(MUTED_INK));
    };
    if values.is_empty() {
        return card.child(text("暂无掉落资料").text_color(MUTED_INK));
    }
    card.child(item_row(
        context,
        Some(&Value::Array(values.clone())),
        test_id,
    ))
}

fn text_section(test_id: &str, title: &str, value: Option<&Value>) -> View {
    let mut card = section_card(test_id, title);
    let Some(values) = value.and_then(Value::as_array) else {
        return card.child(text("暂无说明").text_color(MUTED_INK));
    };
    let values = values
        .iter()
        .filter_map(Value::as_str)
        .map(|value| text(format!("· {value}")).text_size(px(12.0)))
        .collect::<Vec<_>>();
    if values.is_empty() {
        card = card.child(text("暂无说明").text_color(MUTED_INK));
    }
    card.children(values)
}

fn cost_section(
    context: &DetailContext,
    item: &Entry,
    title: &str,
    test_id: &str,
    groups: &[(&str, &str)],
) -> View {
    let mut card = section_card(test_id, title);
    let mut found = false;
    for &(key, label) in groups {
        let Some(values) = item
            .detail("costs")
            .and_then(|costs| costs.get(key))
            .and_then(Value::as_array)
        else {
            continue;
        };
        if values.is_empty() {
            continue;
        }
        found = true;
        card = card.child(
            view()
                .gap_1()
                .child(
                    text(label.to_owned())
                        .text_size(px(12.0))
                        .text_color(MUTED_INK),
                )
                .child(item_row(
                    context,
                    Some(&Value::Array(values.clone())),
                    &format!("encyclopedia-material-link-{key}"),
                )),
        );
    }
    if !found {
        card = card.child(text("暂无材料数据").text_color(MUTED_INK));
    }
    card
}

fn item_row(context: &DetailContext, value: Option<&Value>, prefix: &str) -> View {
    let Some(values) = value.and_then(Value::as_array) else {
        return view().child(text("暂无条目").text_color(MUTED_INK));
    };
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .children(values.iter().map(|item| item_chip(context, item, prefix)))
}

fn item_chip(context: &DetailContext, item: &Value, prefix: &str) -> View {
    let name = item
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("未知条目");
    let count = item
        .get("count")
        .and_then(Value::as_f64)
        .map(|count| format!(" ×{}", trim_float(count)));
    let rarity = item
        .get("rarity")
        .and_then(Value::as_u64)
        .map_or_else(String::new, |rarity| format!(" ({rarity}★)"));
    let label = format!("{name}{}{rarity}", count.unwrap_or_default());
    match context
        .data
        .find_linked(item.get("id").and_then(Value::as_i64), name)
    {
        Some(target) => link_chip(
            context,
            label,
            &format!("{prefix}-{}", context.slug(target)),
            target,
        ),
        None => view()
            .px_2()
            .py_1()
            .rounded(px(6.0))
            .bg(CONTROL)
            .child(text(label).text_size(px(12.0)).text_color(INK)),
    }
}

fn link_row(context: &DetailContext, entries: &[EntryRef], prefix: &str) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .children(entries.iter().map(|&entry| {
            link_chip(
                context,
                context.name(entry).to_owned(),
                &format!("encyclopedia-link-{prefix}-{}", context.slug(entry)),
                entry,
            )
        }))
}

fn link_chip(context: &DetailContext, label: String, test_id: &str, target: EntryRef) -> View {
    let open = context.open.clone();
    action_button(label, move || open(target))
        .test_id(test_id)
        .h(px(26.0))
        .px_2()
        .py_1()
        .rounded(px(6.0))
        .bg(CONTROL)
        .text_color(INK)
}

fn error_card(error: String) -> View {
    section_card("encyclopedia-detail-error", "资料暂不可用")
        .child(text(error).text_size(px(12.0)).text_color(MUTED_INK))
}
