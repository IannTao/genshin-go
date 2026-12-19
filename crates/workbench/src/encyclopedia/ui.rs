//! Player-facing browse and search view over the typed encyclopedia-v3 pack.

use super::{
    Category, Data, Encyclopedia, EntryRef,
    entities::{Character, Craft},
    keys::StatKey,
};
use crate::image_cache::{ImageCache, ImageCategory, ImageElement, Placeholder};
use genshin_go_ui::components::{
    BadgeTone, IconSize, StyledTooltipProps, action_button, card_surface, empty_state, icon_svg,
    pill_badge, quiet_badge, search_input, selectable_button, styled_tooltip,
};
use genshin_go_ui::icons;
use genshin_go_ui::keyboard::register_button;
use genshin_go_ui::pagination::{
    PageState, PageWindow, PagerLayout, PagerProps, page_status_text, pager,
};
use genshin_go_ui::tokens::{BORDER, CARD, CONTROL, MUTED_INK, NAV_ACTIVE_BG, NAV_ACTIVE_INK};
use genshin_go_ui::typography::{card_heading, item_title, meta_text, muted_text};
use nsh_core::element::{ImageSrc, image};
use nsh_core::prelude::*;
use std::{collections::BTreeSet, rc::Rc, sync::Arc};

mod detail;

use detail::Detail;

const PAGE_SIZE: usize = 8;
const CARD_IMAGE_SIZE: f32 = 56.0;
const ROW_IMAGE_SIZE: f32 = 32.0;

const ELEMENT_ORDER: [&str; 9] = ["火", "水", "风", "雷", "草", "冰", "岩", "物理", "无"];
const WEAPON_ORDER: [&str; 5] = ["单手剑", "双手剑", "长柄武器", "法器", "弓"];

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
        category: Category::ArtifactSets,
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
    filter_open: Signal<bool>,
    page: PageState,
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
        filter_open: signal(false),
        page: PageState::new(),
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
    let controls = genshin_go_ui::keyboard::with_scope(
        move || route.get_untracked().is_empty(),
        move || {
            view()
                .test_id("encyclopedia-controls")
                .gap_3()
                .child(category_tabs(browse))
                .child(search_row(browse.query))
                .style_when(move || !route.get().is_empty(), Styled::hidden)
        },
    );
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
    empty_state(
        "游戏资料暂时不可用",
        "可以稍后重新打开本页；游戏管理、祈愿与成就记录不受影响。",
        None,
    )
    .test_id("encyclopedia-page")
}

fn header(data: &Data) -> View {
    view()
        .test_id("encyclopedia-header")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            quiet_badge(format!("资料版本 {}", data.game_version()))
                .test_id("encyclopedia-version"),
        )
}

fn category_tabs(browse: Browse) -> View {
    card_surface()
        .test_id("encyclopedia-tabs")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .p(px(8.0))
        .children(Tab::ALL.into_iter().map(|target| {
            selectable_button(
                target.test_id(),
                target.label(),
                move || browse.tab.get() == target,
                move || {
                    browse.tab.set(target);
                    browse.query.set(String::new());
                    browse.filters.set(Filters::default());
                    browse.filter_open.set(false);
                    browse.page.reset();
                },
            )
            .into_element()
        }))
}

fn search_row(query: Signal<String>) -> View {
    let field = search_input()
        .test_id("encyclopedia-search")
        .label("搜索中文名称、称号、材料或效果关键词")
        .placeholder("搜索中文名称、称号、材料或效果关键词")
        .value(move || query.get())
        .on_change(move |value: &str| query.set(value.to_owned()));
    view()
        .test_id("encyclopedia-search-row")
        .w_full()
        .min_w(px(0.0))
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
                    .into_element()
            }
        }))
}

