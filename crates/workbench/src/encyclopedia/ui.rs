//! Player-facing browse and search view over the encyclopedia data pack.

use super::{Category, Data, Encyclopedia, Entry, EntryRef};
use crate::image_cache::{ImageCache, ImageCategory, ImageElement, Placeholder};
use crate::keyboard::register_input;
use crate::launcher::{
    ACCENT, BORDER, CARD, INK, MUTED_INK, NAV_ACTIVE_BG, NAV_ACTIVE_INK, action_button,
    secondary_button_style, selectable_button,
};
use nsh_core::element::{image, input};
use nsh_core::prelude::*;
use serde_json::Value;
use std::{collections::BTreeSet, rc::Rc};

mod detail;

use detail::Detail;

const PAGE_SIZE: usize = 8;
const CARD_IMAGE_SIZE: f32 = 56.0;
const ROW_IMAGE_SIZE: f32 = 32.0;

const ELEMENT_ORDER: [&str; 9] = ["火", "水", "风", "雷", "草", "冰", "岩", "物理", "无"];
const WEAPON_ORDER: [&str; 5] = ["单手剑", "双手剑", "长柄武器", "法器", "弓"];

const FIVE_STAR_BG: AdaptiveColor = AdaptiveColor::rgb(0x00fe_f3c7, 0x004a_3b16);
const FIVE_STAR_INK: AdaptiveColor = AdaptiveColor::rgb(0x00b4_5309, 0x00fb_bf24);
const FOUR_STAR_BG: AdaptiveColor = AdaptiveColor::rgb(0x00f3_e8ff, 0x0036_2548);
const FOUR_STAR_INK: AdaptiveColor = AdaptiveColor::rgb(0x007c_3aed, 0x00c4_b5fd);
const OTHER_STAR_BG: AdaptiveColor = AdaptiveColor::rgb(0x00e8_eef5, 0x0028_3545);
const OTHER_STAR_INK: AdaptiveColor = AdaptiveColor::rgb(0x0048_5b73, 0x00a9_bdd6);

/// One top-level player-facing category in the encyclopedia.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Tab {
    Characters,
    Weapons,
    Artifacts,
    Materials,
    Domains,
    Enemies,
    Foods,
    Crafts,
    Achievements,
}

impl Tab {
    const ALL: [Self; 9] = [
        Self::Characters,
        Self::Weapons,
        Self::Artifacts,
        Self::Materials,
        Self::Domains,
        Self::Enemies,
        Self::Foods,
        Self::Crafts,
        Self::Achievements,
    ];

    const fn index(self) -> usize {
        self as usize
    }

    const fn meta(self) -> &'static TabMeta {
        &TAB_META[self as usize]
    }

    const fn key(self) -> &'static str {
        self.meta().key
    }

    const fn test_id(self) -> &'static str {
        self.meta().test_id
    }

    const fn label(self) -> &'static str {
        self.meta().label
    }

    const fn unit(self) -> &'static str {
        self.meta().unit
    }

    const fn category(self) -> Category {
        self.meta().category
    }

    const fn for_category(category: Category) -> Self {
        match category {
            Category::Characters | Category::Talents | Category::Constellations => Self::Characters,
            Category::Weapons => Self::Weapons,
            Category::Artifacts => Self::Artifacts,
            Category::Materials => Self::Materials,
            Category::Domains => Self::Domains,
            Category::Enemies => Self::Enemies,
            Category::Foods => Self::Foods,
            Category::Crafts => Self::Crafts,
            Category::Achievements | Category::AchievementGroups => Self::Achievements,
        }
    }
}

const TAB_COUNT: usize = Tab::ALL.len();

struct TabMeta {
    key: &'static str,
    test_id: &'static str,
    label: &'static str,
    unit: &'static str,
    category: Category,
}

const TAB_META: [TabMeta; TAB_COUNT] = [
    TabMeta {
        key: "characters",
        test_id: "encyclopedia-tab-characters",
        label: "角色",
        unit: "名角色",
        category: Category::Characters,
    },
    TabMeta {
        key: "weapons",
        test_id: "encyclopedia-tab-weapons",
        label: "武器",
        unit: "把武器",
        category: Category::Weapons,
    },
    TabMeta {
        key: "artifacts",
        test_id: "encyclopedia-tab-artifacts",
        label: "圣遗物",
        unit: "套圣遗物",
        category: Category::Artifacts,
    },
    TabMeta {
        key: "materials",
        test_id: "encyclopedia-tab-materials",
        label: "材料",
        unit: "种材料",
        category: Category::Materials,
    },
    TabMeta {
        key: "domains",
        test_id: "encyclopedia-tab-domains",
        label: "秘境",
        unit: "处秘境",
        category: Category::Domains,
    },
    TabMeta {
        key: "enemies",
        test_id: "encyclopedia-tab-enemies",
        label: "敌人",
        unit: "种敌人",
        category: Category::Enemies,
    },
    TabMeta {
        key: "foods",
        test_id: "encyclopedia-tab-foods",
        label: "食物",
        unit: "道食物",
        category: Category::Foods,
    },
    TabMeta {
        key: "crafts",
        test_id: "encyclopedia-tab-crafts",
        label: "合成",
        unit: "份合成",
        category: Category::Crafts,
    },
    TabMeta {
        key: "achievements",
        test_id: "encyclopedia-tab-achievements",
        label: "成就",
        unit: "项成就",
        category: Category::Achievements,
    },
];

