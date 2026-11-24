use super::{archive::Record, store};
use crate::launcher::{button, focusable_button, selectable_button};
use crate::profile::Profile;
use nsh_base::theme;
use nsh_core::Checked;
use nsh_core::element::input;
use nsh_core::prelude::*;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    rc::Rc,
    sync::OnceLock,
};

const PAGE_SIZE: usize = 30;

#[derive(Deserialize)]
struct Catalog {
    version: String,
    categories: Vec<CatalogCategory>,
    entries: Vec<CatalogEntry>,
}

#[derive(Deserialize)]
struct CatalogCategory {
    id: u32,
    name: String,
}

#[derive(Deserialize)]
struct CatalogEntry {
    id: u32,
    title: String,
    description: String,
    category: u32,
    version: String,
    stage: Option<Stage>,
}

#[derive(Deserialize)]
struct Stage {
    first_id: u32,
    number: u32,
    target: u32,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Category {
    #[default]
    All,
    Catalog(u32),
    Outside,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Category,
    Version,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Filters {
    category: Category,
    version: Option<&'static str>,
    completed: Option<bool>,
}

#[derive(Clone, Copy)]
struct Browse {
    query: Signal<String>,
    filters: Signal<Filters>,
    menu: Signal<Option<Menu>>,
    position: Signal<(String, usize)>,
    expanded: Signal<BTreeSet<u32>>,
}

impl Browse {
    fn change(self, update: impl FnOnce(&mut Filters)) {
        self.filters.update(update);
        self.position.set((String::new(), 0));
        self.menu.set(None);
    }

    fn search_input(self, profile: Signal<Profile>) -> impl IntoElement {
        use nsh_core::element::Styled;

        let no_uid = computed(move || profile.get().active_uid.is_none());
        input()
            .test_id("achievement-search")
            .label("搜索成就名称、描述或 ID")
            .placeholder("搜索成就名称、描述或 ID")
            .h_10()
            .px_3()
            .bg(move || theme().secondary)
            .style_when(move || no_uid.get(), Styled::hidden)
            .value(move || self.query.get())
            .on_change(move |value: &str| {
                self.query.set(value.to_owned());
                self.position.set((String::new(), 0));
            })
    }

    fn menu_button(self, label: String, menu: Menu, open: Option<Menu>) -> impl IntoElement {
        button(label, move || {
            self.menu.set((open != Some(menu)).then_some(menu));
        })
    }
}

struct UidProgress {
    database: Rc<PathBuf>,
    uid: String,
    message: Signal<Option<(String, String)>>,
    revision: Signal<u64>,
}

impl UidProgress {
    fn save(&self, id: u32, completed: bool) {
        match store::set_completion(&self.database, &self.uid, id, completed) {
            Ok(()) => {
                self.message.set(None);
                self.revision.update(|value| *value += 1);
            }
            Err(error) => self.notify(format!("保存成就失败：{error}")),
        }
    }

    fn export(&self) {
        let folder = self.database.with_file_name("achievement-exports");
        let message = match store::export(&self.database, &self.uid, &folder) {
            Ok(path) => format!("UID {} 的 UIAF v1.1 已导出：{}", self.uid, path.display()),
            Err(error) => format!("导出失败：{error}"),
        };
        self.notify(message);
    }

    fn notify(&self, message: String) {
        self.message.set(Some((self.uid.clone(), message)));
    }
}

/// Renders the offline catalog and its saved progress for the selected UID.
pub(super) fn section(
    database: Rc<PathBuf>,
    profile: Signal<Profile>,
    revision: Signal<u64>,
) -> View {
    static CATALOG: OnceLock<Result<Catalog, serde_json::Error>> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../../assets/achievement-catalog-zh-cn.json"))
    });
    let browse = Browse {
        query: signal(String::new()),
        filters: signal(Filters::default()),
        menu: signal(None),
        position: signal((String::new(), 0)),
        expanded: signal(BTreeSet::new()),
    };
    let message = signal(None::<(String, String)>);