fn page_body(
    data: &Arc<Data>,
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
    data: &Arc<Data>,
    images: Option<&ImageCache>,
    columns: &dyn Fn() -> u16,
    browse: Browse,
    open: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let tab = browse.tab.get();
    let selected = browse.filters.get();
    let entries = filtered_entries(data, tab, &selected);
    let total = entries.len();
    let window = browse.page.window(total, PAGE_SIZE);
    let has_filters = !filter_groups(data, tab).is_empty();
    let count = muted_text(format!("共 {} {}", total, tab.unit()))
        .tabular_nums()
        .test_id("encyclopedia-count");
    let mut toolbar = view()
        .test_id("encyclopedia-browse-toolbar")
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(count);
    if has_filters {
        toolbar = toolbar
            .child(view().flex_1().min_w(px(0.0)))
            .child(filter_toggle(browse));
    }
    let mut content = view().gap_3().child(toolbar);
    if has_filters {
        let summary = selected_filter_summary(data, tab, &selected);
        if !summary.is_empty() {
            content = content.child(selected_filter_summary_row(summary, browse));
        }
        content = content.child(dynamic({
            let data = Arc::clone(data);
            move || {
                if browse.filter_open.get() {
                    filter_panel(&data, tab, browse).into_element()
                } else {
                    view().into_element()
                }
            }
        }));
    }
    if total == 0 {
        return content.child(empty(tab, browse, &selected));
    }
    content = content.child(cards(data, images, columns, window.slice(&entries), open));
    if window.pages > 1 {
        content = content.child(pagination(browse, window, total, tab.unit()));
    }
    content
}

fn empty(tab: Tab, browse: Browse, selected: &Filters) -> View {
    let message = if selected.is_active() {
        format!("没有符合当前筛选条件的{}", tab.label())
    } else {
        format!("暂无{}资料", tab.label())
    };
    let action = selected.is_active().then(|| {
        action_button("清除筛选", move || {
            browse.filters.set(Filters::default());
            browse.page.reset();
        })
        .test_id("encyclopedia-clear-filters")
    });
    empty_state(message, "可以调整筛选条件，或换一个分类继续浏览。", action)
        .test_id("encyclopedia-empty")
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
        .w_full()
        .min_w(px(0.0))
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
    let mut fact = entry_facts(data, entry);
    if fact.is_empty() {
        fact = "游戏资料".into();
    }
    (display_name(data, entry), fact)
}

fn card(
    data: &Data,
    images: Option<&ImageCache>,
    entry: EntryRef,
    open: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let (name, fact) = entry_summary(data, entry);
    let slug = data.slug(entry);
    let title = item_title(name.clone())
        .number_of_lines(2u32)
        .text_overflow(nsh_core::EllipsizeMode::Tail)
        .whitespace_normal()
        .min_w(px(0.0))
        .test_id(&format!(
            "encyclopedia-title-{}-{slug}",
            entry.category().key()
        ))
        .tooltip(styled_tooltip(
            StyledTooltipProps::new(Placement::Top),
            name.clone(),
        ));
    let mut card = card_surface()
        .test_id(&format!(
            "encyclopedia-card-{}-{slug}",
            entry.category().key()
        ))
        .overflow_hidden()
        .gap_3()
        .p_3()
        .role(AccessibilityRole::Button)
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .items_start()
                .gap_3()
                .child(image_slot(data, images, entry, CARD_IMAGE_SIZE))
                .child(
                    view().flex_1().min_w(px(0.0)).gap_1().child(title).child(
                        view()
                            .test_id(&format!(
                                "encyclopedia-meta-{}-{slug}",
                                entry.category().key()
                            ))
                            .w_full()
                            .min_w(px(0.0))
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(rarity_badge(data, entry))
                            .child(meta_text(fact).tabular_nums().min_w(px(0.0))),
                    ),
                ),
        );
    let blurb = player_blurb(&blurb(data, entry));
    if !blurb.is_empty() {
        let blurb_view = meta_text(excerpt(&blurb, 52))
            .min_w(px(0.0))
            .test_id(&format!(
                "encyclopedia-blurb-{}-{slug}",
                entry.category().key()
            ));
        card = card.child(if blurb.chars().count() > 52 {
            blurb_view.tooltip(styled_tooltip(
                StyledTooltipProps::new(Placement::Top),
                blurb.clone(),
            ))
        } else {
            blurb_view
        });
    }
    register_button(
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
    data: &Arc<Data>,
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
            .child(item_title(format!("没有找到与「{query}」相关的资料")))
            .child(muted_text(
                "可以换个中文名称、称号、材料或效果关键词再试一次。",
            ));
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
            muted_text(format!("跨类别命中 {total} 条（{summary}）"))
                .tabular_nums()
                .test_id("encyclopedia-search-summary"),
        )
        .children(
            groups
                .iter()
                .enumerate()
                .filter(|(_, entries)| !entries.is_empty())
                .map(|(index, entries)| search_group(data, images, Tab::ALL[index], entries, open)),
        )
}