/// The active category-specific filters. Unused fields stay `None`.
#[derive(Clone, Default, PartialEq)]
struct Filters {
    values: [Option<String>; 4],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
enum Field {
    Element,
    Weapon,
    Rarity,
    Kind,
}

impl Field {
    const fn index(self) -> usize {
        self as usize
    }
}

impl Filters {
    fn get(&self, field: Field) -> Option<&str> {
        self.values[field.index()].as_deref()
    }

    fn set(&mut self, field: Field, value: Option<String>) {
        self.values[field.index()] = value;
    }

    fn is_active(&self) -> bool {
        self.values.iter().any(Option::is_some)
    }
}

#[derive(Clone, Copy)]
struct Browse {
    tab: Signal<Tab>,
    query: Signal<String>,
    filters: Signal<Filters>,
    page: Signal<usize>,
}

struct FilterOption {
    value: String,
    label: String,
}

struct FilterGroup {
    field: Field,
    label: &'static str,
    test_id: &'static str,
    options: Vec<FilterOption>,
}

/// Cross-page navigation state used when another page opens one encyclopedia detail.
#[derive(Clone, Copy)]
pub(crate) struct Navigation {
    pub(crate) pending: Signal<Option<EntryRef>>,
    pub(crate) origin: Signal<Option<crate::launcher::Page>>,
}

/// Renders the encyclopedia browse page with category tabs, filters and search.
pub(crate) fn section(
    encyclopedia: Option<Encyclopedia>,
    image_cache: Option<ImageCache>,
    columns: Rc<dyn Fn() -> u16>,
    navigation: Navigation,
    return_to: Rc<dyn Fn()>,
) -> View {
    let Some(encyclopedia) = encyclopedia else {
        return unavailable();
    };
    let Ok(data) = encyclopedia.data() else {
        return unavailable();
    };
    let browse = Browse {
        tab: signal(Tab::Characters),
        query: signal(String::new()),
        filters: signal(Filters::default()),
        page: signal(0_usize),
    };
    let route: Signal<Vec<Detail>> = signal(Vec::new());
    effect(move || {
        if let Some(entry) = navigation.pending.get() {
            route.set(vec![Detail::new(entry)]);
            navigation.pending.set(None);
        }
    });
    let open: Rc<dyn Fn(EntryRef)> = Rc::new(move |entry| {
        route.update(|stack| {
            if stack.last().is_none_or(|top| top.entry != entry) {
                stack.push(Detail::new(entry));
            }
        });
    });
    let back: Rc<dyn Fn()> = Rc::new(move || {
        let at_origin = navigation.origin.get_untracked().is_some()
            && route.with_untracked(|stack| stack.len() <= 1);
        if at_origin {
            route.set(Vec::new());
            return_to();
            return;
        }
        route.update(|stack| {
            stack.pop();
        });
    });
    let controls = view()
        .test_id("encyclopedia-controls")
        .gap_3()
        .child(category_tabs(browse))
        .child(search_row(browse.query))
        .style_when(move || !route.get().is_empty(), Styled::hidden);
    let content = dynamic({
        let data = data.clone();
        let open = open.clone();
        let back = back.clone();
        move || {
            let stack = route.get();
            if stack.is_empty() {
                page_body(&data, image_cache.as_ref(), columns.as_ref(), browse, &open)
                    .into_element()
            } else {
                detail::page(detail::PageRequest {
                    data: &data,
                    images: image_cache.as_ref(),
                    stack: &stack,
                    route,
                    open: &open,
                    back: &back,
                    origin: navigation.origin.get(),
                    columns: if columns() >= 2 { 2 } else { 1 },
                })
                .into_element()
            }
        }
    });
    view()
        .test_id("encyclopedia-page")
        .gap_3()
        .child(header(&data))
        .child(controls)
        .child(content)
}

fn unavailable() -> View {
    view()
        .test_id("encyclopedia-page")
        .gap_2()
        .child(text("游戏资料暂时不可用").font_weight(FontWeight::BOLD))
        .child(
            text("可以稍后重新打开本页；游戏管理、祈愿与成就记录不受影响。").text_color(MUTED_INK),
        )
}

fn header(data: &Data) -> View {
    view()
        .test_id("encyclopedia-header")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            view()
                .test_id("encyclopedia-version")
                .px_3()
                .py_1()
                .rounded(px(6.0))
                .bg(CARD)
                .border_1()
                .border_color(BORDER)
                .child(
                    text(format!("资料版本 {}", data.game_version()))
                        .text_size(px(12.0))
                        .text_color(MUTED_INK),
                ),
        )
}

