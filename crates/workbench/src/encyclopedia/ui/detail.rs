//! Player-facing detail pages with live typed calculation and a return stack.
//!
//! Every cross-reference keeps the source page on the stack, so opening a
//! material from a character and then a domain from that material still walks
//! back through the same pages in reverse order.

use super::super::{calc, entities};
use super::{
    BORDER, CARD, Category, Data, EntryRef, INK, ImageCache, MUTED_INK, NAV_ACTIVE_BG,
    NAV_ACTIVE_INK, Rc, action_button, blurb, display_name, domain_type_label, element_label,
    enemy_type_label, entry_facts, image_slot, player_blurb, px, rarity_badge, readable,
    stat_label, view,
};
use genshin_go_ui::components::{IconSize, alert_banner, card_surface, icon_svg};
use genshin_go_ui::icons;
use genshin_go_ui::tokens::{CONTROL, SUBTLE_CELL_BG, SUBTLE_CELL_BORDER, Tone};
use genshin_go_ui::typography::{
    body_text, card_heading, control_text, detail_title, meta_text, muted_text,
};
use nsh_core::prelude::*;

const LEVELS: [u8; 8] = [1, 20, 40, 50, 60, 70, 80, 90];

/// Cross-reference chips a detail section mounts at once. Achievement
/// collections hold over a thousand members and shared materials a few
/// hundred users, so both are paged instead of mounting every link and its
/// keyboard focus stop together (issue #185).
const LINK_PAGE_SIZE: usize = 48;

/// One open detail page and its live calculation state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Detail {
    pub(super) entry: EntryRef,
    pub(super) level: u8,
    pub(super) phase: u8,
    pub(super) rank: u8,
    pub(super) talent_level: u8,
    /// Page of the achievement collection member links.
    pub(super) member_page: u16,
    /// Page of the character users of a material.
    pub(super) character_page: u16,
    /// Page of the weapon users of a material.
    pub(super) weapon_page: u16,
}