/// One search result group. The first page stays eager so its links keep
/// their per-entry test ids; expanding virtualizes every hit so the group can
/// no longer truncate at a fixed eight entries without mounting them all.
fn search_group(
    data: &Arc<Data>,
    images: Option<&ImageCache>,
    tab: Tab,
    entries: &[EntryRef],
    open: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let shown = entries.len().min(PAGE_SIZE);
    let expanded = signal(false);
    let entries: Rc<Vec<EntryRef>> = Rc::new(entries.to_vec());
    let mut group = card_surface()
        .test_id(&format!("encyclopedia-search-group-{}", tab.key()))
        .gap_1()
        .p_3()
        .child(card_heading(format!("{} · {} 项", tab.label(), entries.len())).tabular_nums());
    // Above the rows, so collapsing a long expanded group stays in reach.
    if entries.len() > shown {
        let total = entries.len();
        group = group.child(dynamic(move || {
            let label = if expanded.get() {
                "收起搜索结果".to_owned()
            } else {
                format!("查看全部 {total} 条")
            };
            action_button(label, move || expanded.update(|open| *open = !*open))
                .test_id(&format!("encyclopedia-search-expand-{}", tab.key()))
                .h(px(32.0))
        }));
    }
    group.child(dynamic({
        let entries = entries.clone();
        let data = data.clone();
        let images = images.cloned();
        let open = open.clone();
        move || {
            if expanded.get() {
                search_result_list(data.clone(), images.clone(), entries.clone(), open.clone())
                    .into_element()
            } else {
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .gap_1()
                    .children(entries[..shown].iter().map(|&entry| {
                        search_row_item(&data, images.as_ref(), entry, &open).into_element()
                    }))
                    .into_element()
            }
        }
    }))
}

/// Every hit of one group, virtualized against the page scroll: only the rows
/// near the viewport exist, so a broad query mounts a bounded number of
/// `KeyboardFocus` stops.
fn search_result_list(
    data: Arc<Data>,
    images: Option<ImageCache>,
    entries: Rc<Vec<EntryRef>>,
    open: Rc<dyn Fn(EntryRef)>,
) -> List {
    list(entries.len(), move |at| {
        let entry = computed({
            let entries = entries.clone();
            move || entries.get(at.index()).copied()
        });
        let data = data.clone();
        let images = images.clone();
        let open = open.clone();
        dynamic(move || {
            entry.with(|entry| {
                entry.map(|entry| search_row_item(&data, images.as_ref(), entry, &open))
            })
        })
    })
    .estimated_item_size(px(52.0))
    .row_gap(px(4.0))
    .w_full()
    .viewport(ListViewport::Parent)
    .test_id("encyclopedia-search-rows")
}

fn search_row_item(
    data: &Data,
    images: Option<&ImageCache>,
    entry: EntryRef,
    open: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let (name, fact) = entry_summary(data, entry);
    let row = view()
        .test_id(&format!(
            "encyclopedia-result-{}-{}",
            entry.category().key(),
            data.slug(entry)
        ))
        .flex_row()
        .items_center()
        .gap_2()
        .py_2()
        .role(AccessibilityRole::Button)
        .child(image_slot(data, images, entry, ROW_IMAGE_SIZE))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap_1()
                .child(
                    item_title(name.clone())
                        .number_of_lines(2u32)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .whitespace_normal()
                        .min_w(px(0.0))
                        .tooltip(styled_tooltip(
                            StyledTooltipProps::new(Placement::Top),
                            name,
                        )),
                )
                .child(
                    meta_text(format!("{} · {}", entry.category().label(), fact))
                        .tabular_nums()
                        .min_w(px(0.0)),
                ),
        );
    register_button(
        row,
        Rc::new({
            let open = open.clone();
            move || open(entry)
        }),
        None,
    )
    .0
}

fn filter_toggle(browse: Browse) -> View {
    let open = browse.filter_open;
    action_button("筛选", move || open.update(|value| *value = !*value))
        .test_id("encyclopedia-filter-toggle")
        .h(px(36.0))
        .flex_row()
        .items_center()
        .gap_2()
        .accessibility_state(move || AccessibilityState {
            expanded: Some(open.get()),
            ..Default::default()
        })
        .child(when(
            move || open.get(),
            || icon_svg(icons::CHEVRON_UP, IconSize::Small).text_color(MUTED_INK),
        ))
        .child(when(
            move || !open.get(),
            || icon_svg(icons::CHEVRON_DOWN, IconSize::Small).text_color(MUTED_INK),
        ))
}