    view()
        .gap_2()
        .child(browse.search_input(profile))
        .child(dynamic(move || {
            revision.get();
            let Some(uid) = profile.get().active_uid else {
                return view().child(text("请在角色资料中创建或选择游戏 UID"));
            };
            let content = view()
                .gap_2()
                .child(text(format!("UID {uid} 的成就进度")).font_weight(FontWeight::BOLD));
            let catalog = match catalog {
                Ok(catalog) => catalog,
                Err(error) => return content.child(text(format!("无法读取成就目录：{error}"))),
            };
            let records = match store::records(&database, &uid) {
                Ok(records) => records,
                Err(error) => return content.child(text(error)),
            };
            let progress = Rc::new(UidProgress {
                database: database.clone(),
                uid,
                message,
                revision,
            });
            let export = progress.clone();
            let message_progress = progress.clone();
            let has_records = !records.is_empty();
            let entries = Entries::new(catalog, records);
            content
                .child(text(format!("成就目录 · 原神 {}", catalog.version)))
                .child((!has_records).then(|| text("暂无成就进度")))
                .child(has_records.then(|| button("导出 UIAF v1.1", move || export.export())))
                .child(dynamic(move || {
                    message
                        .get()
                        .filter(|(uid, _)| *uid == message_progress.uid)
                        .map(|(_, value)| text(value))
                }))
                .child(dynamic(move || entries.render(&progress, browse)))
        }))
}

#[derive(Clone, Copy)]
struct Row {
    entry: Option<&'static CatalogEntry>,
    id: u32,
    record: Option<Record>,
}

impl Row {
    fn completed(self) -> bool {
        self.record.is_some_and(Record::completed)
    }

    fn category(self) -> Category {
        self.entry
            .map_or(Category::Outside, |entry| Category::Catalog(entry.category))
    }

    fn matches(self, filters: Filters, query: &str, query_id: Option<u32>) -> bool {
        (filters.category == Category::All || self.category() == filters.category)
            && filters
                .version
                .is_none_or(|version| self.entry.is_some_and(|entry| entry.version == version))
            && filters
                .completed
                .is_none_or(|completed| self.completed() == completed)
            && (query.is_empty()
                || query_id == Some(self.id)
                || self.entry.is_some_and(|entry| {
                    entry.title.contains(query) || entry.description.contains(query)
                }))
    }