fn category_tabs(browse: Browse) -> View {
    view()
        .test_id("encyclopedia-tabs")
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .p(px(6.0))
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .children(Tab::ALL.into_iter().map(|target| {
            selectable_button(
                target.test_id(),
                target.label(),
                move || browse.tab.get() == target,
                move || {
                    browse.tab.set(target);
                    browse.query.set(String::new());
                    browse.filters.set(Filters::default());
                    browse.page.set(0);
                },
            )
            .into_element()
        }))
}

fn search_row(query: Signal<String>) -> View {
    let field = register_input(
        input()
            .test_id("encyclopedia-search")
            .label("搜索中文名称、称号、材料或效果关键词")
            .placeholder("搜索中文名称、称号、材料或效果关键词")
            .h(px(36.0))
            .flex_1()
            .min_w(px(200.0))
            .px_3()
            .rounded(px(6.0))
            .bg(CARD)
            .border_1()
            .border_color(BORDER)
            .value(move || query.get())
            .on_change(move |value: &str| query.set(value.to_owned())),
    );
    view()
        .test_id("encyclopedia-search-row")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(field)
        .child(dynamic(move || {
            if query.get().trim().is_empty() {
                view().into_element()
            } else {
                action_button("清除搜索", move || query.set(String::new()))
                    .test_id("encyclopedia-search-clear")
                    .h(px(36.0))
                    .px_3()
                    .bg(CARD)
                    .text_color(INK)
                    .border_1()
                    .border_color(BORDER)
                    .rounded(px(6.0))
                    .into_element()
            }
        }))
}

fn page_body(
    data: &Data,
    images: Option<&ImageCache>,
    columns: &dyn Fn() -> u16,
    browse: Browse,
    open: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let text = browse.query.get();
    let text = text.trim();
    if text.is_empty() {
        browse_body(data, images, columns, browse, open)
    } else {
        search(data, images, text, open)
    }
}

fn browse_body(
    data: &Data,
    images: Option<&ImageCache>,
    columns: &dyn Fn() -> u16,
    browse: Browse,
    open: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let tab = browse.tab.get();
    let selected = browse.filters.get();
    let entries = filtered_entries(data, tab, &selected);
    let total = entries.len();
    let pages = total.div_ceil(PAGE_SIZE).max(1);
    let current = browse.page.get().min(pages - 1);
    let start = current.saturating_mul(PAGE_SIZE);
    let end = (start + PAGE_SIZE).min(total);
    let count = text(format!("共 {} {}", total, tab.unit()))
        .test_id("encyclopedia-count")
        .text_color(MUTED_INK);
    let mut content = view()
        .gap_3()
        .child(filter_bar(data, tab, browse))
        .child(count);
    if total == 0 {
        return content.child(empty(tab, browse, &selected));
    }
    content = content.child(cards(data, images, columns, &entries[start..end], open));
    if pages > 1 {
        content = content.child(pagination(browse, current, pages, total, tab.unit()));
    }
    content
}

fn empty(tab: Tab, browse: Browse, selected: &Filters) -> View {
    let message = if selected.is_active() {
        format!("没有符合当前筛选条件的{}", tab.label())
    } else {
        format!("暂无{}资料", tab.label())
    };
    let mut empty = view()
        .test_id("encyclopedia-empty")
        .gap_2()
        .items_start()
        .p_4()
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .child(text(message).font_weight(FontWeight::BOLD))
        .child(text("可以调整筛选条件，或换一个分类继续浏览。").text_color(MUTED_INK));
    if selected.is_active() {
        empty = empty.child(
            secondary_button_style(action_button("清除筛选", move || {
                browse.filters.set(Filters::default());
            }))
            .test_id("encyclopedia-clear-filters")
            .px_3()
            .py_2()
            .rounded(px(6.0)),
        );
    }
    empty
}

fn cards(
    data: &Data,
    images: Option<&ImageCache>,
    columns: &dyn Fn() -> u16,
    entries: &[EntryRef],
    open: &Rc<dyn Fn(EntryRef)>,
) -> View {
    view()
        .test_id("encyclopedia-list")
        .grid()
        .grid_cols(columns().max(1))
        .gap_3()
        .children(
            entries
                .iter()
                .map(|&entry| card(data, images, entry, open).into_element()),
        )
}

fn entry_summary(data: &Data, entry: EntryRef) -> (String, String) {
    let item = data.entry(entry);
    let mut fact = entry_facts(data, entry);
    if fact.is_empty() {
        fact = "游戏资料".into();
    }
    (display_name(item), fact)
}