fn selected_filter_summary(data: &Data, tab: Tab, selected: &Filters) -> Vec<String> {
    filter_groups(data, tab)
        .into_iter()
        .filter_map(|group| {
            let value = selected.get(group.field)?;
            let label = group
                .options
                .iter()
                .find(|option| option.value == value)
                .map_or(value, |option| option.label.as_str());
            Some(format!("{} · {}", group.label, label))
        })
        .collect()
}

fn selected_filter_summary_row(summary: Vec<String>, browse: Browse) -> View {
    view()
        .test_id("encyclopedia-filter-summary")
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(meta_text("已选条件"))
        .children(
            summary
                .into_iter()
                .map(|text| quiet_badge(text).into_element()),
        )
        .child(
            action_button("清除筛选", move || {
                browse.filters.set(Filters::default());
                browse.page.reset();
            })
            .test_id("encyclopedia-filter-clear")
            .h(px(28.0))
            .px_2()
            .py_1(),
        )
}

fn filter_panel(data: &Data, tab: Tab, browse: Browse) -> View {
    card_surface()
        .test_id("encyclopedia-filters")
        .w_full()
        .min_w(px(0.0))
        .gap_2()
        .p_3()
        .children(filter_groups(data, tab).into_iter().map(|group| {
            let field = group.field;
            view()
                .test_id(group.test_id)
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(meta_text(group.label))
                .child(filter_chip(field, None, "全部".into(), browse))
                .children(
                    group
                        .options
                        .into_iter()
                        .map(|option| filter_chip(field, Some(option.value), option.label, browse)),
                )
                .into_element()
        }))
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
        browse.page.reset();
    })
    .h(px(28.0))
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

fn pagination(browse: Browse, window: PageWindow, total: usize, unit: &'static str) -> View {
    card_surface()
        .test_id("encyclopedia-pagination")
        .p_3()
        .child(pager(
            &PagerProps::new(window)
                .id_prefix("encyclopedia")
                .status_text(format!("共 {total} {unit} · {}", page_status_text(window)))
                .status_test_id("encyclopedia-page-status")
                .layout(PagerLayout::Split),
            move |target| browse.page.set(target),
        ))
}

fn filtered_entries(data: &Data, tab: Tab, filters: &Filters) -> Vec<EntryRef> {
    let mut entries = data
        .entries(tab.category())
        .iter()
        .copied()
        .filter(|&entry| entry_matches(data, entry, tab, filters))
        .collect::<Vec<_>>();
    entries.sort_by_key(|&entry| data.slug(entry));
    entries
}

fn entry_matches(data: &Data, entry: EntryRef, tab: Tab, filters: &Filters) -> bool {
    let rarity = || rarity_matches(data, entry, filters.get(Field::Rarity));
    match tab {
        Tab::Characters => data.character(entry).is_some_and(|character| {
            element_matches(character, filters.get(Field::Element))
                && weapon_matches(character.weapon_type, filters.get(Field::Weapon))
                && rarity()
        }),
        Tab::Weapons => data.weapon(entry).is_some_and(|weapon| {
            weapon_matches(weapon.weapon_type, filters.get(Field::Weapon)) && rarity()
        }),
        Tab::Artifacts | Tab::Materials => rarity(),
        Tab::Domains => data.domain(entry).is_some_and(|domain| {
            text_matches(
                Some(domain_type_label(domain.domain_type)),
                filters.get(Field::Kind),
            )
        }),
        Tab::Enemies => data.enemy(entry).is_some_and(|enemy| {
            text_matches(Some(enemy.category.as_str()), filters.get(Field::Kind))
        }),
        Tab::Foods => data.food(entry).is_some_and(|food| {
            rarity() && text_matches(Some(food.filter_text.as_str()), filters.get(Field::Kind))
        }),
        Tab::Crafts | Tab::Achievements => true,
    }
}

fn element_matches(character: &Character, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| {
        character
            .element
            .map(element_label)
            .is_some_and(|label| label == wanted)
    })
}

fn weapon_matches(weapon_type: super::entities::WeaponType, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| weapon_type_label(weapon_type) == wanted)
}

fn text_matches(actual: Option<&str>, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| actual == Some(wanted))
}

fn rarity_matches(data: &Data, entry: EntryRef, wanted: Option<&str>) -> bool {
    let wanted = wanted.and_then(|value| value.parse::<u8>().ok());
    wanted.is_none_or(|wanted| entry_rarities(data, entry).contains(&wanted))
}

