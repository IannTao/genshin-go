use super::{archive::Record, store};
use crate::encyclopedia::{Data, Encyclopedia};
use crate::error_text::{Notice, danger, notice_banner};
use crate::profile::Profile;
use genshin_go_ui::components::{
    BadgeTone, ConfirmDialogProps, IconSize, StyledTooltipProps, TooltipOffset, button,
    card_surface, confirm_dialog, empty_state, icon_svg, pill_badge, primary_button, progress_bar,
    selectable_button, styled_input, styled_tooltip,
};
use genshin_go_ui::icons;
use genshin_go_ui::keyboard::{
    FocusHandle, register_button, register_button_with_handle, restore_focus,
};
use genshin_go_ui::spacing::RADIUS_INDICATOR;
use genshin_go_ui::tokens::{
    ACCENT, BORDER, CARD, CATEGORY_PALETTE, CONTROL, INK, MUTED_INK, NAV_ACTIVE_BG, NAV_ACTIVE_INK,
    SOLID_BADGE_INK,
};
use genshin_go_ui::typography::{body_text, card_heading, control_text, detail_title, meta_text};
use nsh_core::prelude::*;
use nsh_core::{AccessibilityState, Checked};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

const PAGE_SIZE: usize = 30;
/// Collections a sidebar or narrow selector mounts at once. The catalog ships
/// 75+ collections, so both are paged instead of mounting every button and its
/// keyboard focus stop together (issue #185).
const COLLECTION_PAGE_SIZE: usize = 20;
const SIDEBAR_MAX_HEIGHT: f32 = 520.0;

struct Catalog {
    version: String,
    categories: Vec<CatalogCategory>,
    entries: Vec<CatalogEntry>,
}

#[derive(Clone)]
struct CatalogCategory {
    id: u32,
    name: String,
}

#[derive(Clone)]
struct CatalogEntry {
    id: u32,
    title: String,
    description: String,
    category: u32,
    version: String,
    reward: u32,
    hidden: bool,
    stage: Option<Stage>,
}

#[derive(Clone, Copy)]
struct Stage {
    first_id: u32,
    number: u32,
    target: u32,
}