fn card(
    data: &Data,
    images: Option<&ImageCache>,
    entry: EntryRef,
    open: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let item = data.entry(entry);
    let (name, fact) = entry_summary(data, entry);
    let mut card = view()
        .test_id(&format!(
            "encyclopedia-card-{}-{}",
            entry.category().key(),
            item.slug()
        ))
        .w_full()
        .min_w(px(0.0))
        .gap_3()
        .p_3()
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .role(AccessibilityRole::Button)
        .child(
            view()
                .flex_row()
                .items_start()
                .gap_3()
                .child(image_slot(images, item, entry.category(), CARD_IMAGE_SIZE))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(text(name).font_weight(FontWeight::BOLD).min_w(px(0.0)))
                                .child(rarity_badge(item)),
                        )
                        .child(
                            text(fact)
                                .text_size(px(12.0))
                                .text_color(MUTED_INK)
                                .min_w(px(0.0)),
                        ),
                ),
        );
    let blurb = player_blurb(&blurb(data, entry));
    if !blurb.is_empty() {
        card = card.child(
            text(excerpt(&blurb, 52))
                .text_size(px(12.0))
                .text_color(MUTED_INK)
                .min_w(px(0.0)),
        );
    }
    crate::keyboard::register_button(
        card,
        Rc::new({
            let open = open.clone();
            move || open(entry)
        }),
        None,
    )
    .0
}

fn search(
    data: &Data,
    images: Option<&ImageCache>,
    query: &str,
    open: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let groups = grouped_search(data, query);
    let total = groups.iter().map(Vec::len).sum::<usize>();
    if total == 0 {
        return view()
            .test_id("encyclopedia-search-results")
            .gap_2()
            .child(text(format!("没有找到与「{query}」相关的资料")).font_weight(FontWeight::BOLD))
            .child(
                text("可以换个中文名称、称号、材料或效果关键词再试一次。").text_color(MUTED_INK),
            );
    }
    let summary = groups
        .iter()
        .enumerate()
        .filter(|(_, entries)| !entries.is_empty())
        .map(|(index, entries)| format!("{} {}", Tab::ALL[index].label(), entries.len()))
        .collect::<Vec<_>>()
        .join(" · ");
    view()
        .test_id("encyclopedia-search-results")
        .gap_3()
        .child(
            text(format!("跨类别命中 {total} 条（{summary}）"))
                .test_id("encyclopedia-search-summary")
                .text_color(MUTED_INK),
        )
        .children(
            groups
                .iter()
                .enumerate()
                .filter(|(_, entries)| !entries.is_empty())
                .map(|(index, entries)| search_group(data, images, Tab::ALL[index], entries, open)),
        )
}

fn search_group(
    data: &Data,
    images: Option<&ImageCache>,
    tab: Tab,
    entries: &[EntryRef],
    open: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let shown = entries.len().min(PAGE_SIZE);
    let mut group = view()
        .test_id(&format!("encyclopedia-search-group-{}", tab.key()))
        .gap_1()
        .p_3()
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .child(
            text(format!("{} · {} 项", tab.label(), entries.len()))
                .font_weight(FontWeight::BOLD)
                .text_color(ACCENT),
        );
    for &entry in &entries[..shown] {
        group = group.child(search_row_item(data, images, entry, open));
    }
    if entries.len() > shown {
        group = group.child(
            text(format!(
                "还有 {} 条，继续输入关键词可以缩小范围。",
                entries.len() - shown
            ))
            .text_size(px(12.0))
            .text_color(MUTED_INK),
        );
    }
    group
}

fn search_row_item(
    data: &Data,
    images: Option<&ImageCache>,
    entry: EntryRef,
    open: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let item = data.entry(entry);
    let (name, fact) = entry_summary(data, entry);
    let row = view()
        .test_id(&format!(
            "encyclopedia-result-{}-{}",
            entry.category().key(),
            item.slug()
        ))
        .flex_row()
        .items_center()
        .gap_2()
        .py_2()
        .role(AccessibilityRole::Button)
        .child(image_slot(images, item, entry.category(), ROW_IMAGE_SIZE))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap_1()
                .child(text(name).font_weight(FontWeight::BOLD).min_w(px(0.0)))
                .child(
                    text(format!("{} · {}", entry.category().label(), fact))
                        .text_size(px(12.0))
                        .text_color(MUTED_INK)
                        .min_w(px(0.0)),
                ),
        );
    crate::keyboard::register_button(
        row,
        Rc::new({
            let open = open.clone();
            move || open(entry)
        }),
        None,
    )
    .0
}

fn filter_bar(data: &Data, tab: Tab, browse: Browse) -> View {
    view().test_id("encyclopedia-filters").gap_2().children(
        filter_groups(data, tab).into_iter().map(|group| {
            let field = group.field;
            view()
                .test_id(group.test_id)
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(text(group.label).text_size(px(12.0)).text_color(MUTED_INK))
                .child(filter_chip(field, None, "全部".into(), browse))
                .children(
                    group
                        .options
                        .into_iter()
                        .map(|option| filter_chip(field, Some(option.value), option.label, browse)),
                )
                .into_element()
        }),
    )
}