fn grouped_search(data: &Data, query: &str) -> [Vec<EntryRef>; TAB_COUNT] {
    let mut groups: [Vec<EntryRef>; TAB_COUNT] = std::array::from_fn(|_| Vec::new());
    for entry in data.search(query) {
        let tab = match entry.category() {
            Category::Characters => Tab::Characters,
            Category::Weapons => Tab::Weapons,
            Category::ArtifactSets => Tab::Artifacts,
            Category::Materials => Tab::Materials,
            Category::Domains => Tab::Domains,
            Category::Enemies => Tab::Enemies,
            Category::Foods => Tab::Foods,
            Category::Crafts => Tab::Crafts,
            Category::Achievements | Category::AchievementGroups => Tab::Achievements,
        };
        groups[tab.index()].push(entry);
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
                    data.catalog()
                        .characters
                        .iter()
                        .filter_map(|character| character.element.map(element_label))
                        .map(str::to_owned)
                        .collect(),
                    &ELEMENT_ORDER,
                ),
            ),
            text_group(
                Field::Weapon,
                "武器",
                "encyclopedia-filter-weapon",
                ordered(
                    data.catalog()
                        .characters
                        .iter()
                        .map(|character| weapon_type_label(character.weapon_type).to_owned())
                        .collect(),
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
                    data.catalog()
                        .weapons
                        .iter()
                        .map(|weapon| weapon_type_label(weapon.weapon_type).to_owned())
                        .collect(),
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
            data.catalog()
                .domains
                .iter()
                .map(|domain| domain_type_label(domain.domain_type).to_owned())
                .collect::<Vec<_>>(),
        )],
        Tab::Enemies => vec![text_group(
            Field::Kind,
            "分类",
            "encyclopedia-filter-kind",
            data.catalog()
                .enemies
                .iter()
                .map(|enemy| enemy.category.clone())
                .collect::<Vec<_>>(),
        )],
        Tab::Foods => vec![
            rarity_group(data, tab.category(), "encyclopedia-filter-rarity"),
            text_group(
                Field::Kind,
                "类型",
                "encyclopedia-filter-kind",
                data.catalog()
                    .foods
                    .iter()
                    .map(|food| food.filter_text.clone())
                    .collect::<Vec<_>>(),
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
            .collect::<Vec<_>>(),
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
            .collect::<Vec<_>>(),
    }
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
        rarities.extend(entry_rarities(data, *entry));
    }
    rarities.into_iter().rev().collect()
}

fn entry_rarities(data: &Data, entry: EntryRef) -> Vec<u8> {
    match entry.category() {
        Category::ArtifactSets => data
            .artifact_set(entry)
            .map_or_default(|set| set.rarities.iter().map(|rarity| rarity.value()).collect()),
        _ => data
            .rarity(entry)
            .map_or_default(|rarity| vec![rarity.value()]),
    }
}

fn display_name(data: &Data, entry: EntryRef) -> String {
    let name = data.name(entry);
    let title = data
        .character(entry)
        .map_or_default(|character| character.title.trim());
    if title.is_empty() || title == name {
        name.to_owned()
    } else {
        format!("{name} · {title}")
    }
}