impl Detail {
    pub(super) const fn new(entry: EntryRef) -> Self {
        Self {
            entry,
            level: 1,
            phase: 0,
            rank: 1,
            talent_level: 1,
            member_page: 0,
            character_page: 0,
            weapon_page: 0,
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
    fn slug(&self, reference: EntryRef) -> String {
        self.data.slug(reference)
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
        Category::ArtifactSets => artifact(&context, top),
        Category::Materials => material(&context, top),
        Category::Domains => domain(&context, top),
        Category::Enemies => enemy(&context, top),
        Category::Achievements => achievement(&context, top),
        Category::AchievementGroups => achievement_group(&context, top),
        Category::Foods => food(&context, top),
        Category::Crafts => craft(&context, top),
    };
    view()
        .test_id(&format!(
            "encyclopedia-detail-{}-{}",
            entry.category().key(),
            context.slug(entry)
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
    let label = if stack.len() > 1 {
        "返回上一级".to_owned()
    } else if let Some(origin) = origin {
        format!("返回{}", origin.label())
    } else {
        "返回资料库列表".to_owned()
    };
    let mut segments = Vec::with_capacity(stack.len() + 1);
    segments.push(origin.map_or("资料库列表", |page| page.label()).to_owned());
    segments.extend(stack.iter().map(|detail| {
        format!(
            "{} {}",
            detail.entry.category().label(),
            data.name(detail.entry)
        )
    }));
    let mut trail = view()
        .test_id("encyclopedia-detail-trail")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1()
        .min_w(px(0.0));
    for (index, segment) in segments.into_iter().enumerate() {
        if index > 0 {
            trail = trail.child(
                icon_svg(icons::ARROW_RIGHT, IconSize::Small)
                    .flex_shrink_0()
                    .text_color(MUTED_INK),
            );
        }
        trail = trail.child(meta_text(segment).tabular_nums().min_w(px(0.0)));
    }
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
        .child(trail)
}

fn archive_card(context: &DetailContext, entry: EntryRef) -> View {
    let mut info = view().flex_1().min_w(px(0.0)).gap_1().child(
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(detail_title(display_name(context.data, entry)).min_w(px(0.0)))
            .child(rarity_badge(context.data, entry)),
    );
    let facts = entry_facts(context.data, entry);
    if !facts.is_empty() {
        info = info.child(meta_text(facts).tabular_nums());
    }
    let blurb = player_blurb(&blurb(context.data, entry));
    if !blurb.is_empty() {
        info = info.child(body_text(blurb).text_color(INK));
    }
    section_card("encyclopedia-detail-archive", "档案").child(
        view()
            .flex_row()
            .items_start()
            .gap_3()
            .child(image_slot(context.data, context.images, entry, 72.0))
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
    card_surface()
        .test_id(test_id)
        .gap_2()
        .p_3()
        .child(card_heading(title.to_owned()))
}

fn nested_card() -> View {
    view()
        .gap_1()
        .p_2()
        .rounded(px(6.0))
        .bg(SUBTLE_CELL_BG)
        .border_1()
        .border_color(SUBTLE_CELL_BORDER)
}

fn stat_row(label: &str, value: String, test_id: &str) -> View {
    view()
        .flex_row()
        .justify_between()
        .gap_2()
        .py_1()
        .child(meta_text(label.to_owned()).min_w(px(0.0)))
        .child(
            body_text(value)
                .test_id(test_id)
                .font_weight(FontWeight::BOLD)
                .tabular_nums(),
        )
}

fn value_text(value: f64, percent: bool) -> String {
    if percent {
        format!("{:.1}%", value * 100.0)
    } else {
        format!("{value:.1}")
    }
}

fn is_percentage(stat: crate::encyclopedia::keys::StatKey) -> bool {
    !matches!(
        stat,
        crate::encyclopedia::keys::StatKey::Hp
            | crate::encyclopedia::keys::StatKey::Atk
            | crate::encyclopedia::keys::StatKey::Def
            | crate::encyclopedia::keys::StatKey::ElementalMastery
    )
}

fn chip(label: String, test_id: &str, selected: bool, action: impl Fn() + 'static) -> View {
    action_button(label, action)
        .test_id(test_id)
        .h(px(28.0))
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
            control_text(format!("等级 {} · 突破 {} 阶", top.level, top.phase))
                .tabular_nums()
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
    let Some(character) = context.data.character(top.entry) else {
        return error_card("游戏资料包未收录该角色");
    };
    let mut body = view().gap_3().child(archive_card(context, top.entry));
    if let Some(growth) = context.data.growth() {
        let caps = Rc::new(context.data.character_level_caps(character));
        let stats = calc::character_stats(
            character,
            growth,
            calc::CharacterTrial::new(top.level, top.phase),
        );
        let stats = match stats {
            Ok(stats) => character_stats(&stats),
            Err(error) => error_card(error.to_string()),
        };
        body = body.child(
            section_card("encyclopedia-detail-stats", "属性试算")
                .child(level_selector(context, top.entry, &caps, top))
                .child(stats),
        );
    } else {
        body = body.child(error_card("游戏资料包缺少成长表"));
    }
    let materials = view().gap_3().child(cost_section(
        context,
        "突破材料",
        "encyclopedia-detail-ascension-materials",
        &character.ascension_costs,
    ));
    body = body
        .child(split_columns(
            talents(context, top, character),
            materials,
            context.columns,
        ))
        .child(constellations(character));
    body
}

fn character_stats(stats: &calc::CharacterStats) -> View {
    let specialized = stats.specialized.map_or_else(
        || "—".to_owned(),
        |specialized| {
            format!(
                "{} {}",
                stat_label(specialized.stat),
                value_text(specialized.value, is_percentage(specialized.stat))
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

fn talents(context: &DetailContext, top: Detail, character: &entities::Character) -> View {
    let mut card = section_card("encyclopedia-detail-talents", "天赋与倍率");
    let Some(depot) = character.skill_depots().first().copied() else {
        return card.child(muted_text("暂无天赋资料"));
    };
    card = card.child(talent_level_selector(context, top));
    for talent in calc::CombatTalent::ALL {
        let skill = talent.skill(depot);
        let mut block = nested_card()
            .child(control_text(skill.name.clone()).font_weight(FontWeight::BOLD))
            .child(meta_text(player_blurb(&skill.description)));
        match context.data.talent_rows(depot, *talent, top.talent_level) {
            Ok(rows) => {
                block = block.children(rows.iter().map(talent_row));
            }
            Err(error) => {
                block = block.child(meta_text(error));
            }
        }
        card = card.child(block);
    }
    for passive in &depot.passives {
        card = card.child(
            nested_card()
                .child(
                    control_text(format!("固有天赋 · {}", passive.name))
                        .font_weight(FontWeight::BOLD),
                )
                .child(meta_text(player_blurb(&passive.description))),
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
        .child(meta_text("天赋等级"))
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

fn talent_row(row: &calc::TalentMultiplierRow) -> View {
    view()
        .flex_row()
        .justify_between()
        .gap_2()
        .child(meta_text(row.label.clone()).min_w(px(0.0)))
        .child(meta_text(row.value.clone()).tabular_nums())
}

fn constellations(character: &entities::Character) -> View {
    let mut card = section_card("encyclopedia-detail-constellations", "命座");
    let mut any = false;
    for depot in character.skill_depots() {
        for constellation in &depot.constellations {
            any = true;
            card = card.child(
                nested_card()
                    .child(
                        control_text(format!(
                            "{} 命 · {}",
                            constellation.level, constellation.name
                        ))
                        .tabular_nums()
                        .font_weight(FontWeight::BOLD),
                    )
                    .child(meta_text(player_blurb(&constellation.description))),
            );
        }
    }
    if !any {
        card = card.child(muted_text("暂无命座资料"));
    }
    card
}

fn weapon(context: &DetailContext, top: Detail) -> View {
    let Some(weapon) = context.data.weapon(top.entry) else {
        return error_card("游戏资料包未收录该武器");
    };
    let mut body = view().gap_3().child(archive_card(context, top.entry));
    if let Some(growth) = context.data.growth() {
        let caps = Rc::new(context.data.weapon_level_caps(weapon));
        let stats = calc::weapon_stats(
            weapon,
            growth,
            calc::WeaponTrial::new(top.level, top.phase, top.rank),
        );
        let stats = match stats {
            Ok(stats) => weapon_stats(&stats),
            Err(error) => error_card(error.to_string()),
        };
        body = body.child(
            section_card("encyclopedia-detail-stats", "属性试算")
                .child(level_selector(context, top.entry, &caps, top))
                .child(stats),
        );
    } else {
        body = body.child(error_card("游戏资料包缺少成长表"));
    }
    let materials = cost_section(
        context,
        "突破材料",
        "encyclopedia-detail-materials",
        &weapon.ascension_costs,
    );
    body = body.child(split_columns(
        refinement(context, top, weapon),
        materials,
        context.columns,
    ));
    body
}

fn weapon_stats(stats: &calc::WeaponStats) -> View {
    let specialized = stats.secondary.map_or_else(
        || "—".to_owned(),
        |specialized| {
            format!(
                "{} {}",
                stat_label(specialized.stat),
                value_text(specialized.value, is_percentage(specialized.stat))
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

fn refinement(context: &DetailContext, top: Detail, weapon: &entities::Weapon) -> View {
    let route = context.route;
    let mut card = section_card("encyclopedia-detail-refinement", "精炼效果");
    card = card.child(
        view()
            .test_id("encyclopedia-refinement-levels")
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(meta_text("精炼阶数"))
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
    match context.data.weapon_refinement(weapon, top.rank) {
        Ok(refinement) => {
            let mut block = card.child(
                body_text(player_blurb(&refinement.description))
                    .test_id("encyclopedia-refinement-description")
                    .text_color(INK),
            );
            if !refinement.values.is_empty() {
                block = block.child(
                    meta_text(format!("数值：{}", refinement.values.join(" · ")))
                        .tabular_nums()
                        .test_id("encyclopedia-refinement-values"),
                );
            }
            block
        }
        Err(error) => error_card(error),
    }
}

fn material(context: &DetailContext, top: Detail) -> View {
    let Some(item) = context.data.material(top.entry) else {
        return error_card("游戏资料包未收录该材料");
    };
    let left = view()
        .gap_3()
        .child(sources(item))
        .child(material_domain(context, item));
    let right = view()
        .gap_3()
        .child(recipe(context, item))
        .child(material_users_card(context, top));
    view()
        .gap_3()
        .child(archive_card(context, top.entry))
        .child(split_columns(left, right, context.columns))
}

fn sources(item: &entities::Material) -> View {
    let mut card = section_card("encyclopedia-detail-sources", "获取来源");
    let values = item
        .sources
        .iter()
        .map(|value| value.trim())
        .filter(|value| readable(value) && !value.contains('{') && !value.contains("占位"))
        .collect::<Vec<_>>();
    if values.is_empty() {
        card = card.child(muted_text("暂无来源资料"));
    }
    card.children(values.iter().map(|value| meta_text(format!("· {value}"))))
}

fn material_domain(context: &DetailContext, item: &entities::Material) -> View {
    let Some(domain) = &item.drop_domain else {
        return section_card("encyclopedia-detail-domain", "对应秘境")
            .child(muted_text("该材料不来自秘境掉落。"));
    };
    let target = context
        .data
        .by_internal_id(Category::Domains, i64::from(domain.id.get()))
        .or_else(|| context.data.find_name(Category::Domains, &domain.name));
    let mut card = section_card("encyclopedia-detail-domain", "对应秘境");
    card = card.child(match target {
        Some(target) => link_chip(
            context,
            context.name(target).to_owned(),
            &format!("encyclopedia-link-domains-{}", context.slug(target)),
            target,
        ),
        None => view().child(control_text(domain.name.clone()).font_weight(FontWeight::BOLD)),
    });
    if !item.days_of_week.is_empty() {
        card = card.child(
            meta_text(format!("开放日：{}", item.days_of_week.join(" · ")))
                .test_id("encyclopedia-material-days"),
        );
    }
    card
}

fn recipe(context: &DetailContext, item: &entities::Material) -> View {
    let craft = context
        .data
        .catalog()
        .crafts
        .iter()
        .position(|craft| craft.name == item.name)
        .map(|index| EntryRef {
            category: Category::Crafts,
            index,
        });
    let Some(craft) = craft else {
        return section_card("encyclopedia-detail-recipe", "合成配方")
            .child(muted_text("该材料没有合成配方。"));
    };
    let Some(craft) = context.data.craft(craft) else {
        return section_card("encyclopedia-detail-recipe", "合成配方")
            .child(muted_text("该材料没有合成配方。"));
    };
    let mut card = section_card("encyclopedia-detail-recipe", "合成配方");
    card = card.child(meta_text(format!("消耗 {} 摩拉", craft.mora_cost)).tabular_nums());
    card.child(stack_row(
        context,
        &craft.recipe,
        "encyclopedia-craft-recipe",
    ))
}

fn material_users_card(context: &DetailContext, top: Detail) -> View {
    let users = context.data.material_users(top.entry);
    let mut card = section_card("encyclopedia-detail-users", "适用角色与武器");
    if users.characters.is_empty() && users.weapons.is_empty() {
        return card.child(muted_text("暂未收录适用角色或武器。"));
    }
    let characters_page: Rc<dyn Fn(u16)> = {
        let route = context.route;
        let entry = top.entry;
        Rc::new(move |page: u16| {
            update_top(route, entry, |top| top.character_page = page);
        })
    };
    let weapons_page: Rc<dyn Fn(u16)> = {
        let route = context.route;
        let entry = top.entry;
        Rc::new(move |page: u16| {
            update_top(route, entry, |top| top.weapon_page = page);
        })
    };
    if !users.characters.is_empty() {
        card = card.child(
            view()
                .gap_1()
                .child(meta_text("角色"))
                .child(paged_link_row(
                    context,
                    &users.characters,
                    "characters",
                    "encyclopedia-detail-users-characters",
                    top.character_page,
                    &characters_page,
                )),
        );
    }
    if !users.weapons.is_empty() {
        card = card.child(
            view()
                .gap_1()
                .child(meta_text("武器"))
                .child(paged_link_row(
                    context,
                    &users.weapons,
                    "weapons",
                    "encyclopedia-detail-users-weapons",
                    top.weapon_page,
                    &weapons_page,
                )),
        );
    }
    card
}

fn artifact(context: &DetailContext, top: Detail) -> View {
    let Some(item) = context.data.artifact_set(top.entry) else {
        return error_card("游戏资料包未收录该圣遗物套装");
    };
    let mut body = view().gap_3().child(archive_card(context, top.entry));
    body = body.child(
        section_card("encyclopedia-detail-set-effects", "套装效果")
            .child(effect_line("1 件套", item.one_piece_effect.as_deref()))
            .child(effect_line("2 件套", item.two_piece_effect.as_deref()))
            .child(effect_line("4 件套", item.four_piece_effect.as_deref())),
    );
    let mut pieces = section_card("encyclopedia-detail-pieces", "部位");
    for (label, piece) in [
        ("生之花", &item.pieces.flower),
        ("死之羽", &item.pieces.plume),
        ("时之沙", &item.pieces.sands),
        ("空之杯", &item.pieces.goblet),
        ("理之冠", &item.pieces.circlet),
    ] {
        if piece.name.trim().is_empty() {
            continue;
        }
        pieces = pieces.child(
            nested_card()
                .child(
                    control_text(format!("{label} · {}", piece.name)).font_weight(FontWeight::BOLD),
                )
                .child(meta_text(player_blurb(&piece.description))),
        );
    }
    body.child(pieces)
        .child(artifact_domains(context, top.entry))
}

fn effect_line(label: &str, value: Option<&str>) -> View {
    view()
        .gap_1()
        .child(meta_text(label.to_owned()))
        .child(body_text(value.unwrap_or("暂无效果说明").to_owned()).text_color(INK))
}

fn artifact_domains(context: &DetailContext, artifact: EntryRef) -> View {
    let card = section_card("encyclopedia-detail-artifact-domains", "产出秘境");
    let mut found = context.data.artifact_domains(artifact);
    found.dedup();
    if found.is_empty() {
        return card.child(muted_text("暂无秘境产出记录。"));
    }
    card.child(link_row(context, &found, "domains"))
}

fn domain(context: &DetailContext, top: Detail) -> View {
    let Some(item) = context.data.domain(top.entry) else {
        return error_card("游戏资料包未收录该秘境");
    };
    let mut body = view().gap_3().child(archive_card(context, top.entry));
    let mut schedule = section_card("encyclopedia-detail-schedule", "开放与推荐");
    if item.days_of_week.is_empty() {
        schedule = schedule.child(muted_text("该秘境全天开放。"));
    } else {
        schedule = schedule.child(
            control_text(format!("开放日：{}", item.days_of_week.join(" · ")))
                .test_id("encyclopedia-domain-days")
                .font_weight(FontWeight::BOLD),
        );
    }
    if !item.recommended_elements.is_empty() {
        let elements = item
            .recommended_elements
            .iter()
            .map(|element| element_label(*element))
            .collect::<Vec<_>>()
            .join(" · ");
        schedule = schedule.child(meta_text(format!("推荐元素：{elements}")));
    }
    schedule = schedule.child(
        meta_text(format!(
            "{} · 推荐等级 {} · 解锁等级 {} · 入口 {}",
            domain_type_label(item.domain_type),
            item.recommended_level,
            item.unlock_rank,
            item.entrance
        ))
        .tabular_nums(),
    );
    body = body.child(schedule);
    body = body.child(reward_section(
        context,
        "encyclopedia-detail-drops",
        "掉落预览",
        &item.rewards,
    ));
    body = body.child(monster_section(context, &item.monsters));
    body = body.child(text_section(
        "encyclopedia-detail-disorder",
        "秘境效果",
        &item.disorder,
    ));
    body
}

fn monster_section(context: &DetailContext, monsters: &[entities::MonsterSpawn]) -> View {
    let card = section_card("encyclopedia-detail-monsters", "敌人");
    if monsters.is_empty() {
        return card.child(muted_text("暂无敌人资料"));
    }
    let links = monsters
        .iter()
        .map(|monster| {
            if let Some(target) = context.data.find_name(Category::Enemies, &monster.name) {
                link_chip(
                    context,
                    monster.name.clone(),
                    &format!("encyclopedia-link-enemies-{}", context.slug(target)),
                    target,
                )
            } else {
                view().child(meta_text(monster.name.clone()))
            }
        })
        .collect::<Vec<_>>();
    card.child(view().flex_row().flex_wrap().gap_2().children(links))
}

fn enemy(context: &DetailContext, top: Detail) -> View {
    let Some(item) = context.data.enemy(top.entry) else {
        return error_card("游戏资料包未收录该敌人");
    };
    let mut body = view().gap_3().child(archive_card(context, top.entry));
    body = body.child(
        section_card("encyclopedia-detail-enemy-type", "敌人类型")
            .child(control_text(enemy_type_label(item.enemy_type)).font_weight(FontWeight::BOLD))
            .child(meta_text(format!("分类：{}", item.category))),
    );
    if !item.special_names.is_empty() {
        body = body.child(text_section(
            "encyclopedia-detail-enemy-names",
            "别名",
            &item.special_names,
        ));
    }
    body = body.child(text_section(
        "encyclopedia-detail-enemy-investigation",
        "考察记录",
        std::slice::from_ref(&item.investigation),
    ));
    body = body.child(reward_section(
        context,
        "encyclopedia-detail-drops",
        "掉落预览",
        &item.rewards,
    ));
    body
}

fn food(context: &DetailContext, top: Detail) -> View {
    let Some(item) = context.data.food(top.entry) else {
        return error_card("游戏资料包未收录该食物");
    };
    let mut body = view().gap_3().child(archive_card(context, top.entry));
    body = body.child(
        section_card("encyclopedia-detail-effect", "食物效果")
            .child(body_text(item.effect.clone()).text_color(INK)),
    );
    let mut qualities = section_card("encyclopedia-detail-quality", "品质与配方");
    if let Some(variants) = &item.variants {
        for (label, variant) in [
            ("奇怪的", &variants.suspicious),
            ("普通的", &variants.normal),
            ("美味的", &variants.delicious),
        ] {
            qualities = qualities.child(
                nested_card()
                    .child(control_text(format!("{label}品质")).font_weight(FontWeight::BOLD))
                    .child(meta_text(variant.effect.clone()).text_color(INK))
                    .child(meta_text(player_blurb(&variant.description))),
            );
        }
    }
    if let Some(base) = &item.base_dish {
        qualities = qualities.child(meta_text(format!("基础料理：{}", base.name)));
    }
    if let Some(character) = &item.character {
        qualities = qualities.child(meta_text(format!("特色料理：{}", character.name)));
    }
    body = body.child(qualities);
    body = body.child(
        section_card("encyclopedia-detail-ingredients", "所需食材").child(stack_row(
            context,
            &item.ingredients,
            "encyclopedia-food-ingredient",
        )),
    );
    body
}

fn craft(context: &DetailContext, top: Detail) -> View {
    let Some(item) = context.data.craft(top.entry) else {
        return error_card("游戏资料包未收录该合成配方");
    };
    let body = view().gap_3().child(archive_card(context, top.entry));
    let mut card = section_card("encyclopedia-detail-recipe", "合成配方");
    card = card
        .child(meta_text(format!("产出数量：{}", item.result_count)).tabular_nums())
        .child(meta_text(format!("消耗 {} 摩拉", item.mora_cost)).tabular_nums())
        .child(stack_row(
            context,
            &item.recipe,
            "encyclopedia-craft-recipe",
        ));
    for (index, alternative) in item.alternative_recipes.iter().enumerate() {
        card = card.child(meta_text(format!("替代配方 {}", index + 1)).tabular_nums());
        card = card.child(stack_row(
            context,
            alternative,
            &format!("encyclopedia-craft-alternative-{index}"),
        ));
    }
    if let Some(target) = context.data.find_name(Category::Materials, &item.name) {
        card = card.child(view().gap_1().child(meta_text("产物")).child(link_chip(
            context,
            context.name(target).to_owned(),
            &format!("encyclopedia-link-materials-{}", context.slug(target)),
            target,
        )));
    }
    body.child(card)
}

fn achievement(context: &DetailContext, top: Detail) -> View {
    let Some(item) = context.data.achievement(top.entry) else {
        return error_card("游戏资料包未收录该成就");
    };
    let body = view().gap_3().child(archive_card(context, top.entry));
    let mut card = section_card("encyclopedia-detail-achievement", "成就信息");
    if let Some(group) = context
        .data
        .by_internal_id(Category::AchievementGroups, i64::from(item.group.get()))
    {
        card = card.child(view().gap_1().child(meta_text("所属合辑")).child(link_chip(
            context,
            context.name(group).to_owned(),
            &format!(
                "encyclopedia-link-achievement-groups-{}",
                context.slug(group)
            ),
            group,
        )));
    }
    card = card.child(meta_text(format!("完成奖励：{} 原石", item.reward)).tabular_nums());
    if item.hidden {
        card = card.child(meta_text("隐藏成就"));
    }
    card = card.child(
        meta_text(format!(
            "阶段 {} · 目标 {} · {} 版本",
            item.stage.number, item.stage.target, item.version
        ))
        .tabular_nums(),
    );
    body.child(card)
}

fn achievement_group(context: &DetailContext, top: Detail) -> View {
    let body = view().gap_3().child(archive_card(context, top.entry));
    let mut card = section_card("encyclopedia-detail-achievement-group", "合辑成就");
    let members = context.data.achievement_group_members(top.entry);
    if members.is_empty() {
        card = card.child(muted_text("暂无成就资料"));
    } else {
        let member_page: Rc<dyn Fn(u16)> = {
            let route = context.route;
            let entry = top.entry;
            Rc::new(move |page: u16| {
                update_top(route, entry, |top| top.member_page = page);
            })
        };
        card = card.child(paged_link_row(
            context,
            &members,
            "achievements",
            "encyclopedia-detail-members",
            top.member_page,
            &member_page,
        ));
    }
    if let Some(group) = context.data.achievement_group(top.entry)
        && let Some(reward) = &group.reward
    {
        card = card.child(meta_text(format!("合辑奖励：{}", reward.name)));
    }
    body.child(card)
}

fn reward_section(
    context: &DetailContext,
    test_id: &str,
    title: &str,
    rewards: &[entities::RewardPreview],
) -> View {
    let card = section_card(test_id, title);
    if rewards.is_empty() {
        return card.child(muted_text("暂无掉落资料"));
    }
    let chips = rewards
        .iter()
        .map(|reward| item_chip(context, &reward.item, None, test_id))
        .collect::<Vec<_>>();
    card.child(view().flex_row().flex_wrap().gap_2().children(chips))
}

fn text_section(test_id: &str, title: &str, values: &[String]) -> View {
    let mut card = section_card(test_id, title);
    let values = values
        .iter()
        .map(|value| value.trim())
        .filter(|value| readable(value) && !value.contains('{'))
        .map(|value| meta_text(format!("· {value}")))
        .collect::<Vec<_>>();
    if values.is_empty() {
        card = card.child(muted_text("暂无说明"));
    }
    card.children(values)
}

fn cost_section(
    context: &DetailContext,
    title: &str,
    test_id: &str,
    groups: &[entities::AscensionCost],
) -> View {
    let mut card = section_card(test_id, title);
    if groups.is_empty() {
        return card.child(muted_text("暂无材料数据"));
    }
    for step in groups {
        if step.materials.is_empty() {
            continue;
        }
        card = card.child(
            view()
                .gap_1()
                .child(meta_text(format!("{} 阶突破", step.phase)).tabular_nums())
                .child(cost_row(
                    context,
                    &step.materials,
                    &format!("encyclopedia-material-link-ascend{}", step.phase),
                )),
        );
    }
    card
}

fn cost_row(context: &DetailContext, materials: &[entities::MaterialCost], prefix: &str) -> View {
    let chips = materials
        .iter()
        .map(|cost| {
            let target = context.data.by_good_key(cost.material.as_str());
            let name = target.map_or_else(
                || cost.material.as_str().to_owned(),
                |entry| context.name(entry).to_owned(),
            );
            let label = format!("{name} ×{}", cost.quantity);
            if let Some(target) = target {
                link_chip(
                    context,
                    label,
                    &format!("{prefix}-{}", context.slug(target)),
                    target,
                )
            } else {
                plain_chip(label)
            }
        })
        .collect::<Vec<_>>();
    view().flex_row().flex_wrap().gap_2().children(chips)
}

fn stack_row(context: &DetailContext, stacks: &[entities::ItemStack], prefix: &str) -> View {
    if stacks.is_empty() {
        return view().child(muted_text("暂无条目"));
    }
    view().flex_row().flex_wrap().gap_2().children(
        stacks
            .iter()
            .map(|stack| item_chip(context, &stack.item, Some(stack.quantity), prefix)),
    )
}

fn item_chip(
    context: &DetailContext,
    item: &entities::ItemRef,
    quantity: Option<u32>,
    prefix: &str,
) -> View {
    let name = if item.name.trim().is_empty() {
        item.id.to_string()
    } else {
        item.name.clone()
    };
    let count = quantity.map_or_else(String::new, |quantity| format!(" ×{quantity}"));
    let label = format!("{name}{count}");
    match context
        .data
        .find_linked(Some(i64::from(item.id.get())), &item.name)
    {
        Some(target) => link_chip(
            context,
            label,
            &format!("{prefix}-{}", context.slug(target)),
            target,
        ),
        None => plain_chip(label),
    }
}

fn plain_chip(label: String) -> View {
    view()
        .px_2()
        .py_1()
        .rounded(px(6.0))
        .bg(CONTROL)
        .child(meta_text(label).text_color(INK))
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

/// Renders one page of cross-reference chips with a pager when they do not fit
/// one page, so a detail page never mounts every member or user at once.
fn paged_link_row(
    context: &DetailContext,
    entries: &[EntryRef],
    prefix: &str,
    scope: &str,
    page: u16,
    page_action: &Rc<dyn Fn(u16)>,
) -> View {
    let pages = entries.len().div_ceil(LINK_PAGE_SIZE).max(1);
    let current = usize::from(page).min(pages - 1);
    let start = current * LINK_PAGE_SIZE;
    let end = (start + LINK_PAGE_SIZE).min(entries.len());
    let mut row = view()
        .gap_2()
        .child(link_row(context, &entries[start..end], prefix));
    if pages <= 1 {
        return row;
    }
    let previous = page_action.clone();
    let next = page_action.clone();
    let previous_page = u16::try_from(current.saturating_sub(1)).unwrap_or_default();
    let next_page = u16::try_from((current + 1).min(pages - 1)).unwrap_or_default();
    row = row.child(
        view()
            .test_id(&format!("{scope}-pager"))
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                meta_text(format!(
                    "共 {} 项 · 第 {} / {pages} 页",
                    entries.len(),
                    current + 1
                ))
                .tabular_nums()
                .test_id(&format!("{scope}-status")),
            )
            .child(pager_chip(
                "上一页",
                &format!("{scope}-prev"),
                current > 0,
                move || previous(previous_page),
            ))
            .child(pager_chip(
                "下一页",
                &format!("{scope}-next"),
                current + 1 < pages,
                move || next(next_page),
            )),
    );
    row
}

fn pager_chip(label: &str, test_id: &str, enabled: bool, action: impl Fn() + 'static) -> View {
    action_button(label.to_owned(), action)
        .test_id(test_id)
        .h(px(28.0))
        .px_2()
        .py_1()
        .rounded(px(6.0))
        .border_1()
        .border_color(BORDER)
        .bg(CARD)
        .text_color(if enabled { INK } else { MUTED_INK })
        .disabled(!enabled)
}

fn link_chip(context: &DetailContext, label: String, test_id: &str, target: EntryRef) -> View {
    let open = context.open.clone();
    action_button(label, move || open(target))
        .test_id(test_id)
        .h(px(28.0))
        .px_2()
        .py_1()
        .rounded(px(6.0))
        .bg(CONTROL)
        .text_color(INK)
}

fn error_card(error: impl Into<String>) -> View {
    let error = error.into();
    card_surface()
        .gap_2()
        .child(card_heading("资料暂不可用"))
        .child(alert_banner(
            Tone::Danger,
            crate::error_text::sanitize(&error),
        ))
}