    fn render(self, progress: Rc<UidProgress>) -> View {
        let id = self.id;
        let label = self
            .record
            .map_or_else(|| format!("成就 {id} · 未完成"), Record::label);
        let (label, name) = match self.entry {
            Some(entry) => {
                let title = &entry.title;
                let label = entry.stage.as_ref().map_or_else(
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
        let check = focusable_button(format!("{action}：{name}"), move |_| {
            progress.save(id, !completed);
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
        let mut line = view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(text(label).min_w(px(0.0)))
            .child(check);
        if id == 80_001 {
            line = line.test_id("achievement-row-80001");
        }
        view()
            .gap_1()
            .child(line)
            .child(
                self.entry
                    .map(|entry| text(format!("{} · v{}", entry.description, entry.version))),
            )
            .child(self.record.and_then(Record::completion_details).map(text))
    }
}

#[derive(Clone, Copy, Default)]
struct Count {
    completed: usize,
    total: usize,
}

impl Count {
    fn add(&mut self, row: Row) {
        self.total += 1;
        self.completed += usize::from(row.completed());
    }

    fn label(self, name: &str) -> String {
        format!("{name} · 已完成 {}/{}", self.completed, self.total)
    }
}

struct Entries {
    catalog: &'static Catalog,
    groups: BTreeMap<u32, Vec<Row>>,
    counts: BTreeMap<Category, Count>,
    versions: BTreeSet<&'static str>,
}

impl Entries {
    fn new(catalog: &'static Catalog, records: Vec<Record>) -> Self {
        let mut saved: BTreeMap<_, _> = records
            .into_iter()
            .map(|record| (record.id(), record))
            .collect();
        let mut entries = Self {
            catalog,
            groups: BTreeMap::new(),
            counts: BTreeMap::new(),
            versions: BTreeSet::new(),
        };
        for entry in &catalog.entries {
            let row = Row {
                entry: Some(entry),
                id: entry.id,
                record: saved.remove(&entry.id),
            };
            let group = entry
                .stage
                .as_ref()
                .map_or(entry.id, |stage| stage.first_id);
            entries.add(group, row);
            entries.versions.insert(&entry.version);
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
        self.counts.entry(row.category()).or_default().add(row);
        self.counts.entry(Category::All).or_default().add(row);
    }

    fn controls(&self, filters: Filters, browse: Browse) -> View {
        let open = browse.menu.get();
        let categories = std::iter::once((Category::All, "全部成就"))
            .chain(
                self.catalog
                    .categories
                    .iter()
                    .map(|category| (Category::Catalog(category.id), category.name.as_str())),
            )
            .chain(std::iter::once((Category::Outside, "目录外成就")));
        let category_name = categories
            .clone()
            .find(|(category, _)| *category == filters.category)
            .map_or("全部成就", |(_, name)| name);
        let version = version_label(filters.version);
        view()
            .gap_2()
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(browse.menu_button(
                        format!("分类：{category_name}"),
                        Menu::Category,
                        open,
                    ))
                    .child(browse.menu_button(format!("版本：{version}"), Menu::Version, open))
                    .children(
                        [
                            ("achievement-status-all", "全部状态", None),
                            ("achievement-status-incomplete", "仅未完成", Some(false)),
                            ("achievement-status-complete", "仅已完成", Some(true)),
                        ]
                        .into_iter()
                        .map(|(id, label, value)| {
                            selectable_button(
                                id,
                                label,
                                move || filters.completed == value,
                                move || browse.change(|filters| filters.completed = value),
                            )
                        }),
                    ),
            )
            .child(match open {
                Some(Menu::Category) => Some(view().flex_row().flex_wrap().gap_2().children(
                    categories.map(|(category, name)| {
                        let count = self.counts.get(&category).copied().unwrap_or_default();
                        button(count.label(name), move || {
                            browse.change(|filters| filters.category = category);
                        })
                    }),
                )),
                Some(Menu::Version) => Some(
                    view().flex_row().flex_wrap().gap_2().children(
                        std::iter::once(None)
                            .chain(self.versions.iter().copied().map(Some))
                            .map(|version| {
                                button(version_label(version), move || {
                                    browse.change(|filters| filters.version = version);
                                })
                            }),
                    ),
                ),
                None => None,
            })
    }

    fn render(&self, progress: &Rc<UidProgress>, browse: Browse) -> View {
        let filters = browse.filters.get();
        let query = browse.query.get();
        let query = query.trim();
        let query_id = query.parse().ok();
        let mut count = Count::default();
        let groups: Vec<_> = self
            .groups
            .iter()
            .filter_map(|(&id, rows)| {
                let matching: Vec<_> = rows
                    .iter()
                    .copied()
                    .filter(|row| row.matches(filters, query, query_id))
                    .collect();
                for &row in &matching {
                    count.add(row);
                }
                (!matching.is_empty()).then_some((id, rows.as_slice(), matching))
            })
            .collect();
        let content = view().gap_2().child(self.controls(filters, browse));
        if groups.is_empty() {
            return content.child(text("未找到匹配的成就"));
        }
        let (shown_uid, position) = browse.position.get();
        let page_count = groups.len().div_ceil(PAGE_SIZE);
        let page = if shown_uid == progress.uid {
            position.min(page_count - 1)
        } else {
            0
        };
        let page_button = |label, page| {
            let progress = progress.clone();
            button(label, move || {
                browse.position.set((progress.uid.clone(), page));
            })
        };
        let expanded = browse.expanded.get();
        content
            .child(text(format!(
                "已完成 {} 项 · 共 {} 项 · 第 {}/{page_count} 页",
                count.completed,
                count.total,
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
                    .map(|(id, rows, matching)| {
                        let progress = progress.clone();
                        let matching = matching
                            .into_iter()
                            .map(move |row| row.render(progress.clone()));
                        let Some(entry) = rows
                            .first()
                            .and_then(|row| row.entry)
                            .filter(|entry| entry.stage.is_some())
                        else {
                            return view().children(matching);
                        };
                        let open = expanded.contains(&id);
                        let completed = rows.iter().filter(|row| row.completed()).count();
                        let action = if open { "收起阶段" } else { "展开阶段" };
                        let toggle = button(
                            format!("{action}：{}（{completed}/{}）", entry.title, rows.len()),
                            move || {
                                browse.expanded.update(|expanded| {
                                    if !expanded.remove(&id) {
                                        expanded.insert(id);
                                    }
                                });
                            },
                        );
                        view()
                            .gap_2()
                            .child(toggle)
                            .child(open.then(|| view().pl_3().gap_2().children(matching)))
                    }),
            )
    }
}

fn version_label(version: Option<&str>) -> String {
    version.map_or_else(|| "全部版本".into(), |value| format!("v{value}"))
}