fn entry_facts(data: &Data, entry: EntryRef) -> String {
    let mut parts = Vec::new();
    match entry.category() {
        Category::Characters => {
            if let Some(character) = data.character(entry) {
                push_rarity(&mut parts, &[character.rarity.value()]);
                if let Some(element) = character.element {
                    parts.push(element_label(element).to_owned());
                }
                parts.push(weapon_type_label(character.weapon_type).to_owned());
                push_readable(&mut parts, character.region.as_str());
            }
        }
        Category::Weapons => {
            if let Some(weapon) = data.weapon(entry) {
                push_rarity(&mut parts, &[weapon.rarity.value()]);
                parts.push(weapon_type_label(weapon.weapon_type).to_owned());
                if let Some(stat) = weapon.secondary_stat {
                    let value = weapon.secondary_stat_text.as_deref().unwrap_or_default();
                    if readable(value) {
                        parts.push(format!("{} {value}", stat_label(stat)));
                    } else {
                        parts.push(stat_label(stat).to_owned());
                    }
                }
            }
        }
        Category::ArtifactSets => {
            if let Some(set) = data.artifact_set(entry) {
                push_rarity(
                    &mut parts,
                    &set.rarities
                        .iter()
                        .map(|rarity| rarity.value())
                        .collect::<Vec<_>>(),
                );
            }
            parts.push("圣遗物套装".into());
        }
        Category::Materials => {
            if let Some(material) = data.material(entry) {
                push_rarity(&mut parts, &[material.rarity.value()]);
                push_readable(&mut parts, material.category_text.as_str());
            }
        }
        Category::Domains => {
            if let Some(domain) = data.domain(entry) {
                push_readable(&mut parts, domain.region.as_str());
                parts.push(domain_type_label(domain.domain_type).to_owned());
                parts.push(format!("推荐等级 {}", domain.recommended_level));
            }
        }
        Category::Enemies => {
            if let Some(enemy) = data.enemy(entry) {
                push_readable(&mut parts, enemy.category.as_str());
                parts.push(enemy_type_label(enemy.enemy_type).to_owned());
            }
        }
        Category::Foods => {
            if let Some(food) = data.food(entry) {
                push_rarity(&mut parts, &[food.rarity.value()]);
                push_readable(&mut parts, food.filter_text.as_str());
            }
        }
        Category::Crafts => {
            if let Some(craft) = data.craft(entry) {
                push_readable(&mut parts, craft.filter.as_str());
                parts.push(format!("消耗 {} 摩拉", craft.mora_cost));
            }
        }
        Category::Achievements => {
            if let Some(achievement) = data.achievement(entry) {
                if let Some(group) = data.by_internal_id(
                    Category::AchievementGroups,
                    i64::from(achievement.group.get()),
                ) {
                    parts.push(data.name(group).to_owned());
                }
                parts.push(format!("{} 原石", achievement.reward));
                if achievement.hidden {
                    parts.push("隐藏成就".into());
                }
                push_readable(&mut parts, achievement.version.as_str());
            }
        }
        Category::AchievementGroups => {
            if let Some(group) = data.achievement_group(entry) {
                parts.push("成就合辑".into());
                if let Some(reward) = &group.reward {
                    parts.push(format!("奖励 {}", reward.name));
                }
            }
        }
    }
    parts.join(" · ")
}

fn push_readable(parts: &mut Vec<String>, value: &str) {
    if readable(value) {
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

fn push_rarity(parts: &mut Vec<String>, rarities: &[u8]) {
    if rarities.is_empty() {
        return;
    }
    let values = rarities
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join(" / ");
    parts.push(format!("{values} 星"));
}

fn blurb(data: &Data, entry: EntryRef) -> String {
    match entry.category() {
        Category::Characters => data
            .character(entry)
            .map_or_default(|character| character.description.clone()),
        Category::Weapons => data.weapon(entry).map_or_else(String::new, |weapon| {
            weapon.refinements.first().map_or_else(
                || weapon.description.clone(),
                |passive| passive.description.clone(),
            )
        }),
        Category::ArtifactSets => data.artifact_set(entry).map_or_else(String::new, |set| {
            set.two_piece_effect
                .clone()
                .or_else(|| set.four_piece_effect.clone())
                .unwrap_or_default()
        }),
        Category::Materials => data
            .material(entry)
            .map_or_default(|material| material.description.clone()),
        Category::Domains => data
            .domain(entry)
            .map_or_default(|domain| domain.description.clone()),
        Category::Enemies => data
            .enemy(entry)
            .map_or_default(|enemy| enemy.description.clone()),
        Category::Achievements => data
            .achievement(entry)
            .map_or_default(|achievement| achievement.description.clone()),
        Category::AchievementGroups => data
            .achievement_group(entry)
            .and_then(|group| group.reward.as_ref().map(|reward| reward.name.clone()))
            .unwrap_or_default(),
        Category::Foods => data.food(entry).map_or_else(String::new, |food| {
            if food.effect.trim().is_empty() {
                food.description.clone()
            } else {
                food.effect.clone()
            }
        }),
        Category::Crafts => data.craft(entry).map_or_default(recipe_text),
    }
}

fn recipe_text(craft: &Craft) -> String {
    let names = craft
        .recipe
        .iter()
        .map(|item| format!("{} ×{}", item.item.name, item.quantity))
        .collect::<Vec<_>>();
    if names.is_empty() {
        String::new()
    } else {
        format!("配方：{}", names.join("、"))
    }
}

fn player_blurb(text: &str) -> String {
    if text.contains('{') || text.contains('}') || text.contains("NaN") || text.contains("null") {
        return String::new();
    }
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        output.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        rest = &rest[start + end + 1..];
    }
    output.push_str(rest);
    output.replace("\\n", " ")
}

fn excerpt(text: &str, limit: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut result = flat.chars().take(limit).collect::<String>();
    if flat.chars().count() > limit {
        result.push('…');
    }
    result
}

fn image_slot(data: &Data, images: Option<&ImageCache>, entry: EntryRef, size: f32) -> View {
    let cached = signal(None::<ImageSrc>);
    if let (Some(cache), Some(url)) = (images, image_url(data, entry)) {
        let cache = cache.clone();
        let placeholder = placeholder(data, entry);
        spawn(async move {
            if let Some(path) = cache.load(&url, placeholder).await.cached_path() {
                cached.set(Some(ImageSrc::from(path.to_string_lossy().into_owned())));
            }
        });
    }
    let category = entry.category();
    let placeholder_id = format!(
        "encyclopedia-image-placeholder-{}-{}",
        category.key(),
        data.slug(entry)
    );
    let icon_size = if size >= CARD_IMAGE_SIZE {
        IconSize::Large
    } else if size >= 40.0 {
        IconSize::Medium
    } else {
        IconSize::Small
    };
    view().flex_shrink(0.0).child(dynamic(move || {
        if let Some(src) = cached.get() {
            image(src)
                .w(px(size))
                .h(px(size))
                .rounded(px(6.0))
                .overflow_hidden()
                .into_element()
        } else {
            view()
                .test_id(&placeholder_id)
                .w(px(size))
                .h(px(size))
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .bg(CONTROL)
                .border_1()
                .border_color(BORDER)
                .child(
                    icon_svg(placeholder_icon(category), icon_size)
                        .flex_shrink_0()
                        .text_color(MUTED_INK),
                )
                .into_element()
        }
    }))
}

/// Returns the neutral Lucide icon shown when an entry image is unavailable.
const fn placeholder_icon(category: Category) -> &'static str {
    match category {
        Category::Characters => icons::USER,
        Category::Weapons => icons::STAR,
        Category::ArtifactSets => icons::LAYERS,
        Category::Materials => icons::PACKAGE,
        Category::Domains => icons::COMPASS,
        Category::Enemies => icons::ALERT_TRIANGLE,
        Category::Foods => icons::HEART,
        Category::Crafts => icons::SPARKLES,
        Category::Achievements | Category::AchievementGroups => icons::TROPHY,
    }
}

