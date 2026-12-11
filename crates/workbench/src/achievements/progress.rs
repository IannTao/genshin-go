use super::{archive::Record, dialog_button, store};
use crate::encyclopedia::{Category as EncyclopediaCategory, Data, Encyclopedia};
use crate::launcher::{
    ACCENT, BORDER, CARD, CONTROL, DIALOG_BACKDROP, INK, MUTED_INK, NAV_ACTIVE_BG, NAV_ACTIVE_INK,
    button, focusable_button, selectable_button,
};
use crate::profile::Profile;
use genshin_go_ui::keyboard::{
    FocusHandle, register_button, register_button_with_handle, register_input, restore_focus,
    with_modal_scope,
};
use nsh_core::element::{KeyOptions, input, on_key_with};
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use nsh_core::{AccessibilityState, Checked};
use serde_json::Value;
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

const PAGE_SIZE: usize = 30;
const SIDEBAR_MAX_HEIGHT: f32 = 520.0;

const HIDDEN_BG: AdaptiveColor = AdaptiveColor::rgb(0x00ff_f4d6, 0x004b_3d1a);
const HIDDEN_INK: AdaptiveColor = AdaptiveColor::rgb(0x008b_6413, 0x00e8_c46a);
const REWARD_BG: AdaptiveColor = AdaptiveColor::rgb(0x00ea_f2ff, 0x001b_3342);
const REWARD_INK: AdaptiveColor = AdaptiveColor::rgb(0x001d_4e89, 0x0094_c6f5);
const BADGE_INK: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x0011_1c18);
const BADGE_COLORS: [AdaptiveColor; 8] = [
    AdaptiveColor::rgb(0x0037_7d6a, 0x006b_c4aa),
    AdaptiveColor::rgb(0x0046_6a9e, 0x007f_b0d8),
    AdaptiveColor::rgb(0x0070_5a9b, 0x00b1_9cd6),
    AdaptiveColor::rgb(0x0085_5a2d, 0x00d4_a46c),
    AdaptiveColor::rgb(0x0082_3b45, 0x00d8_8a92),
    AdaptiveColor::rgb(0x004b_6b36, 0x0097_bd74),
    AdaptiveColor::rgb(0x0073_4b23, 0x00c9_9a66),
    AdaptiveColor::rgb(0x003d_5e7d, 0x008a_a9c4),
];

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
        let mut categories = data
            .entries(EncyclopediaCategory::AchievementGroups)
            .iter()
            .map(|entry| {
                Ok((
                    sort_order(entry.detail("sortOrder")),
                    CatalogCategory {
                        id: u32::try_from(entry.internal_id().ok_or("成就合辑缺少内部 ID")?)
                            .map_err(|_| "成就合辑内部 ID 超出范围")?,
                        name: entry.name().to_owned(),
                    },
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        categories.sort_by_key(|(order, category)| (*order, category.id));
        let mut entries = data
            .entries(EncyclopediaCategory::Achievements)
            .iter()
            .map(|entry| {
                Ok((
                    sort_order(entry.detail("sortOrder")),
                    CatalogEntry {
                        id: u32::try_from(entry.internal_id().ok_or("成就缺少内部 ID")?)
                            .map_err(|_| "成就内部 ID 超出范围")?,
                        title: entry.title().to_owned(),
                        description: entry
                            .detail_text("description")
                            .unwrap_or_default()
                            .to_owned(),
                        category: detail_u32(entry.detail("category")).ok_or("成就缺少合辑 ID")?,
                        version: entry.version().to_owned(),
                        reward: detail_u32(entry.detail("reward")).unwrap_or_default(),
                        hidden: entry
                            .detail("hidden")
                            .and_then(Value::as_bool)
                            .unwrap_or_default(),
                        stage: if detail_u32(entry.detail("stages")).unwrap_or(1) > 1 {
                            stage(entry.detail("stage"))?
                        } else {
                            None
                        },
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

fn sort_order(value: Option<&Value>) -> u64 {
    value.and_then(Value::as_u64).unwrap_or(u64::MAX)
}

fn detail_u32(value: Option<&Value>) -> Option<u32> {
    u32::try_from(value.and_then(Value::as_u64)?).ok()
}

fn stage(value: Option<&Value>) -> Result<Option<Stage>, String> {
    let Some(Value::Object(stage)) = value else {
        return Ok(None);
    };
    Ok(Some(Stage {
        first_id: u32::try_from(
            stage
                .get("first_id")
                .and_then(Value::as_u64)
                .ok_or("成就阶段缺少首个 ID")?,
        )
        .map_err(|_| "成就阶段 ID 超出范围")?,
        number: u32::try_from(
            stage
                .get("number")
                .and_then(Value::as_u64)
                .ok_or("成就阶段缺少序号")?,
        )
        .map_err(|_| "成就阶段序号超出范围")?,
        target: u32::try_from(
            stage
                .get("target")
                .and_then(Value::as_u64)
                .ok_or("成就阶段缺少目标")?,
        )
        .map_err(|_| "成就阶段目标超出范围")?,
    }))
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
        register_input(
            input()
                .test_id("achievement-search")
                .label("搜索成就名称、描述或 ID")
                .placeholder("搜索成就名称、描述或 ID")
                .h(px(36.0))
                .px_3()
                .rounded(px(6.0))
                .bg(CARD)
                .border_1()
                .border_color(BORDER)
                .style_when(move || no_uid.get(), Styled::hidden)
                .value(move || self.query.get())
                .on_change(move |value: &str| {
                    self.query.set(value.to_owned());
                    self.position.set((String::new(), 0));
                }),
        )
    }
}

#[derive(Clone)]
struct UidProgress {
    db: crate::local_db::LocalDb,
    uid: String,
    message: Signal<Option<(String, String)>>,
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
            Err(error) => self.notify(format!("保存成就失败：{error}")),
        }
    }

    fn notify(&self, message: String) {
        self.message.set(Some((self.uid.clone(), message)));
    }
}

pub(super) struct Context {
    pub(super) db: crate::local_db::LocalDb,
    pub(super) profile: Signal<Profile>,
    pub(super) revision: Signal<u64>,
    pub(super) is_narrow: Rc<dyn Fn() -> bool>,
    pub(super) message: Signal<Option<(String, String)>>,
    pub(super) encyclopedia: Option<Encyclopedia>,
}

pub(super) fn section(context: Context) -> View {
    let Context {
        db,
        profile,
        revision,
        is_narrow,
        message,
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
    };
    let batch: Signal<Option<Rc<Batch>>> = signal(None);
    let batch_handle: Rc<Cell<Option<FocusHandle>>> = Rc::new(Cell::new(None));

    view().gap_3().child(dynamic(move || {
        revision.get();
        let Some(uid) = profile.get().active_uid else {
            return view()
                .gap_2()
                .child(text("请在角色资料中创建或选择游戏 UID").font_weight(FontWeight::BOLD));
        };
        let catalog = match &catalog {
            Ok(Some(catalog)) => catalog.clone(),
            Ok(None) => return view().child(text("游戏资料包暂不可用，无法读取成就数据")),
            Err(error) => {
                return view().child(text(format!("无法读取成就数据：{error}")));
            }
        };
        let records = match store::records(&db, &uid) {
            Ok(records) => records,
            Err(error) => return view().child(text(error)),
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
        let workspace_state = WorkspaceState {
            entries,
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
            .child(text(format!("UID {uid} 的成就合辑")).font_weight(FontWeight::BOLD))
            .child(text(format!("成就目录 · 原神 {version}")))
            .child((!has_records).then(|| {
                view().gap_1().child(text("暂无成就进度")).child(
                    text(
                        "下一步：点击成就右侧勾选框标记完成，或使用上方「导入 UIAF」导入已有进度。",
                    )
                    .text_color(MUTED_INK),
                )
            }))
            .child(workspace(&workspace_state))
            .child(dynamic(move || {
                batch.get().map(|pending| {
                    batch_dialog(progress.clone(), batch, pending, dialog_handle.get())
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
    pending: Rc<Batch>,
    restore_to: Option<FocusHandle>,
) -> nsh_core::element::Dialog {
    let action = if pending.completed {
        "全选本合辑"
    } else {
        "取消全选本合辑"
    };
    with_modal_scope(restore_to, move || {
        let escape_batch = batch;
        on_key_with(
            "escape",
            KeyOptions {
                when: When::Always,
                ..KeyOptions::default()
            },
            move |_| escape_batch.set(None),
        );

        let (cancel, cancel_handle) =
            dialog_button("achievement-batch-cancel", "取消", move || {
                batch.set(None);
            });
        restore_focus(cancel_handle);

        let confirm = pending.clone();
        let confirm_progress = progress;
        let (accept, _) = dialog_button(
            "achievement-batch-confirm",
            if pending.completed {
                "全选本合辑"
            } else {
                "取消全选本合辑"
            },
            move || {
                let changes: Vec<_> = confirm
                    .targets
                    .iter()
                    .copied()
                    .map(|id| (id, confirm.completed))
                    .collect();
                confirm_progress.save_batch(&changes);
                batch.set(None);
            },
        );

        let explanation = if pending.completed {
            "已完成项的进度数值与完成时间会保留。"
        } else {
            "进度数值会保留，完成时间与来源将清除。"
        };
        let cancel_batch = batch;
        nsh_base::dialog()
            .test_id("achievement-batch-dialog")
            .role(AccessibilityRole::AlertDialog)
            .label(action)
            .close_on_escape(true)
            .close_on_backdrop_press(false)
            .on_cancel(move || cancel_batch.set(None))
            .w_full()
            .h_full()
            .items_center()
            .justify_center()
            .p_4()
            .bg(DIALOG_BACKDROP.opacity(0.45))
            .child(
                view()
                    .test_id("achievement-batch-card")
                    .w_full()
                    .max_w(px(440.0))
                    .p(px(24.0))
                    .gap(px(14.0))
                    .rounded(px(6.0))
                    .bg(CARD)
                    .border_1()
                    .border_color(BORDER)
                    .child(
                        text(format!("{action}？"))
                            .text_size(px(19.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(INK),
                    )
                    .child(text(format!(
                        "合辑：{} · 将变更 {} 项目录成就",
                        pending.name,
                        pending.targets.len()
                    )))
                    .child(text(explanation).text_color(MUTED_INK))
                    .child(
                        view()
                            .w_full()
                            .flex_row()
                            .flex_wrap()
                            .justify_end()
                            .gap_2()
                            .child(cancel)
                            .child(accept),
                    ),
            )
    })
}

#[derive(Clone)]
struct WorkspaceState {
    entries: Rc<Entries>,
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
                    .child(narrow_selector(state.entries.clone(), state.browse))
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
            view()
                .test_id("achievement-filter-card")
                .p_3()
                .rounded(px(6.0))
                .bg(CARD)
                .gap_2()
                .child(dynamic({
                    let entries = entries.clone();
                    move || filter_controls(&entries, browse, batch, &batch_handle)
                }))
                .child(browse.search_input(profile))
                .child(dynamic({
                    let entries = entries.clone();
                    move || version_menu(&entries, browse)
                })),
        )
        .child(
            view()
                .test_id("achievement-list-card")
                .p_3()
                .rounded(px(6.0))
                .bg(CARD)
                .gap_2()
                .child(dynamic({
                    let entries = entries.clone();
                    let progress = progress.clone();
                    move || list_view(&entries, &progress, browse)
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
        Category::All => BADGE_COLORS[0],
        Category::Outside => BADGE_COLORS[4],
        Category::Catalog(id) => BADGE_COLORS[id as usize % BADGE_COLORS.len()],
    };
    view()
        .w(px(size))
        .h(px(size))
        .rounded(px(size * 0.28))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .bg(color)
        .child(
            text(label)
                .text_size(px(size * 0.45))
                .font_weight(FontWeight::BOLD)
                .text_color(BADGE_INK),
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
        .text_color(move || if selected() { NAV_ACTIVE_INK } else { INK })
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            ..Default::default()
        })
        .child(collection_badge(category, &favorite, 28.0))
        .child(
            text(collection_label(entries, category))
                .min_w(px(0.0))
                .text_size(px(13.0)),
        );
    register_button(
        item,
        Rc::new(move || browse.change(|filters| filters.category = category)),
        None,
    )
    .0
}

fn collection_sidebar(entries: &Entries, browse: Browse) -> View {
    let listed = catalog_categories(entries);
    let outside = entries.stats(Category::Outside);
    view()
        .test_id("achievement-collection-sidebar")
        .w(px(252.0))
        .flex_shrink_0()
        .p_3()
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .gap_2()
        .child(
            text("成就合辑")
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(INK),
        )
        .child(collection_button(
            entries,
            Category::All,
            browse,
            "achievement-collection-all",
        ))
        .child(
            scroll().w_full().max_h(px(SIDEBAR_MAX_HEIGHT)).child(
                view()
                    .w_full()
                    .gap_1()
                    .children(listed.into_iter().map(|(category, id)| {
                        collection_button(
                            entries,
                            category,
                            browse,
                            &format!("achievement-collection-{id}"),
                        )
                        .into_element()
                    })),
            ),
        )
        .child((outside.total > 0).then(|| {
            collection_button(
                entries,
                Category::Outside,
                browse,
                "achievement-collection-outside",
            )
        }))
}

fn narrow_selector(entries: Rc<Entries>, browse: Browse) -> View {
    let current = browse.filters.get().category;
    view()
        .test_id("achievement-collection-switch")
        .p_3()
        .rounded(px(6.0))
        .bg(CARD)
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
                        text(format!("当前合辑 · {}", category_name(&entries, current)))
                            .min_w(px(0.0)),
                    ),
                Rc::new(move || browse.selector_open.update(|open| *open = !*open)),
                None,
            )
            .0,
        )
        .child(dynamic(move || {
            browse.selector_open.get().then(|| {
                let listed = catalog_categories(&entries);
                view().child(
                    scroll().max_h(px(240.0)).child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .gap_1()
                            .child(collection_button(
                                &entries,
                                Category::All,
                                browse,
                                "achievement-collection-all",
                            ))
                            .children(listed.into_iter().map(|(category, id)| {
                                collection_button(
                                    &entries,
                                    category,
                                    browse,
                                    &format!("achievement-collection-{id}"),
                                )
                                .into_element()
                            }))
                            .child((entries.stats(Category::Outside).total > 0).then(|| {
                                collection_button(
                                    &entries,
                                    Category::Outside,
                                    browse,
                                    "achievement-collection-outside",
                                )
                            })),
                    ),
                )
            })
        }))
}

fn overview_card(entries: &Entries, browse: Browse) -> View {
    let category = browse.filters.get().category;
    let stats = entries.stats(category);
    let percent = stats.percentage();
    view()
        .test_id("achievement-overview")
        .p_4()
        .rounded(px(6.0))
        .bg(CARD)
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
                        .child(
                            text(category_name(entries, category))
                                .text_size(px(20.0))
                                .font_weight(FontWeight::BOLD),
                        )
                        .child(text(format!(
                            "已完成 {}/{} · {percent}%",
                            stats.completed, stats.total
                        ))),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(reward_badge(stats.earned_reward, stats.total_reward))
                .child(
                    view().px_2().py_1().rounded(px(6.0)).bg(HIDDEN_BG).child(
                        text(format!(
                            "隐藏成就 {}/{}",
                            stats.hidden_completed, stats.hidden_total
                        ))
                        .text_size(px(13.0))
                        .text_color(HIDDEN_INK),
                    ),
                ),
        )
        .child(progress_bar(stats.completed, stats.total))
        .child(progress_bar(stats.hidden_completed, stats.hidden_total))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "achievement counts stay far below the exact f32 integer range"
)]
fn progress_bar(completed: usize, total: usize) -> View {
    let width = if total == 0 {
        0.0
    } else {
        (completed as f32 / total as f32).clamp(0.0, 1.0)
    };
    view()
        .w_full()
        .h(px(8.0))
        .rounded(px(4.0))
        .overflow_hidden()
        .bg(BORDER)
        .child(view().h_full().w(relative(width)).bg(ACCENT))
}

fn reward_badge(earned: u32, total: u32) -> View {
    view().px_2().py_1().rounded(px(6.0)).bg(REWARD_BG).child(
        text(format!("原石 {earned}/{total}"))
            .text_size(px(13.0))
            .font_weight(FontWeight::BOLD)
            .text_color(REWARD_INK),
    )
}

fn version_label(version: Option<&str>) -> String {
    version.map_or_else(|| "全部版本".into(), |value| format!("v{value}"))
}

fn scope_stats(entries: &Entries, filters: &Filters, search: &SearchQuery) -> Stats {
    let mut stats = Stats::default();
    for row in entries.groups.values().flatten().copied() {
        if row.matches_scope(entries, filters, search) {
            stats.add(row, row.reward(entries), row.hidden(entries));
        }
    }
    stats
}

fn filter_controls(
    entries: &Entries,
    browse: Browse,
    batch: Signal<Option<Rc<Batch>>>,
    batch_handle: &Rc<Cell<Option<FocusHandle>>>,
) -> View {
    let filters = browse.filters.get();
    let search = browse.search();
    let count = scope_stats(entries, &filters, &search);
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
                .child(text(label).min_w(px(0.0))),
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

fn list_view(entries: &Entries, progress: &Rc<UidProgress>, browse: Browse) -> View {
    let filters = browse.filters.get();
    let search = browse.search();
    let mut stats = Stats::default();
    let groups: Vec<_> = entries
        .groups
        .iter()
        .filter_map(|(&id, rows)| {
            let matching: Vec<_> = rows
                .iter()
                .copied()
                .filter(|row| row.matches(entries, &filters, &search))
                .collect();
            for &row in &matching {
                stats.add(row, row.reward(entries), row.hidden(entries));
            }
            (!matching.is_empty()).then_some((id, rows.as_slice(), matching))
        })
        .collect();
    if groups.is_empty() {
        return view().child(text("未找到匹配的成就"));
    }
    let (shown_uid, position) = browse.position.get();
    let page_count = groups.len().div_ceil(PAGE_SIZE);
    let page = if shown_uid == progress.uid {
        position.min(page_count.saturating_sub(1))
    } else {
        0
    };
    let page_button = |label, target| {
        let progress = progress.clone();
        button(label, move || {
            browse.position.set((progress.uid.clone(), target));
        })
        .into_element()
    };
    view()
        .gap_2()
        .child(text(format!(
            "已完成 {} 项 · 共 {} 项 · 第 {}/{page_count} 页",
            stats.completed,
            stats.total,
            page + 1
        )))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child((page > 0).then(|| page_button("上一页", page - 1)))
                .child((page + 1 < page_count).then(|| page_button("下一页", page + 1))),
        )
        .children(
            groups
                .into_iter()
                .skip(page * PAGE_SIZE)
                .take(PAGE_SIZE)
                .map(|(id, rows, matching)| group_view(entries, progress, id, rows, matching)),
        )
}

fn group_view(
    entries: &Entries,
    progress: &Rc<UidProgress>,
    id: u32,
    rows: &[Row],
    matching: Vec<Row>,
) -> View {
    let Some(entry) = rows
        .first()
        .and_then(|row| row.entry(entries))
        .filter(|entry| entry.stage.is_some())
    else {
        return view().gap_2().children(
            matching
                .into_iter()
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
        format!("取消整组完成：{title}（{id}）")
    } else {
        format!("标记整组完成：{title}（{id}）")
    };
    let toggle_save = all_rows.clone();
    let toggle_progress = progress.clone();
    let toggle = focusable_button(toggle_label, move |_| {
        let changes: Vec<_> = toggle_save
            .iter()
            .map(|row| (row.id, !all_completed))
            .collect();
        toggle_progress.save(&changes);
    })
    .0
    .test_id(&format!("achievement-group-toggle-{id}"))
    .role(AccessibilityRole::Checkbox)
    .accessibility_state(move || AccessibilityState {
        checked: Some(if all_completed {
            Checked::True
        } else if some_completed {
            Checked::Mixed
        } else {
            Checked::False
        }),
        ..Default::default()
    })
    .flex_row()
    .gap_2()
    .child(text(if all_completed {
        "☑"
    } else if some_completed {
        "−"
    } else {
        "☐"
    }));
    let mut heading = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            text(format!(
                "{title} · 共 {total_reward} 原石 · 已完成 {completed}/{} 阶段",
                rows.len()
            ))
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
                .children(matching.into_iter().map(move |row| {
                    let toggle_progress = child_progress.clone();
                    row.render_with_stages(entries, toggle_progress, all_rows.clone())
                })),
        )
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
    view().px_2().py_1().rounded(px(5.0)).bg(BORDER).child(
        text(label)
            .text_size(px(12.0))
            .font_weight(FontWeight::BOLD)
            .text_color(MUTED_INK),
    )
}

fn achievement_reward_badge(reward: u32) -> View {
    view().px_2().py_1().rounded(px(5.0)).bg(REWARD_BG).child(
        text(format!("原石 {reward}"))
            .text_size(px(12.0))
            .font_weight(FontWeight::BOLD)
            .text_color(REWARD_INK),
    )
}

fn hidden_badge() -> View {
    view().px_2().py_1().rounded(px(5.0)).bg(HIDDEN_BG).child(
        text("隐藏")
            .text_size(px(12.0))
            .font_weight(FontWeight::BOLD)
            .text_color(HIDDEN_INK),
    )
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

    fn matches(self, entries: &Entries, filters: &Filters, search: &SearchQuery) -> bool {
        self.matches_scope(entries, filters, search)
            && filters
                .completed
                .is_none_or(|completed| self.completed() == completed)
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
            .map_or_else(|| format!("成就 {id} · 未完成"), Record::label);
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
                (label, format!("{title}（{id}）"))
            }
            None => (label, format!("成就 {id}")),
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
        let check = focusable_button(toggle.label, move |_| {
            progress.save(&changes);
        })
        .0
        .role(AccessibilityRole::Checkbox)
        .accessibility_state(move || AccessibilityState {
            checked: Some(if completed {
                Checked::True
            } else {
                Checked::False
            }),
            ..Default::default()
        })
        .flex_row()
        .gap_2()
        .child(text(if completed { "☑" } else { "☐" }));
        let entry = self.entry(entries);
        let mut line = view()
            .test_id(&format!("achievement-row-{id}"))
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(text(label).min_w(px(0.0)))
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
            .child(entry.map(|entry| text(format!("{} · v{}", entry.description, entry.version))))
            .child(self.record.and_then(Record::completion_details).map(text))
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
        let mut found = false;
        for row in self
            .groups
            .values()
            .flatten()
            .filter(|row| row.entry.is_some())
            .filter(|row| category == Category::All || row.category(self) == category)
        {
            found = true;
            if !row.completed() {
                return false;
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_pack_catalog_carries_reward_hidden_and_category_for_every_entry() -> Result<(), String>
    {
        let data = Data::parse(include_bytes!("../../../../assets/encyclopedia.json"))?;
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