fn filter_chip(field: Field, value: Option<String>, label: String, browse: Browse) -> View {
    let selected = {
        let value = value.clone();
        Rc::new(move || browse.filters.get().get(field).map(str::to_owned) == value)
    };
    let background_selected = selected.clone();
    let text_selected = selected.clone();
    action_button(label, move || {
        browse
            .filters
            .update(|current| current.set(field, value.clone()));
        browse.page.set(0);
    })
    .h(px(26.0))
    .px_2()
    .py_1()
    .rounded(px(6.0))
    .border_1()
    .border_color(BORDER)
    .bg(move || {
        if background_selected() {
            NAV_ACTIVE_BG
        } else {
            CARD
        }
    })
    .text_color(move || {
        if text_selected() {
            NAV_ACTIVE_INK
        } else {
            MUTED_INK
        }
    })
    .accessibility_state(move || AccessibilityState {
        selected: selected(),
        ..Default::default()
    })
}

fn pagination(
    browse: Browse,
    current: usize,
    pages: usize,
    total: usize,
    unit: &'static str,
) -> View {
    view()
        .test_id("encyclopedia-pagination")
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .p_3()
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .child(
            text(format!(
                "共 {total} {unit} · 第 {} / {pages} 页",
                current + 1
            ))
            .test_id("encyclopedia-page-status")
            .text_size(px(12.0))
            .text_color(MUTED_INK),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(pager_button(
                    "上一页",
                    "encyclopedia-prev",
                    move || current > 0,
                    move || browse.page.update(|value| *value = value.saturating_sub(1)),
                ))
                .child(pager_button(
                    "下一页",
                    "encyclopedia-next",
                    move || current + 1 < pages,
                    move || {
                        browse
                            .page
                            .update(|value| *value = (*value + 1).min(pages - 1));
                    },
                )),
        )
}

fn pager_button(
    label: &'static str,
    test_id: &'static str,
    enabled: impl Fn() -> bool + 'static,
    action: impl Fn() + 'static,
) -> View {
    let enabled: Rc<dyn Fn() -> bool> = Rc::new(enabled);
    let text_enabled = enabled.clone();
    let base = view()
        .px_3()
        .py_1()
        .rounded(px(6.0))
        .role(AccessibilityRole::Button)
        .child(text(label).min_w(px(0.0)))
        .test_id(test_id)
        .bg(CARD)
        .text_color(move || if text_enabled() { INK } else { MUTED_INK });
    crate::keyboard::register_button(base, Rc::new(action), Some(enabled)).0
}

fn filtered_entries(data: &Data, tab: Tab, filters: &Filters) -> Vec<EntryRef> {
    unique_entries(data, tab.category())
        .into_iter()
        .filter(|&entry| entry_matches(data.entry(entry), tab, filters))
        .collect()
}

fn unique_entries(data: &Data, category: Category) -> Vec<EntryRef> {
    let mut seen = BTreeSet::new();
    data.entries(category)
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            seen.insert(entry.slug().to_owned())
                .then_some(EntryRef { category, index })
        })
        .collect()
}

fn entry_matches(entry: &Entry, tab: Tab, filters: &Filters) -> bool {
    let rarity = || rarity_matches(entry, filters.get(Field::Rarity));
    match tab {
        Tab::Characters => {
            text_matches(entry, "elementText", filters.get(Field::Element))
                && text_matches(entry, "weaponText", filters.get(Field::Weapon))
                && rarity()
        }
        Tab::Weapons => text_matches(entry, "weaponText", filters.get(Field::Weapon)) && rarity(),
        Tab::Artifacts | Tab::Materials => rarity(),
        Tab::Domains => text_matches(entry, "domainText", filters.get(Field::Kind)),
        Tab::Enemies => text_matches(entry, "categoryText", filters.get(Field::Kind)),
        Tab::Foods => rarity() && text_matches(entry, "filterText", filters.get(Field::Kind)),
        Tab::Crafts | Tab::Achievements => true,
    }
}

fn text_matches(entry: &Entry, key: &str, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| entry.detail_text(key) == Some(wanted))
}

fn rarity_matches(entry: &Entry, wanted: Option<&str>) -> bool {
    let wanted = wanted.and_then(|value| value.parse::<u8>().ok());
    wanted.is_none_or(|wanted| entry_rarities(entry).contains(&wanted))
}

fn grouped_search(data: &Data, query: &str) -> [Vec<EntryRef>; TAB_COUNT] {
    let mut groups: [Vec<EntryRef>; TAB_COUNT] = std::array::from_fn(|_| Vec::new());
    let mut seen = BTreeSet::new();
    for entry in data.search(query) {
        let item = data.entry(entry);
        if !seen.insert((entry.category(), item.slug().to_owned())) {
            continue;
        }
        groups[Tab::for_category(entry.category()).index()].push(entry);
    }
    groups
}