impl Catalog {
    fn from_encyclopedia(data: &Data) -> Result<Self, String> {
        let catalog = data.catalog();
        let mut groups = BTreeMap::<u32, usize>::new();
        for achievement in &catalog.achievements {
            *groups.entry(achievement.stage.first_id).or_default() += 1;
        }
        let mut categories = catalog
            .achievement_groups
            .iter()
            .map(|group| {
                Ok((
                    u64::from(group.sort_order),
                    CatalogCategory {
                        id: group.id.get(),
                        name: group.name.clone(),
                    },
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        categories.sort_by_key(|(order, category)| (*order, category.id));
        let mut entries = catalog
            .achievements
            .iter()
            .map(|achievement| {
                let multi_stage = groups
                    .get(&achievement.stage.first_id)
                    .is_some_and(|count| *count > 1);
                Ok((
                    u64::from(achievement.sort_order),
                    CatalogEntry {
                        id: achievement.id.get(),
                        title: achievement.title.clone(),
                        description: achievement
                            .description
                            .replace("{param0}", &achievement.stage.target.to_string()),
                        category: achievement.group.get(),
                        version: achievement.version.clone(),
                        reward: achievement.reward,
                        hidden: achievement.hidden,
                        stage: multi_stage.then_some(Stage {
                            first_id: achievement.stage.first_id,
                            number: achievement.stage.number,
                            target: achievement.stage.target,
                        }),
                    },
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        entries.sort_by_key(|(order, entry)| {
            (
                *order,
                entry.stage.map_or(0, |stage| stage.number),
                entry.id,
            )
        });
        Ok(Self {
            version: data.game_version().to_owned(),
            categories: categories
                .into_iter()
                .map(|(_, category)| category)
                .collect(),
            entries: entries.into_iter().map(|(_, entry)| entry).collect(),
        })
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Category {
    #[default]
    All,
    Catalog(u32),
    Outside,
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Filters {
    category: Category,
    version: Option<Rc<str>>,
    completed: Option<bool>,
    hidden_only: bool,
}

struct SearchQuery {
    text: String,
    id: Option<u32>,
}

#[derive(Clone, Copy)]
struct Browse {
    query: Signal<String>,
    filters: Signal<Filters>,
    version_open: Signal<bool>,
    selector_open: Signal<bool>,
    position: Signal<(String, usize)>,
    sidebar_page: Signal<usize>,
    selector_page: Signal<usize>,
    batch_refocus: Signal<bool>,
}

impl Browse {
    fn change(self, update: impl FnOnce(&mut Filters)) {
        self.filters.update(update);
        self.position.set((String::new(), 0));
        self.version_open.set(false);
        self.selector_open.set(false);
    }

    fn search(self) -> SearchQuery {
        let text = self.query.get().trim().to_owned();
        let id = text.parse().ok();
        SearchQuery { text, id }
    }

    fn search_input(self, profile: Signal<Profile>) -> impl IntoElement {
        use nsh_core::element::Styled;

        let no_uid = computed(move || profile.get().active_uid.is_none());
        styled_input()
            .test_id("achievement-search")
            .label("搜索成就名称、描述或 ID")
            .placeholder("搜索成就名称、描述或 ID")
            .style_when(move || no_uid.get(), Styled::hidden)
            .value(move || self.query.get())
            .on_change(move |value: &str| {
                self.query.set(value.to_owned());
                self.position.set((String::new(), 0));
                self.sidebar_page.set(0);
                self.selector_page.set(0);
            })
    }
}

#[derive(Clone)]
struct UidProgress {
    db: crate::local_db::LocalDb,
    uid: String,
    message: Signal<Option<(String, Notice)>>,
    revision: Signal<u64>,
}

impl UidProgress {
    fn save(&self, changes: &[(u32, bool)]) {
        let result = match changes {
            [(id, completed)] => store::set_completion(&self.db, &self.uid, *id, *completed),
            _ => store::set_completions(&self.db, &self.uid, changes),
        };
        self.finish_save(result);
    }

    fn save_batch(&self, changes: &[(u32, bool)]) {
        // Batch confirmation always takes the all-or-nothing store path, even
        // when a collection happens to contain a single achievement.
        self.finish_save(store::set_completions(&self.db, &self.uid, changes));
    }

    fn finish_save(&self, result: Result<(), String>) {
        match result {
            Ok(()) => {
                self.message.set(None);
                self.revision.update(|value| *value += 1);
            }
            Err(error) => self.notify(danger(format!("保存成就失败：{error}"))),
        }
    }

    fn notify(&self, notice: Notice) {
        self.message.set(Some((self.uid.clone(), notice)));
    }
}

pub(super) struct Context {
    pub(super) db: crate::local_db::LocalDb,
    pub(super) profile: Signal<Profile>,
    pub(super) revision: Signal<u64>,
    pub(super) is_narrow: Rc<dyn Fn() -> bool>,
    pub(super) message: Signal<Option<(String, Notice)>>,
    pub(super) open_profile: Rc<dyn Fn()>,
    pub(super) encyclopedia: Option<Encyclopedia>,
}

#[expect(
    clippy::too_many_lines,
    reason = "one page keeps its catalog, progress store, filter and batch wiring together"
)]
pub(super) fn section(context: Context) -> View {
    let Context {
        db,
        profile,
        revision,
        is_narrow,
        message,
        open_profile,
        encyclopedia,
    } = context;
    let catalog = encyclopedia
        .as_ref()
        .and_then(|encyclopedia| encyclopedia.data().ok())
        .map(|data| Catalog::from_encyclopedia(&data).map(Rc::new))
        .transpose();
    let browse = Browse {
        query: signal(String::new()),
        filters: signal(Filters::default()),
        version_open: signal(false),
        selector_open: signal(false),
        position: signal((String::new(), 0)),
        sidebar_page: signal(0_usize),
        selector_page: signal(0_usize),
        batch_refocus: signal(false),
    };
    let batch: Signal<Option<Rc<Batch>>> = signal(None);
    let batch_handle: Rc<Cell<Option<FocusHandle>>> = Rc::new(Cell::new(None));

    view().gap_3().child(dynamic(move || {
        revision.get();
        let Some(uid) = profile.get().active_uid else {
            let open_profile = open_profile.clone();
            return empty_state(
                "请在角色资料中创建或选择游戏 UID",
                "选择游戏 UID 后，才能查看并记录该 UID 的成就进度。",
                Some(primary_button("前往角色资料", move || open_profile())),
            )
            .test_id("achievements-empty-state");
        };
        let catalog = match &catalog {
            Ok(Some(catalog)) => catalog.clone(),
            Ok(None) => {
                return view().child(notice_banner(&Notice::warning(
                    "游戏资料包暂不可用，无法读取成就数据",
                )));
            }
            Err(error) => {
                return view().child(notice_banner(&danger(format!("无法读取成就数据：{error}"))));
            }
        };
        let records = match store::records(&db, &uid) {
            Ok(records) => records,
            Err(error) => return view().child(notice_banner(&danger(error))),
        };
        let has_records = !records.is_empty();
        let progress = Rc::new(UidProgress {
            db: db.clone(),
            uid: uid.clone(),
            message,
            revision,
        });
        let version = catalog.version.clone();
        let entries = Rc::new(Entries::new(catalog, records));
        // The filtered counts and the filtered groups need the same pass over
        // every achievement; compute them once per filter change instead of
        // scanning the whole table in both the filter bar and the list
        // (issue #185).
        let scope = computed({
            let entries = entries.clone();
            move || ScopeRef::build(&entries, &browse.filters.get(), &browse.search())
        });
        let workspace_state = WorkspaceState {
            entries,
            scope,
            profile,
            progress: progress.clone(),
            browse,
            is_narrow: is_narrow.clone(),
            batch,
            batch_handle: batch_handle.clone(),
        };
        let dialog_handle = batch_handle.clone();
        view()
            .gap_3()
            .child(
                control_text(format!("UID {uid} 的成就合辑"))
                    .tabular_nums()
                    .font_weight(FontWeight::BOLD),
            )
            .child(control_text(format!("成就目录 · 原神 {version}")).tabular_nums())
            .child((!has_records).then(|| {
                empty_state(
                    "暂无成就进度",
                    "下一步：点击成就右侧勾选框标记完成，或使用上方「导入 UIAF」导入已有进度。",
                    None,
                )
            }))
            .child(workspace(&workspace_state))
            .child(dynamic(move || {
                batch.get().map(|pending| {
                    batch_dialog(
                        progress.clone(),
                        batch,
                        browse,
                        &pending,
                        dialog_handle.get(),
                    )
                })
            }))
    }))
}

#[derive(Clone, PartialEq, Eq)]
struct Batch {
    name: String,
    completed: bool,
    targets: Vec<u32>,
}

fn batch_dialog(
    progress: Rc<UidProgress>,
    batch: Signal<Option<Rc<Batch>>>,
    browse: Browse,
    pending: &Rc<Batch>,
    restore_to: Option<FocusHandle>,
) -> nsh_core::element::Dialog {
    let action = if pending.completed {
        "全选本合辑"
    } else {
        "取消全选本合辑"
    };
    let explanation = if pending.completed {
        "已完成项的进度数值与完成时间会保留。"
    } else {
        "进度数值会保留，完成时间与来源将清除。"
    };
    let cancel_batch = batch;
    let confirm = pending.clone();
    let confirm_batch = batch;
    let confirm_progress = progress;
    confirm_dialog(
        ConfirmDialogProps {
            dialog_test_id: "achievement-batch-dialog",
            card_test_id: "achievement-batch-card",
            body_test_id: "achievement-batch-body",
            cancel_test_id: "achievement-batch-cancel",
            accept_test_id: "achievement-batch-confirm",
            title: format!("{action}？").into(),
            body: format!(
                "UID {} · 合辑「{}」将变更 {} 项成就。{explanation}",
                confirm_progress.uid,
                pending.name,
                pending.targets.len()
            )
            .into(),
            cancel_label: "取消".into(),
            accept_label: action.into(),
            destructive: !pending.completed,
            restore_to,
        },
        move || cancel_batch.set(None),
        move || {
            confirm_batch.set(None);
            browse.batch_refocus.set(true);
            let changes: Vec<_> = confirm
                .targets
                .iter()
                .copied()
                .map(|id| (id, confirm.completed))
                .collect();
            confirm_progress.save_batch(&changes);
        },
    )
}

#[derive(Clone)]
struct WorkspaceState {
    entries: Rc<Entries>,
    scope: Memo<ScopeRef>,
    profile: Signal<Profile>,
    progress: Rc<UidProgress>,
    browse: Browse,
    is_narrow: Rc<dyn Fn() -> bool>,
    batch: Signal<Option<Rc<Batch>>>,
    batch_handle: Rc<Cell<Option<FocusHandle>>>,
}

fn workspace(state: &WorkspaceState) -> View {
    let state = state.clone();
    view()
        .test_id("achievement-workspace")
        .gap_3()
        .child(dynamic(move || {
            let workspace = workspace_right(&state);
            if (state.is_narrow)() {
                view()
                    .gap_3()
                    .child(narrow_selector(&state.entries, state.browse))
                    .child(workspace)
            } else {
                view()
                    .flex_row()
                    .items_start()
                    .gap_3()
                    .child(collection_sidebar(&state.entries, state.browse))
                    .child(workspace)
            }
        }))
}

fn workspace_right(state: &WorkspaceState) -> View {
    let entries = state.entries.clone();
    let scope = state.scope;
    let progress = state.progress.clone();
    let browse = state.browse;
    let profile = state.profile;
    let batch = state.batch;
    let batch_handle = state.batch_handle.clone();
    view()
        .flex_1()
        .min_w(px(0.0))
        .gap_3()
        .child(dynamic({
            let entries = entries.clone();
            move || overview_card(&entries, browse)
        }))
        .child(
            card_surface()
                .test_id("achievement-filter-card")
                .p_3()
                .gap_2()
                .child(dynamic({
                    let entries = entries.clone();
                    move || filter_controls(&entries, scope, browse, batch, &batch_handle)
                }))
                .child(browse.search_input(profile))
                .child(dynamic({
                    let entries = entries.clone();
                    move || version_menu(&entries, browse)
                })),
        )
        .child(
            card_surface()
                .test_id("achievement-list-card")
                .p_3()
                .gap_2()
                .child(dynamic({
                    let entries = entries.clone();
                    let progress = progress.clone();
                    move || list_view(&entries, &progress, scope, browse)
                })),
        )
}

fn collection_badge(category: Category, name: &str, size: f32) -> View {
    let label = match category {
        Category::All => "全".to_owned(),
        Category::Outside => "外".to_owned(),
        Category::Catalog(_) => name
            .chars()
            .next()
            .map_or_else(|| "辑".to_owned(), |character| character.to_string()),
    };
    let color = match category {
        Category::All => CATEGORY_PALETTE[0],
        Category::Outside => CATEGORY_PALETTE[4],
        Category::Catalog(id) => CATEGORY_PALETTE[id as usize % CATEGORY_PALETTE.len()],
    };
    let badge_text = if size >= 40.0 {
        detail_title(label)
    } else {
        meta_text(label)
    };
    view()
        .w(px(size))
        .h(px(size))
        .rounded(px(RADIUS_INDICATOR))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .bg(color)
        .child(
            badge_text
                .font_weight(FontWeight::BOLD)
                .text_color(SOLID_BADGE_INK),
        )
}

fn category_name(entries: &Entries, category: Category) -> String {
    match category {
        Category::All => "全部成就".to_owned(),
        Category::Outside => "目录外成就".to_owned(),
        Category::Catalog(id) => entries
            .catalog
            .categories
            .iter()
            .find(|item| item.id == id)
            .map_or_else(|| "成就合辑".to_owned(), |item| item.name.clone()),
    }
}

fn catalog_categories(entries: &Entries) -> Vec<(Category, u32)> {
    entries
        .catalog
        .categories
        .iter()
        .map(|category| (Category::Catalog(category.id), category.id))
        .collect()
}

fn collection_label(entries: &Entries, category: Category) -> String {
    let stats = entries.stats(category);
    format!(
        "{} · 已完成 {}/{} · 原石 {}/{}",
        category_name(entries, category),
        stats.completed,
        stats.total,
        stats.earned_reward,
        stats.total_reward,
    )
}

fn collection_button(entries: &Entries, category: Category, browse: Browse, test_id: &str) -> View {
    let selected = move || browse.filters.get().category == category;
    let favorite = category_name(entries, category);
    let item = view()
        .test_id(test_id)
        .w_full()
        .min_w(px(0.0))
        .px_3()
        .py_2()
        .rounded(px(6.0))
        .role(AccessibilityRole::Button)
        .label(collection_label(entries, category))
        .flex_row()
        .items_center()
        .gap_2()
        .bg(move || {
            if selected() {
                NAV_ACTIVE_BG
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            ..Default::default()
        })
        .child(collection_badge(category, &favorite, 28.0))
        .child(
            body_text(collection_label(entries, category))
                .tabular_nums()
                .text_color(move || if selected() { NAV_ACTIVE_INK } else { INK })
                .min_w(px(0.0)),
        );
    register_button(
        item,
        Rc::new(move || browse.change(|filters| filters.category = category)),
        None,
    )
    .0
}

fn collection_sidebar(entries: &Rc<Entries>, browse: Browse) -> View {
    let outside = entries.stats(Category::Outside);
    let page_entries = entries.clone();
    card_surface()
        .test_id("achievement-collection-sidebar")
        .w(px(252.0))
        .flex_shrink_0()
        .p_3()
        .gap_2()
        .child(card_heading("成就合辑"))
        .child(collection_button(
            entries,
            Category::All,
            browse,
            "achievement-collection-all",
        ))
        .child(dynamic(move || {
            let listed = catalog_categories(&page_entries);
            let page_count = listed.len().div_ceil(COLLECTION_PAGE_SIZE).max(1);
            let page = browse.sidebar_page.get().min(page_count - 1);
            let start = page * COLLECTION_PAGE_SIZE;
            let end = (start + COLLECTION_PAGE_SIZE).min(listed.len());
            let mut column = view().w_full().gap_2();
            if page_count > 1 {
                column = column.child(collection_pager(
                    browse.sidebar_page,
                    page,
                    page_count,
                    "achievement-collection",
                ));
            }
            column = column.child(
                scroll().w_full().max_h(px(SIDEBAR_MAX_HEIGHT)).child(
                    view()
                        .w_full()
                        .gap_1()
                        .children(listed[start..end].iter().map(|&(category, id)| {
                            collection_button(
                                &page_entries,
                                category,
                                browse,
                                &format!("achievement-collection-{id}"),
                            )
                            .into_element()
                        })),
                ),
            );
            column
        }))
        .child((outside.total > 0).then(|| {
            collection_button(
                entries,
                Category::Outside,
                browse,
                "achievement-collection-outside",
            )
        }))
}

/// Pages the 75+ collection buttons so a sidebar or selector mounts one page
/// of them, and keeps the current page on the shared browse state.
fn collection_pager(page: Signal<usize>, current: usize, pages: usize, prefix: &str) -> View {
    let previous = current.saturating_sub(1);
    let next = (current + 1).min(pages - 1);
    view()
        .test_id(&format!("{prefix}-pager"))
        .w_full()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_1()
        .child(
            meta_text(format!("第 {} / {pages} 页", current + 1))
                .tabular_nums()
                .test_id(&format!("{prefix}-page-status")),
        )
        .child(
            view()
                .flex_row()
                .gap_1()
                .child(pager_step(
                    "上一页",
                    &format!("{prefix}-prev"),
                    current > 0,
                    move || page.set(previous),
                ))
                .child(pager_step(
                    "下一页",
                    &format!("{prefix}-next"),
                    current + 1 < pages,
                    move || page.set(next),
                )),
        )
}

fn pager_step(label: &str, test_id: &str, enabled: bool, action: impl Fn() + 'static) -> View {
    register_button(
        view()
            .test_id(test_id)
            .px_2()
            .py_1()
            .rounded(px(6.0))
            .bg(CARD)
            .border_1()
            .border_color(BORDER)
            .role(AccessibilityRole::Button)
            .child(
                meta_text(label.to_owned())
                    .tabular_nums()
                    .text_color(if enabled { INK } else { MUTED_INK }),
            ),
        Rc::new(action),
        Some(Rc::new(move || enabled)),
    )
    .0
}

fn narrow_selector(entries: &Rc<Entries>, browse: Browse) -> View {
    let current = browse.filters.get().category;
    let page_entries = entries.clone();
    card_surface()
        .test_id("achievement-collection-switch")
        .p_3()
        .gap_2()
        .child(
            register_button(
                view()
                    .test_id("achievement-collection-switch-toggle")
                    .px_3()
                    .py_2()
                    .rounded(px(6.0))
                    .bg(CARD)
                    .border_1()
                    .border_color(BORDER)
                    .role(AccessibilityRole::Button)
                    .child(
                        control_text(format!("当前合辑 · {}", category_name(entries, current)))
                            .min_w(px(0.0)),
                    ),
                Rc::new(move || browse.selector_open.update(|open| *open = !*open)),
                None,
            )
            .0,
        )
        .child(dynamic(move || {
            browse.selector_open.get().then(|| {
                let listed = catalog_categories(&page_entries);
                let page_count = listed.len().div_ceil(COLLECTION_PAGE_SIZE).max(1);
                let page = browse.selector_page.get().min(page_count - 1);
                let start = page * COLLECTION_PAGE_SIZE;
                let end = (start + COLLECTION_PAGE_SIZE).min(listed.len());
                let mut content = view().gap_2();
                if page_count > 1 {
                    content = content.child(collection_pager(
                        browse.selector_page,
                        page,
                        page_count,
                        "achievement-selector",
                    ));
                }
                content = content.child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_1()
                        .child(collection_button(
                            &page_entries,
                            Category::All,
                            browse,
                            "achievement-collection-all",
                        ))
                        .children(listed[start..end].iter().map(|&(category, id)| {
                            collection_button(
                                &page_entries,
                                category,
                                browse,
                                &format!("achievement-collection-{id}"),
                            )
                            .into_element()
                        }))
                        .child((page_entries.stats(Category::Outside).total > 0).then(|| {
                            collection_button(
                                &page_entries,
                                Category::Outside,
                                browse,
                                "achievement-collection-outside",
                            )
                        })),
                );
                scroll().max_h(px(240.0)).child(content)
            })
        }))
}

fn overview_card(entries: &Entries, browse: Browse) -> View {
    let category = browse.filters.get().category;
    let stats = entries.stats(category);
    let percent = stats.percentage();
    card_surface()
        .test_id("achievement-overview")
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(collection_badge(
                    category,
                    &category_name(entries, category),
                    52.0,
                ))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1()
                        .child(detail_title(category_name(entries, category)))
                        .child(
                            control_text(format!(
                                "已完成 {}/{} · {percent}%",
                                stats.completed, stats.total
                            ))
                            .tabular_nums(),
                        ),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(reward_badge(stats.earned_reward, stats.total_reward))
                .child(pill_badge(
                    format!("隐藏成就 {}/{}", stats.hidden_completed, stats.hidden_total),
                    BadgeTone::Highlight,
                )),
        )
        .child(completion_bar(stats.completed, stats.total))
        .child(completion_bar(stats.hidden_completed, stats.hidden_total))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "achievement counts stay far below the exact f32 integer range"
)]
fn completion_bar(completed: usize, total: usize) -> View {
    let width = if total == 0 {
        0.0
    } else {
        (completed as f32 / total as f32).clamp(0.0, 1.0)
    };
    progress_bar(
        move || width,
        genshin_go_ui::components::ProgressTone::Accent,
        genshin_go_ui::components::ProgressSize::Regular,
    )
}

fn reward_badge(earned: u32, total: u32) -> View {
    pill_badge(format!("原石 {earned}/{total}"), BadgeTone::Info)
}

fn version_label(version: Option<&str>) -> String {
    version.map_or_else(|| "全部版本".into(), |value| format!("v{value}"))
}

/// Every achievement matching the current category, version, hidden and
/// search scope: the counts the filter bar shows and the groups the list
/// renders, from a single pass.
struct Scope {
    /// Every achievement in scope, for the filter bar's counts.
    stats: Stats,
    /// The rows the list shows, after the completion filter.
    shown: Stats,
    groups: Vec<(u32, Vec<Row>)>,
}

/// A [`Scope`] memo whose equality is by identity, so dependents always read
/// the run the last change produced.
#[derive(Clone)]
struct ScopeRef(Rc<Scope>);

impl PartialEq for ScopeRef {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

impl ScopeRef {
    fn build(entries: &Entries, filters: &Filters, search: &SearchQuery) -> Self {
        let mut stats = Stats::default();
        let mut shown = Stats::default();
        let mut groups = Vec::new();
        for (&id, rows) in &entries.groups {
            let mut matching = Vec::new();
            for &row in rows {
                if !row.matches_scope(entries, filters, search) {
                    continue;
                }
                // The filter bar shows every scoped achievement; the list
                // narrows to the chosen completion state.
                let (reward, hidden) = (row.reward(entries), row.hidden(entries));
                stats.add(row, reward, hidden);
                if filters
                    .completed
                    .is_none_or(|completed| row.completed() == completed)
                {
                    shown.add(row, reward, hidden);
                    matching.push(row);
                }
            }
            if !matching.is_empty() {
                groups.push((id, matching));
            }
        }
        Self(Rc::new(Scope {
            stats,
            shown,
            groups,
        }))
    }
}

fn filter_controls(
    entries: &Entries,
    scope: Memo<ScopeRef>,
    browse: Browse,
    batch: Signal<Option<Rc<Batch>>>,
    batch_handle: &Rc<Cell<Option<FocusHandle>>>,
) -> View {
    let filters = browse.filters.get();
    let count = scope.get().0.stats;
    let incomplete = count.total.saturating_sub(count.completed);
    let all_completed = entries.all_completed(filters.category);
    let target_completed = !all_completed;
    let targets = entries.completion_targets(filters.category, target_completed);
    let category = filters.category;
    let batch_name = category_name(entries, category);
    let batch_button = (category != Category::Outside && !targets.is_empty()).then(|| {
        let label = if all_completed {
            "取消全选本合辑"
        } else {
            "全选本合辑"
        };
        let batch_name = batch_name.clone();
        let (toggle, handle) = register_button_with_handle(
            view()
                .test_id("achievement-batch-toggle")
                .px_3()
                .py_2()
                .rounded(px(6.0))
                .bg(CARD)
                .border_1()
                .border_color(BORDER)
                .role(AccessibilityRole::Button)
                .child(control_text(label).min_w(px(0.0))),
            move |_| {
                batch.set(Some(Rc::new(Batch {
                    name: batch_name.clone(),
                    completed: target_completed,
                    targets: targets.clone(),
                })));
            },
            None,
        );
        batch_handle.set(handle);
        if browse.batch_refocus.get_untracked() {
            browse.batch_refocus.set(false);
            restore_focus(handle);
        }
        toggle
    });
    let controls = view()
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(selectable_button(
            "achievement-status-all",
            format!("全部 ({})", count.total),
            move || filters.completed.is_none(),
            move || browse.change(|filters| filters.completed = None),
        ))
        .child(selectable_button(
            "achievement-status-incomplete",
            format!("未完成 ({incomplete})"),
            move || filters.completed == Some(false),
            move || browse.change(|filters| filters.completed = Some(false)),
        ))
        .child(selectable_button(
            "achievement-status-complete",
            format!("已完成 ({})", count.completed),
            move || filters.completed == Some(true),
            move || browse.change(|filters| filters.completed = Some(true)),
        ))
        .child(selectable_button(
            "achievement-hide-filter",
            "仅隐藏成就",
            move || filters.hidden_only,
            move || {
                browse.change(|filters| filters.hidden_only = !filters.hidden_only);
            },
        ))
        .child(button(
            format!("版本：{}", version_label(filters.version.as_deref())),
            move || browse.version_open.update(|open| *open = !*open),
        ));
    view()
        .w_full()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .child(controls)
        .child(batch_button)
}

fn version_menu(entries: &Entries, browse: Browse) -> Option<View> {
    browse.version_open.get().then(|| {
        view().flex_row().flex_wrap().gap_2().children(
            std::iter::once(None)
                .chain(
                    entries
                        .versions
                        .iter()
                        .map(|version| Some(Rc::<str>::from(version.as_str()))),
                )
                .map(|version| {
                    let label = version_label(version.as_deref());
                    let target = version;
                    button(label, move || {
                        browse.change(|filters| filters.version.clone_from(&target));
                    })
                    .into_element()
                }),
        )
    })
}

fn list_view(
    entries: &Entries,
    progress: &Rc<UidProgress>,
    scope: Memo<ScopeRef>,
    browse: Browse,
) -> View {
    let scope = scope.get();
    let stats = scope.0.shown;
    let groups = &scope.0.groups;
    if groups.is_empty() {
        return view().child(control_text("未找到匹配的成就"));
    }
    let (shown_uid, position) = browse.position.get();
    let page_count = groups.len().div_ceil(PAGE_SIZE);
    let page = if shown_uid == progress.uid {
        position.min(page_count.saturating_sub(1))
    } else {
        0
    };
    let page_button = |label, target, test_id: &'static str| {
        let progress = progress.clone();
        button(label, move || {
            browse.position.set((progress.uid.clone(), target));
        })
        .test_id(test_id)
        .into_element()
    };
    view()
        .gap_2()
        .child(
            control_text(format!(
                "已完成 {} 项 · 共 {} 项 · 第 {}/{page_count} 页",
                stats.completed,
                stats.total,
                page + 1
            ))
            .tabular_nums(),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child((page > 0).then(|| page_button("上一页", page - 1, "achievement-page-prev")))
                .child(
                    (page + 1 < page_count)
                        .then(|| page_button("下一页", page + 1, "achievement-page-next")),
                ),
        )
        .children(
            groups
                .iter()
                .skip(page * PAGE_SIZE)
                .take(PAGE_SIZE)
                .map(|(id, matching)| {
                    let rows = entries.groups.get(id).map_or(&[][..], Vec::as_slice);
                    group_view(entries, progress, *id, rows, matching)
                }),
        )
}

fn group_view(
    entries: &Entries,
    progress: &Rc<UidProgress>,
    id: u32,
    rows: &[Row],
    matching: &[Row],
) -> View {
    let Some(entry) = rows
        .first()
        .and_then(|row| row.entry(entries))
        .filter(|entry| entry.stage.is_some())
    else {
        return view().gap_2().children(
            matching
                .iter()
                .copied()
                .map(|row| row.render(entries, progress.clone())),
        );
    };
    let all_rows = rows.to_vec();
    let completed = rows.iter().filter(|row| row.completed()).count();
    let all_completed = completed == rows.len();
    let some_completed = completed > 0;
    let title = entry.title.clone();
    let total_reward: u32 = rows.iter().map(|row| row.reward(entries)).sum();
    let hidden = rows.iter().any(|row| row.hidden(entries));
    let toggle_label = if all_completed {
        format!("取消整组完成：{title}")
    } else {
        format!("标记整组完成：{title}")
    };
    let toggle_save = all_rows.clone();
    let toggle_progress = progress.clone();
    let toggle = checkbox_button(
        &format!("achievement-group-toggle-{id}"),
        toggle_label,
        if all_completed {
            Checked::True
        } else if some_completed {
            Checked::Mixed
        } else {
            Checked::False
        },
        if all_completed {
            icons::CHECK_SQUARE
        } else if some_completed {
            icons::MINUS_SQUARE
        } else {
            icons::SQUARE
        },
        move || {
            let changes: Vec<_> = toggle_save
                .iter()
                .map(|row| (row.id, !all_completed))
                .collect();
            toggle_progress.save(&changes);
        },
    );
    let mut heading = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            control_text(format!(
                "{title} · 共 {total_reward} 原石 · 已完成 {completed}/{} 阶段",
                rows.len()
            ))
            .tabular_nums()
            .font_weight(FontWeight::BOLD)
            .min_w(px(0.0)),
        )
        .child(toggle);
    if hidden {
        heading = heading.child(hidden_badge());
    }
    let child_progress = progress.clone();
    view()
        .test_id(&format!("achievement-group-{id}"))
        .p_3()
        .rounded(px(6.0))
        .bg(CONTROL)
        .gap_2()
        .child(heading)
        .child(
            view()
                .pl_3()
                .gap_2()
                .children(matching.iter().copied().map(move |row| {
                    let toggle_progress = child_progress.clone();
                    row.render_with_stages(entries, toggle_progress, all_rows.clone())
                })),
        )
}

fn checkbox_button(
    test_id: &str,
    label: String,
    checked: Checked,
    icon: &'static str,
    action: impl Fn() + 'static,
) -> View {
    let tooltip_label = label.clone();
    let ink = match checked {
        Checked::True => ACCENT,
        _ => MUTED_INK,
    };
    let button = view()
        .test_id(test_id)
        .w(px(28.0))
        .h(px(28.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .cursor_pointer()
        .role(AccessibilityRole::Checkbox)
        .label(label)
        .accessibility_state(move || AccessibilityState {
            checked: Some(checked),
            ..Default::default()
        })
        .transition()
        .duration(genshin_go_ui::motion::duration(
            genshin_go_ui::motion::MICRO_MS,
        ))
        .hover(|style| style.bg(NAV_ACTIVE_BG))
        .tooltip(styled_tooltip(
            StyledTooltipProps::new(Placement::Right).offset(TooltipOffset::Tight),
            tooltip_label,
        ))
        .child(
            icon_svg(icon, IconSize::Small)
                .flex_shrink_0()
                .text_color(ink),
        );
    register_button(button, Rc::new(action), None).0
}

fn stage_badge(number: u32) -> View {
    let label = match number {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        _ => "…",
    };
    pill_badge(label, BadgeTone::Neutral)
}

fn achievement_reward_badge(reward: u32) -> View {
    pill_badge(format!("原石 {reward}"), BadgeTone::Info)
}

fn hidden_badge() -> View {
    pill_badge("隐藏", BadgeTone::Highlight)
}

#[derive(Clone, Copy)]
struct Row {
    entry: Option<usize>,
    id: u32,
    record: Option<Record>,
}

struct Toggle {
    label: String,
    changes: Vec<(u32, bool)>,
}

impl Row {
    fn entry(self, entries: &Entries) -> Option<&CatalogEntry> {
        self.entry
            .and_then(|index| entries.catalog.entries.get(index))
    }

    fn completed(self) -> bool {
        self.record.is_some_and(Record::completed)
    }

    fn category(self, entries: &Entries) -> Category {
        self.entry(entries)
            .map_or(Category::Outside, |entry| Category::Catalog(entry.category))
    }

    fn reward(self, entries: &Entries) -> u32 {
        self.entry(entries).map_or(0, |entry| entry.reward)
    }

    fn hidden(self, entries: &Entries) -> bool {
        self.entry(entries).is_some_and(|entry| entry.hidden)
    }

    fn stage_number(self, entries: &Entries) -> u32 {
        self.entry(entries)
            .and_then(|entry| entry.stage)
            .map_or(1, |stage| stage.number)
    }

    fn matches_filters(self, entries: &Entries, filters: &Filters) -> bool {
        let entry = self.entry(entries);
        let in_category = match filters.category {
            Category::All => entry.is_some(),
            category => self.category(entries) == category,
        };
        in_category
            && filters
                .version
                .as_deref()
                .is_none_or(|version| entry.is_some_and(|entry| entry.version == version))
            && (!filters.hidden_only || self.hidden(entries))
    }

    fn matches_search(self, entries: &Entries, search: &SearchQuery) -> bool {
        search.text.is_empty()
            || search.id == Some(self.id)
            || self.entry(entries).is_some_and(|entry| {
                entry.title.contains(&search.text) || entry.description.contains(&search.text)
            })
    }

    fn matches_scope(self, entries: &Entries, filters: &Filters, search: &SearchQuery) -> bool {
        self.matches_search(entries, search) && self.matches_filters(entries, filters)
    }

    fn render(self, entries: &Entries, progress: Rc<UidProgress>) -> View {
        self.render_inner(entries, progress, None)
    }

    fn render_with_stages(
        self,
        entries: &Entries,
        progress: Rc<UidProgress>,
        stages: Vec<Row>,
    ) -> View {
        self.render_inner(entries, progress, Some(stages))
    }

    fn render_inner(
        self,
        entries: &Entries,
        progress: Rc<UidProgress>,
        stages: Option<Vec<Row>>,
    ) -> View {
        let id = self.id;
        let label = self
            .record
            .map_or_else(|| "未完成".to_owned(), Record::label);
        let (label, name) = match self.entry(entries) {
            Some(entry) => {
                let title = &entry.title;
                let label = entry.stage.map_or_else(
                    || format!("{title} · {label}"),
                    |stage| {
                        format!(
                            "{title} · 第 {} 阶段 · 目标 {} · {label}",
                            stage.number, stage.target
                        )
                    },
                );
                let name = entry.stage.map_or_else(
                    || title.clone(),
                    |stage| format!("{title} · 第 {} 阶段", stage.number),
                );
                (label, name)
            }
            None => (format!("未识别的成就 · {label}"), "未识别的成就".to_owned()),
        };
        let completed = self.completed();
        let action = if completed {
            "取消完成"
        } else {
            "标记完成"
        };
        let toggle = stages.map_or(
            Toggle {
                label: format!("{action}：{name}"),
                changes: vec![(id, !completed)],
            },
            |stages| Toggle {
                label: format!("{action}：{name}"),
                changes: stages
                    .iter()
                    .filter(|row| {
                        if completed {
                            row.stage_number(entries) >= self.stage_number(entries)
                        } else {
                            row.stage_number(entries) <= self.stage_number(entries)
                        }
                    })
                    .map(|row| (row.id, !completed))
                    .collect(),
            },
        );
        let changes = toggle.changes;
        let check = checkbox_button(
            &format!("achievement-row-toggle-{id}"),
            toggle.label,
            if completed {
                Checked::True
            } else {
                Checked::False
            },
            if completed {
                icons::CHECK_SQUARE
            } else {
                icons::SQUARE
            },
            move || {
                progress.save(&changes);
            },
        );
        let entry = self.entry(entries);
        let mut line = view()
            .test_id(&format!("achievement-row-{id}"))
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(control_text(label).min_w(px(0.0)))
            .child(check);
        if let Some(entry) = entry {
            if let Some(stage) = entry.stage {
                line = line.child(stage_badge(stage.number));
            }
            line = line.child(achievement_reward_badge(entry.reward));
            if entry.hidden {
                line = line.child(hidden_badge());
            }
        }
        view()
            .gap_1()
            .child(line)
            .child(entry.map(|entry| {
                control_text(format!("{} · v{}", entry.description, entry.version)).tabular_nums()
            }))
            .child(
                self.record
                    .and_then(Record::completion_details)
                    .map(|details| control_text(details).tabular_nums()),
            )
    }
}

#[derive(Clone, Copy, Default)]
struct Stats {
    completed: usize,
    total: usize,
    earned_reward: u32,
    total_reward: u32,
    hidden_completed: usize,
    hidden_total: usize,
}

impl Stats {
    fn add(&mut self, row: Row, reward: u32, hidden: bool) {
        self.total += 1;
        self.completed += usize::from(row.completed());
        self.total_reward += reward;
        self.earned_reward += if row.completed() { reward } else { 0 };
        if hidden {
            self.hidden_total += 1;
            self.hidden_completed += usize::from(row.completed());
        }
    }

    fn percentage(self) -> usize {
        self.completed
            .checked_mul(100)
            .and_then(|value| value.checked_div(self.total))
            .unwrap_or(0)
    }
}

struct Entries {
    catalog: Rc<Catalog>,
    groups: BTreeMap<u32, Vec<Row>>,
    counts: BTreeMap<Category, Stats>,
    versions: BTreeSet<String>,
}

impl Entries {
    fn new(catalog: Rc<Catalog>, records: Vec<Record>) -> Self {
        let mut saved: BTreeMap<_, _> = records
            .into_iter()
            .map(|record| (record.id(), record))
            .collect();
        let mut entries = Self {
            groups: BTreeMap::new(),
            counts: BTreeMap::new(),
            versions: BTreeSet::new(),
            catalog,
        };
        let catalog = entries.catalog.clone();
        for (index, entry) in catalog.entries.iter().enumerate() {
            let row = Row {
                entry: Some(index),
                id: entry.id,
                record: saved.remove(&entry.id),
            };
            let group = entry.stage.map_or(entry.id, |stage| stage.first_id);
            entries.add(group, row);
            entries.versions.insert(entry.version.clone());
        }
        for (id, record) in saved {
            let row = Row {
                entry: None,
                id,
                record: Some(record),
            };
            entries.add(id, row);
        }
        entries
    }

    fn add(&mut self, group: u32, row: Row) {
        self.groups.entry(group).or_default().push(row);
        let category = row.category(self);
        let reward = row.reward(self);
        let hidden = row.hidden(self);
        self.counts
            .entry(category)
            .or_default()
            .add(row, reward, hidden);
        if row.entry.is_some() {
            self.counts
                .entry(Category::All)
                .or_default()
                .add(row, reward, hidden);
        }
    }

    fn stats(&self, category: Category) -> Stats {
        self.counts.get(&category).copied().unwrap_or_default()
    }

    fn completion_targets(&self, category: Category, target_completed: bool) -> Vec<u32> {
        self.groups
            .values()
            .flatten()
            .filter(|row| row.entry.is_some())
            .filter(|row| category == Category::All || row.category(self) == category)
            .filter(|row| row.completed() != target_completed)
            .map(|row| row.id)
            .collect()
    }

    fn all_completed(&self, category: Category) -> bool {
        let stats = self.stats(category);
        stats.total > 0 && stats.completed == stats.total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_stage_chain_keeps_targets_rewards_hidden_flags_and_versions() -> Result<(), String> {
        let data = Data::parse(include_bytes!("../../../../assets/encyclopedia-v3.json"))?;
        let catalog = Catalog::from_encyclopedia(&data)?;
        let stage = |id: u32| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .ok_or_else(|| format!("missing achievement {id}"))
        };
        for (id, number, target, reward) in
            [(86_102, 1, 3, 5), (86_103, 2, 7, 10), (86_104, 3, 14, 20)]
        {
            let entry = stage(id)?;
            let details = entry.stage.ok_or_else(|| format!("{id} lost its stage"))?;
            assert_eq!(details.number, number);
            assert_eq!(details.target, target);
            assert_eq!(details.first_id, 86_102);
            assert_eq!(entry.reward, reward);
            assert_eq!(entry.category, 73);
            assert_eq!(entry.version, "7.2");
            assert!(!entry.hidden);
            assert!(entry.description.contains(&target.to_string()));
        }
        assert!(
            catalog
                .entries
                .iter()
                .any(|entry| entry.id == 84_107 && entry.hidden && entry.version == "1.4")
        );
        Ok(())
    }

    #[test]
    fn data_pack_catalog_carries_reward_hidden_and_category_for_every_entry() -> Result<(), String>
    {
        let data = Data::parse(include_bytes!("../../../../assets/encyclopedia-v3.json"))?;
        let catalog = Catalog::from_encyclopedia(&data)?;
        assert_eq!(catalog.version, data.game_version());
        assert_eq!(catalog.categories.len(), 75);
        assert!(catalog.entries.len() > 1900);

        let categories: BTreeSet<u32> = catalog.categories.iter().map(|item| item.id).collect();
        let mut rewards = BTreeSet::new();
        let mut hidden = 0;
        for entry in &catalog.entries {
            assert!(
                matches!(entry.reward, 5 | 10 | 20),
                "achievement {} has unexpected reward {}",
                entry.id,
                entry.reward
            );
            rewards.insert(entry.reward);
            hidden += usize::from(entry.hidden);
            assert!(
                categories.contains(&entry.category),
                "achievement {} points at unknown category {}",
                entry.id,
                entry.category
            );
            if let Some(stage) = &entry.stage {
                assert!(stage.number > 0);
                assert!(stage.target > 0);
            }
        }
        assert_eq!(rewards, BTreeSet::from([5, 10, 20]));
        assert_eq!(hidden, 1033);
        let hidden = |id| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .is_some_and(|entry| entry.hidden)
        };
        assert!(hidden(81_669), "hidden achievement 81669 lost its flag");
        assert!(
            !hidden(80_001),
            "visible achievement 80001 is marked hidden"
        );
        assert!(
            !hidden(86_102),
            "visible achievement 86102 is marked hidden"
        );
        Ok(())
    }
}