fn placeholder(data: &Data, entry: EntryRef) -> Placeholder {
    let mut placeholder = Placeholder::new(image_category(entry.category()));
    if let Some(rarity) = entry_rarities(data, entry).into_iter().max() {
        placeholder = placeholder.with_rarity(rarity);
    }
    if let Some(element) = image_element(data, entry) {
        placeholder = placeholder.with_element(element);
    }
    placeholder
}

const fn image_category(category: Category) -> ImageCategory {
    match category {
        Category::Characters => ImageCategory::Character,
        Category::Weapons => ImageCategory::Weapon,
        Category::ArtifactSets => ImageCategory::Artifact,
        Category::Materials => ImageCategory::Material,
        Category::Domains => ImageCategory::Domain,
        Category::Enemies => ImageCategory::Enemy,
        Category::Foods => ImageCategory::Food,
        Category::Crafts => ImageCategory::Craft,
        Category::Achievements | Category::AchievementGroups => ImageCategory::Achievement,
    }
}

fn image_element(data: &Data, entry: EntryRef) -> Option<ImageElement> {
    Some(match data.character(entry)?.element? {
        super::entities::Element::Pyro => ImageElement::Pyro,
        super::entities::Element::Hydro => ImageElement::Hydro,
        super::entities::Element::Anemo => ImageElement::Anemo,
        super::entities::Element::Electro => ImageElement::Electro,
        super::entities::Element::Dendro => ImageElement::Dendro,
        super::entities::Element::Cryo => ImageElement::Cryo,
        super::entities::Element::Geo => ImageElement::Geo,
    })
}

fn image_url(data: &Data, entry: EntryRef) -> Option<String> {
    let icon = match entry.category() {
        Category::Characters => data.character(entry).map(|item| &item.icon),
        Category::Weapons => data.weapon(entry).map(|item| &item.icon),
        Category::ArtifactSets => data.artifact_set(entry).map(|item| &item.icon),
        Category::Materials => data.material(entry).map(|item| &item.icon),
        Category::Domains => data.domain(entry).map(|item| &item.icon),
        Category::Enemies => data.enemy(entry).map(|item| &item.icon),
        Category::Achievements => data.achievement(entry).map(|item| &item.icon),
        Category::AchievementGroups => data.achievement_group(entry).map(|item| &item.icon),
        Category::Foods => data.food(entry).map(|item| &item.icon),
        Category::Crafts => data.craft(entry).map(|item| &item.icon),
    }?;
    if let Some(url) = icon
        .icon_url
        .as_deref()
        .map(str::trim)
        .filter(|url| !url.is_empty())
    {
        return url.starts_with("https://").then(|| url.to_owned());
    }
    official_icon_url(entry.category(), &icon.icon_name)
}