fn filter_groups(data: &Data, tab: Tab) -> Vec<FilterGroup> {
    match tab {
        Tab::Characters => vec![
            text_group(
                Field::Element,
                "元素",
                "encyclopedia-filter-element",
                ordered(
                    unique_text(data, tab.category(), "elementText"),
                    &ELEMENT_ORDER,
                ),
            ),
            text_group(
                Field::Weapon,
                "武器",
                "encyclopedia-filter-weapon",
                ordered(
                    unique_text(data, tab.category(), "weaponText"),
                    &WEAPON_ORDER,
                ),
            ),
            rarity_group(data, tab.category(), "encyclopedia-filter-rarity"),
        ],
        Tab::Weapons => vec![
            text_group(
                Field::Weapon,
                "武器",
                "encyclopedia-filter-weapon",
                ordered(
                    unique_text(data, tab.category(), "weaponText"),
                    &WEAPON_ORDER,
                ),
            ),
            rarity_group(data, tab.category(), "encyclopedia-filter-rarity"),
        ],
        Tab::Artifacts | Tab::Materials => {
            vec![rarity_group(
                data,
                tab.category(),
                "encyclopedia-filter-rarity",
            )]
        }
        Tab::Domains => vec![text_group(
            Field::Kind,
            "类型",
            "encyclopedia-filter-kind",
            unique_text(data, tab.category(), "domainText"),
        )],
        Tab::Enemies => vec![text_group(
            Field::Kind,
            "分类",
            "encyclopedia-filter-kind",
            unique_text(data, tab.category(), "categoryText"),
        )],
        Tab::Foods => vec![
            rarity_group(data, tab.category(), "encyclopedia-filter-rarity"),
            text_group(
                Field::Kind,
                "类型",
                "encyclopedia-filter-kind",
                unique_text(data, tab.category(), "filterText"),
            ),
        ],
        Tab::Crafts | Tab::Achievements => Vec::new(),
    }
}

fn text_group(
    field: Field,
    label: &'static str,
    test_id: &'static str,
    values: impl IntoIterator<Item = String>,
) -> FilterGroup {
    FilterGroup {
        field,
        label,
        test_id,
        options: values
            .into_iter()
            .map(|value| FilterOption {
                label: value.clone(),
                value,
            })
            .collect(),
    }
}

fn rarity_group(data: &Data, category: Category, test_id: &'static str) -> FilterGroup {
    FilterGroup {
        field: Field::Rarity,
        label: "星级",
        test_id,
        options: unique_rarities(data, category)
            .into_iter()
            .map(|rarity| FilterOption {
                value: rarity.to_string(),
                label: format!("{rarity} 星"),
            })
            .collect(),
    }
}

fn unique_text(data: &Data, category: Category, key: &str) -> BTreeSet<String> {
    data.entries(category)
        .iter()
        .filter_map(|entry| entry.detail_text(key))
        .filter(|value| !value.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

fn ordered(values: BTreeSet<String>, order: &[&str]) -> Vec<String> {
    let mut values = values;
    let mut result = Vec::new();
    for value in order {
        if values.remove(*value) {
            result.push((*value).to_owned());
        }
    }
    result.extend(values);
    result
}

fn unique_rarities(data: &Data, category: Category) -> Vec<u8> {
    let mut rarities = BTreeSet::new();
    for entry in data.entries(category) {
        rarities.extend(entry_rarities(entry));
    }
    rarities.into_iter().rev().collect()
}

fn entry_rarities(entry: &Entry) -> Vec<u8> {
    let mut rarities = BTreeSet::new();
    if let Some(rarity) = entry
        .detail("rarity")
        .and_then(Value::as_u64)
        .and_then(|value| u8::try_from(value).ok())
    {
        rarities.insert(rarity);
    }
    if let Some(list) = entry.detail("rarityList").and_then(Value::as_array) {
        for value in list {
            if let Some(rarity) = value.as_u64().and_then(|value| u8::try_from(value).ok()) {
                rarities.insert(rarity);
            }
        }
    }
    rarities.into_iter().collect()
}

fn display_name(entry: &Entry) -> String {
    let title = entry.title().trim();
    if title.is_empty() || title == entry.name() {
        entry.name().to_owned()
    } else {
        format!("{} · {title}", entry.name())
    }
}

fn entry_facts(data: &Data, reference: EntryRef) -> String {
    let entry = data.entry(reference);
    let mut parts = Vec::new();
    match reference.category() {
        Category::Characters => {
            push_rarity(&mut parts, entry);
            push_text(&mut parts, entry, "elementText");
            push_text(&mut parts, entry, "weaponText");
            push_text(&mut parts, entry, "region");
        }
        Category::Talents => {
            parts.push("天赋".into());
            push_character(&mut parts, data, entry);
        }
        Category::Constellations => {
            parts.push("命座".into());
            push_character(&mut parts, data, entry);
        }
        Category::Weapons => {
            push_rarity(&mut parts, entry);
            push_text(&mut parts, entry, "weaponText");
            push_stat(&mut parts, entry, "mainStatText", "baseStatText");
        }
        Category::Artifacts => {
            push_rarity(&mut parts, entry);
            parts.push("圣遗物套装".into());
        }
        Category::Materials => {
            push_rarity(&mut parts, entry);
            push_text(&mut parts, entry, "typeText");
        }
        Category::Domains => {
            push_text(&mut parts, entry, "regionName");
            push_text(&mut parts, entry, "domainText");
            push_level(&mut parts, entry);
        }
        Category::Enemies => {
            push_text(&mut parts, entry, "categoryText");
            push_enemy_type(&mut parts, entry);
        }
        Category::Foods => {
            push_rarity(&mut parts, entry);
            push_text(&mut parts, entry, "filterText");
        }
        Category::Crafts => {
            push_text(&mut parts, entry, "filterText");
            push_mora(&mut parts, entry);
        }
        Category::Achievements => {
            push_text(&mut parts, entry, "achievementGroupName");
            push_reward(&mut parts, entry);
            push_hidden(&mut parts, entry);
            push_version(&mut parts, entry);
        }
        Category::AchievementGroups => {
            parts.push("成就合辑".into());
            push_group_reward(&mut parts, entry);
            push_version(&mut parts, entry);
        }
    }
    parts.join(" · ")
}

fn push_text(parts: &mut Vec<String>, entry: &Entry, key: &str) {
    if let Some(value) = entry.detail_text(key).filter(|value| readable(value)) {
        parts.push(value.to_owned());
    }
}

fn readable(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && !matches!(
            value.to_ascii_lowercase().as_str(),
            "nan" | "inf" | "-inf" | "infinity" | "-infinity" | "null"
        )
}

fn push_rarity(parts: &mut Vec<String>, entry: &Entry) {
    let rarities = entry_rarities(entry);
    if !rarities.is_empty() {
        let values = rarities
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(" / ");
        parts.push(format!("{values} 星"));
    }
}

fn push_stat(parts: &mut Vec<String>, entry: &Entry, name: &str, value: &str) {
    match (
        entry.detail_text(name).filter(|value| readable(value)),
        entry.detail_text(value).filter(|value| readable(value)),
    ) {
        (Some(name), Some(value)) => parts.push(format!("{name} {value}")),
        (Some(name), None) => parts.push(name.to_owned()),
        _ => {}
    }
}

fn push_character(parts: &mut Vec<String>, data: &Data, entry: &Entry) {
    if let Some(character) = data.by_slug(Category::Characters, entry.slug()) {
        parts.push(data.name(character).to_owned());
    }
}

fn push_level(parts: &mut Vec<String>, entry: &Entry) {
    if let Some(level) = entry.detail("recommendedLevel").and_then(Value::as_u64) {
        parts.push(format!("推荐等级 {level}"));
    }
}

fn push_enemy_type(parts: &mut Vec<String>, entry: &Entry) {
    let label = match entry.detail_text("enemyType") {
        Some("ELITE") => "精英",
        Some("NORMAL") => "普通",
        Some("BOSS") => "首领",
        _ => return,
    };
    parts.push(label.into());
}

fn push_mora(parts: &mut Vec<String>, entry: &Entry) {
    if let Some(mora) = entry.detail("moraCost").and_then(Value::as_u64) {
        parts.push(format!("消耗 {mora} 摩拉"));
    }
}

fn push_reward(parts: &mut Vec<String>, entry: &Entry) {
    if let Some(reward) = entry.detail("reward").and_then(Value::as_u64) {
        parts.push(format!("{reward} 原石"));
    }
}

fn push_group_reward(parts: &mut Vec<String>, entry: &Entry) {
    if let Some(name) = entry
        .detail("reward")
        .and_then(|reward| reward.get("name"))
        .and_then(Value::as_str)
    {
        parts.push(format!("奖励 {name}"));
    }
}

fn push_hidden(parts: &mut Vec<String>, entry: &Entry) {
    if entry.detail("hidden").and_then(Value::as_bool) == Some(true) {
        parts.push("隐藏成就".into());
    }
}

fn push_version(parts: &mut Vec<String>, entry: &Entry) {
    let version = entry.version().trim();
    if !version.is_empty() {
        parts.push(format!("{version} 版本"));
    }
}

fn blurb(data: &Data, reference: EntryRef) -> String {
    let entry = data.entry(reference);
    match reference.category() {
        Category::Characters
        | Category::Talents
        | Category::Constellations
        | Category::Materials
        | Category::Domains
        | Category::Enemies
        | Category::Achievements => entry
            .detail_text("description")
            .unwrap_or_default()
            .to_owned(),
        Category::Weapons => nested_text(entry, "r1", "description")
            .or_else(|| entry.detail_text("description"))
            .unwrap_or_default()
            .to_owned(),
        Category::Artifacts => entry
            .detail_text("effect2Pc")
            .or_else(|| entry.detail_text("effect4Pc"))
            .unwrap_or_default()
            .to_owned(),
        Category::Foods => entry
            .detail_text("effect")
            .or_else(|| entry.detail_text("description"))
            .unwrap_or_default()
            .to_owned(),
        Category::Crafts => recipe_text(entry),
        Category::AchievementGroups => entry
            .detail("reward")
            .and_then(|reward| reward.get("name"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
    }
}

fn nested_text<'a>(entry: &'a Entry, key: &str, inner: &str) -> Option<&'a str> {
    entry
        .detail(key)
        .and_then(|value| value.get(inner))
        .and_then(Value::as_str)
}

fn recipe_text(entry: &Entry) -> String {
    let Some(recipes) = entry.detail("recipe").and_then(Value::as_array) else {
        return String::new();
    };
    let names = recipes
        .iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?;
            let count = item.get("count").and_then(Value::as_u64);
            Some(count.map_or_else(|| name.to_owned(), |count| format!("{name} ×{count}")))
        })
        .collect::<Vec<_>>();
    if names.is_empty() {
        String::new()
    } else {
        format!("配方：{}", names.join("、"))
    }
}