/// Builds the official game-record CDN URL for a typed icon asset name.
///
/// The published 7.2 pack carries `iconName` but leaves `iconUrl` empty, so
/// character, weapon, and artifact-set slots derive their trusted HTTPS URL
/// instead of falling back to the inline SVG placeholder for every entry.
pub(crate) fn official_icon_url(category: Category, icon_name: &str) -> Option<String> {
    const ORIGIN: &str = "https://upload-os-bbs.mihoyo.com/game_record/genshin";
    let icon_name = icon_name.trim();
    if icon_name.is_empty()
        || !icon_name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return None;
    }
    let folder = match category {
        Category::Characters => "character_icon",
        Category::Weapons | Category::ArtifactSets => "equip",
        _ => return None,
    };
    Some(format!("{ORIGIN}/{folder}/{icon_name}.png"))
}

fn rarity_badge(data: &Data, entry: EntryRef) -> View {
    let Some(rarity) = entry_rarities(data, entry).into_iter().max() else {
        return view();
    };
    let tone = match rarity {
        5 => BadgeTone::RarityFive,
        4 => BadgeTone::RarityFour,
        _ => BadgeTone::RarityOther,
    };
    pill_badge(format!("{rarity} 星"), tone)
}

/// Returns the player-facing Chinese element label.
pub(crate) const fn element_label(element: super::entities::Element) -> &'static str {
    match element {
        super::entities::Element::Pyro => "火",
        super::entities::Element::Hydro => "水",
        super::entities::Element::Anemo => "风",
        super::entities::Element::Electro => "雷",
        super::entities::Element::Dendro => "草",
        super::entities::Element::Cryo => "冰",
        super::entities::Element::Geo => "岩",
    }
}

/// Returns the player-facing Chinese weapon class label.
pub(crate) const fn weapon_type_label(weapon_type: super::entities::WeaponType) -> &'static str {
    match weapon_type {
        super::entities::WeaponType::Sword => "单手剑",
        super::entities::WeaponType::Claymore => "双手剑",
        super::entities::WeaponType::Polearm => "长柄武器",
        super::entities::WeaponType::Bow => "弓",
        super::entities::WeaponType::Catalyst => "法器",
    }
}

/// Returns the player-facing Chinese domain family label.
pub(crate) const fn domain_type_label(domain_type: super::entities::DomainType) -> &'static str {
    match domain_type {
        super::entities::DomainType::Artifact => "圣遗物秘境",
        super::entities::DomainType::CharacterTalent => "天赋秘境",
        super::entities::DomainType::WeaponAscension => "武器突破秘境",
    }
}

/// Returns the player-facing Chinese enemy class label.
pub(crate) const fn enemy_type_label(enemy_type: super::entities::EnemyType) -> &'static str {
    match enemy_type {
        super::entities::EnemyType::Common => "普通",
        super::entities::EnemyType::Elite => "精英",
        super::entities::EnemyType::Boss => "首领",
    }
}

/// Returns the player-facing Chinese stat label.
pub(crate) const fn stat_label(stat: StatKey) -> &'static str {
    match stat {
        StatKey::Hp | StatKey::HpPercent => "生命值",
        StatKey::Atk | StatKey::AtkPercent => "攻击力",
        StatKey::Def | StatKey::DefPercent => "防御力",
        StatKey::ElementalMastery => "元素精通",
        StatKey::EnergyRecharge => "元素充能效率",
        StatKey::CritRate => "暴击率",
        StatKey::CritDamage => "暴击伤害",
        StatKey::HealingBonus => "治疗加成",
        StatKey::PhysicalDamageBonus => "物理伤害加成",
        StatKey::AnemoDamageBonus => "风元素伤害加成",
        StatKey::GeoDamageBonus => "岩元素伤害加成",
        StatKey::ElectroDamageBonus => "雷元素伤害加成",
        StatKey::HydroDamageBonus => "水元素伤害加成",
        StatKey::PyroDamageBonus => "火元素伤害加成",
        StatKey::CryoDamageBonus => "冰元素伤害加成",
        StatKey::DendroDamageBonus => "草元素伤害加成",
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests;