fn player_blurb(text: &str) -> String {
    if text.contains('{') || text.contains('}') || text.contains("NaN") || text.contains("null") {
        String::new()
    } else {
        text.to_owned()
    }
}

fn excerpt(text: &str, limit: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut result = flat.chars().take(limit).collect::<String>();
    if flat.chars().count() > limit {
        result.push('…');
    }
    result
}

fn image_slot(images: Option<&ImageCache>, entry: &Entry, category: Category, size: f32) -> View {
    let placeholder = placeholder(entry, category);
    let src = signal(placeholder.into_src());
    if let (Some(cache), Some(url)) = (images, image_url(entry)) {
        let cache = cache.clone();
        spawn(async move {
            src.set(cache.load(&url, placeholder).await.into_src());
        });
    }
    view().flex_shrink(0.0).child(
        image(move || src.get())
            .w(px(size))
            .h(px(size))
            .rounded(px(6.0))
            .overflow_hidden(),
    )
}

fn placeholder(entry: &Entry, category: Category) -> Placeholder {
    let mut placeholder = Placeholder::new(image_category(category));
    if let Some(rarity) = entry_rarities(entry).into_iter().max() {
        placeholder = placeholder.with_rarity(rarity);
    }
    if let Some(element) = image_element(entry) {
        placeholder = placeholder.with_element(element);
    }
    placeholder
}

const fn image_category(category: Category) -> ImageCategory {
    match category {
        Category::Characters | Category::Talents | Category::Constellations => {
            ImageCategory::Character
        }
        Category::Weapons => ImageCategory::Weapon,
        Category::Artifacts => ImageCategory::Artifact,
        Category::Materials => ImageCategory::Material,
        Category::Domains => ImageCategory::Domain,
        Category::Enemies => ImageCategory::Enemy,
        Category::Foods => ImageCategory::Food,
        Category::Crafts => ImageCategory::Craft,
        Category::Achievements | Category::AchievementGroups => ImageCategory::Achievement,
    }
}

fn image_element(entry: &Entry) -> Option<ImageElement> {
    Some(match entry.detail_text("elementText")? {
        "火" => ImageElement::Pyro,
        "水" => ImageElement::Hydro,
        "风" => ImageElement::Anemo,
        "雷" => ImageElement::Electro,
        "草" => ImageElement::Dendro,
        "冰" => ImageElement::Cryo,
        "岩" => ImageElement::Geo,
        "物理" => ImageElement::Physical,
        _ => return None,
    })
}

fn image_url(entry: &Entry) -> Option<String> {
    // The bundled pack intentionally carries no bitmaps or image URLs, so every
    // entry falls back to the inline placeholder. A pack that starts supplying
    // URLs still goes through the same trusted-origin cache.
    ["imageUrl", "iconUrl", "image", "icon"]
        .iter()
        .find_map(|key| entry.detail_text(key))
        .filter(|url| url.starts_with("https://"))
        .map(str::to_owned)
}

fn rarity_badge(entry: &Entry) -> View {
    let Some(rarity) = entry_rarities(entry).into_iter().max() else {
        return view();
    };
    let (background, ink) = match rarity {
        5 => (FIVE_STAR_BG, FIVE_STAR_INK),
        4 => (FOUR_STAR_BG, FOUR_STAR_INK),
        _ => (OTHER_STAR_BG, OTHER_STAR_INK),
    };
    view().px_2().py_1().rounded(px(6.0)).bg(background).child(
        text(format!("{rarity}★"))
            .text_size(px(11.0))
            .font_weight(FontWeight::BOLD)
            .text_color(ink),
    )
}

#[cfg(all(test, target_os = "windows"))]
mod tests;
