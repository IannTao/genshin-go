use super::WishesContext;
use super::archive::{Archive, Group, Pool, Wish};
use super::statistics::{self, PoolStatistics, RecordFilter, RecordView};
use super::store::{self, ImportPlan};
use crate::archive_json::file_button;
use crate::keyboard::{register_input, with_scope};
use crate::launcher::{BORDER, CARD, MUTED_INK, button, selectable_button};
use crate::profile::Profile;
use nsh_base::theme;
use nsh_core::element::{SignalEquals, input, open_url, pick_paths, signal_with};
use nsh_core::file_dialog::OpenDialog;
use nsh_core::prelude::*;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const PAGE_SIZE: usize = 30;
const RECENT_FIVE_STAR_LIMIT: usize = 8;

const FIVE_STAR_COLOR: AdaptiveColor = AdaptiveColor::rgb(0x00d9_7706, 0x00fb_bf24);
const FOUR_STAR_COLOR: AdaptiveColor = AdaptiveColor::rgb(0x007c_3aed, 0x00a7_8bfa);
const THREE_STAR_COLOR: AdaptiveColor = AdaptiveColor::rgb(0x0025_63eb, 0x0060_a5fa);

#[derive(Clone, Copy, PartialEq, Eq)]
enum WishTab {
    Overview,
    History,
    Characters,
    Weapons,
}

#[derive(Clone, Copy)]
struct WishTabMeta {
    test_id: &'static str,
    label: &'static str,
    record_view: Option<RecordView>,
}

impl WishTab {
    const ALL: [Self; 4] = [
        Self::Overview,
        Self::History,
        Self::Characters,
        Self::Weapons,
    ];

    fn meta(self) -> WishTabMeta {
        match self {
            Self::Overview => WishTabMeta {
                test_id: "wish-tab-overview",
                label: "总览",
                record_view: None,
            },
            Self::History => WishTabMeta {
                test_id: "wish-tab-history",
                label: "历史",
                record_view: Some(RecordView::History),
            },
            Self::Characters => WishTabMeta {
                test_id: "wish-tab-characters",
                label: "角色",
                record_view: Some(RecordView::Characters),
            },
            Self::Weapons => WishTabMeta {
                test_id: "wish-tab-weapons",
                label: "武器",
                record_view: Some(RecordView::Weapons),
            },
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct PagePosition {
    uid: String,
    index: usize,
}

#[derive(Clone, PartialEq, Eq)]
struct UidMessage {
    uid: String,
    text: String,
}

#[derive(Clone, Copy)]
struct RecordBrowserState {
    pool_filter: Signal<Option<Pool>>,
    search_query: Signal<String>,
    page_position: Signal<PagePosition>,
}

impl RecordBrowserState {
    fn reset_page(self) {
        self.page_position.set(PagePosition::default());
    }
}

impl RecordView {
    fn heading(self, uid: &str) -> String {
        match self {
            Self::History => format!("UID {uid} 的祈愿记录"),
            Self::Characters => format!("UID {uid} 的角色祈愿记录"),
            Self::Weapons => format!("UID {uid} 的武器祈愿记录"),
        }
    }
}

struct PendingPreview {
    source_path: String,
    archive: Rc<Archive>,
    group_index: usize,
    plan: Rc<ImportPlan>,
}

#[derive(Clone)]
struct ImportControls {
    database: Rc<PathBuf>,
    input: Signal<String>,
    archive: Signal<Option<Rc<Archive>>>,
    group: Signal<usize>,
    preview: Signal<Option<Rc<PendingPreview>>>,
    message: Signal<String>,
    revision: Signal<u64>,
    open_profile: Rc<dyn Fn()>,
}

impl ImportControls {
    fn clear_loaded(&self) {
        if self.archive.get_untracked().is_some() {
            self.archive.set(None);
        }
        if self.preview.get_untracked().is_some() {
            self.preview.set(None);
        }
    }

    fn set_input(&self, value: String) {
        self.input.set(value);
        self.clear_loaded();
        self.message.set(String::new());
    }

    fn cancel_archive(&self) {
        self.clear_loaded();
        self.message.set(String::new());
    }

    fn cancel_preview(&self) {
        self.preview.set(None);
        self.archive.set(None);
        self.message
            .set("已取消 UIGF 导入预览，本机祈愿记录未变更".into());
    }

    fn load(&self, profile: Signal<Profile>) {
        self.clear_loaded();
        let input = self.input.get_untracked();
        let path = input.trim().trim_matches('"');
        if path.is_empty() {
            self.message.set("请先选择 UIGF JSON 文件".into());
            return;
        }
        match Archive::read(&PathBuf::from(path)) {
            Ok(archive) => {
                let archive = Rc::new(archive);
                self.group.set(0);
                self.message.set(String::new());
                self.archive.set(Some(archive.clone()));
                if let [group] = archive.groups.as_slice()
                    && let Some(uid) = group.uid.clone()
                    && profile.get_untracked().uids.contains(&uid)
                {
                    self.preview(archive, 0, &uid);
                }
            }
            Err(error) => self.message.set(error),
        }
    }

    fn preview(&self, archive: Rc<Archive>, group_index: usize, uid: &str) {
        self.preview.set(None);
        let Some(group) = archive.groups.get(group_index) else {
            return;
        };
        match store::preview(&self.database, uid, group) {
            Ok(plan) => {
                self.preview.set(Some(Rc::new(PendingPreview {
                    source_path: self
                        .input
                        .get_untracked()
                        .trim()
                        .trim_matches('"')
                        .to_owned(),
                    archive,
                    group_index,
                    plan: Rc::new(plan),
                })));
                self.message.set(String::new());
            }
            Err(error) => self.message.set(error),
        }
    }

    fn confirm(&self, pending: &Rc<PendingPreview>) {
        if !self
            .preview
            .get_untracked()
            .is_some_and(|current| Rc::ptr_eq(&current, pending))
        {
            return;
        }
        self.preview.set(None);
        let group = &pending.archive.groups[pending.group_index];
        match store::import(&self.database, group, &pending.plan) {
            Ok(backup) => {
                self.archive.set(None);
                self.revision.update(|revision| *revision += 1);
                self.message.set(pending.plan.result_summary(&backup));
            }
            Err(error) => self.message.set(format!("导入失败：{error}")),
        }
    }

    fn file_input(&self, profile: Signal<Profile>) -> impl IntoElement {
        let value = self.input;
        let edit = self.clone();
        let browse = self.clone();
        let load = self.clone();
        view()
            .gap_2()
            .child(register_input(
                input()
                    .test_id("uigf-file")
                    .label("UIGF JSON 文件路径")
                    .placeholder("UIGF v4.0–v4.2 JSON 文件路径")
                    .h_10()
                    .px_3()
                    .bg(move || theme().secondary)
                    .value(move || value.get())
                    .on_change(move |value: &str| edit.set_input(value.to_owned())),
            ))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(file_button("UIGF", move |result| match result {
                        Ok(path) => {
                            browse.set_input(path.to_string_lossy().into_owned());
                            browse.load(profile);
                        }
                        Err(error) => browse.message.set(error),
                    }))
                    .child(button("读取 UIGF 文件", move || load.load(profile))),
            )
    }

    fn loaded_groups(&self, profile: Signal<Profile>) -> impl IntoElement {
        let controls = self.clone();
        dynamic(move || {
            let archive = controls.archive.get()?;
            if controls.preview.get().is_some() {
                return None;
            }
            let index = controls.group.get();
            let mut content = view().p_4().rounded(px(10.0)).bg(CARD).gap_2();
            if !archive.skipped.is_empty() {
                content = content.child(text(format!(
                    "已跳过其他游戏数据：{}",
                    archive.skipped.join("、")
                )));
            }
            let Some(group) = archive.groups.get(index) else {
                return Some(
                    content
                        .child(text("此文件没有原神祈愿记录"))
                        .child(cancel_archive_button(&controls)),
                );
            };
            let count: usize = archive.groups.iter().map(|group| group.list.len()).sum();
            Some(
                content
                    .child(text(format!(
                        "已读取 {count} 条原神祈愿记录（UIGF {}）",
                        archive.version
                    )))
                    .child(group_options(&archive, index, &controls))
                    .child(target_options(group, &archive, index, profile, &controls))
                    .child(cancel_archive_button(&controls)),
            )
        })
    }

    fn preview_panel(&self, pending: &Rc<PendingPreview>) -> View {
        let group = &pending.archive.groups[pending.group_index];
        let source_uid = group
            .uid
            .as_deref()
            .map_or_else(|| "UID 无法识别".to_owned(), |uid| format!("UID {uid}"));
        let can_reselect_group = pending.archive.groups.len() > 1 || group.uid.is_none();
        let confirm = self.clone();
        let confirm_pending = pending.clone();
        let back = self.clone();
        let cancel = self.clone();

        view()
            .test_id("wish-import-preview")
            .p_4()
            .rounded(px(10.0))
            .bg(CARD)
            .gap_2()
            .child(
                text("UIGF 导入预览")
                    .text_size(px(18.0))
                    .font_weight(FontWeight::BOLD),
            )
            .child(
                (!pending.source_path.is_empty())
                    .then(|| text(format!("来源文件：{}", pending.source_path))),
            )
            .child(text(format!(
                "来源格式：UIGF {} · 记录组 {}（{source_uid}，共 {} 条）· 原始时区 {}",
                pending.archive.version,
                pending.group_index + 1,
                group.list.len(),
                group.timezone_label()
            )))
            .child((!pending.archive.skipped.is_empty()).then(|| {
                text(format!(
                    "已跳过其他游戏数据：{}",
                    pending.archive.skipped.join("、")
                ))
            }))
            .child(text(format!(
                "目标数据空间：UID {}（仅写入该 UID，不影响其他 UID）",
                pending.plan.uid
            )))
            .child(text(pending.plan.summary()))
            .child(
                text(
                    "按记录 ID 去重，冲突记录将跳过并保留本机记录；确认导入前将自动备份目标 UID 的现有祈愿记录。",
                )
                .text_color(MUTED_INK),
            )
            .child(
                pending
                    .plan
                    .has_conflicts()
                    .then(|| text("冲突记录将跳过，已保存记录会保留")),
            )
            .child(
                (!pending.plan.has_changes()).then(|| text("没有可导入的新增记录")),
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(pending.plan.has_changes().then(|| {
                        button("备份并确认导入", move || {
                            confirm.confirm(&confirm_pending);
                        })
                    }))
                    .child(can_reselect_group.then(|| {
                        button("返回选择记录组", move || {
                            back.preview.set(None);
                            back.message.set(String::new());
                        })
                    }))
                    .child(button("取消预览", move || cancel.cancel_preview())),
            )
    }
}

fn cancel_archive_button(controls: &ImportControls) -> impl IntoElement {
    let controls = controls.clone();
    button("取消导入", move || controls.cancel_archive())
}

fn group_options(
    archive: &Archive,
    selected: usize,
    controls: &ImportControls,
) -> impl IntoElement {
    view()
        .gap_1()
        .child(
            text(format!("当前已选：记录组 {}", selected + 1))
                .text_size(px(13.0))
                .text_color(MUTED_INK),
        )
        .child(view().flex_row().flex_wrap().gap_2().children(
            archive.groups.iter().enumerate().map(|(index, group)| {
                let label = group.uid.as_deref().map_or_else(
                    || {
                        format!(
                            "记录组 {}（UID 无法识别 · {} 条）",
                            index + 1,
                            group.list.len()
                        )
                    },
                    |uid| {
                        format!(
                            "记录组 {}（UID {uid} · {} 条）",
                            index + 1,
                            group.list.len()
                        )
                    },
                );
                if index == selected {
                    text(format!("已选{label}")).into_element()
                } else {
                    let group_signal = controls.group;
                    let preview = controls.preview;
                    button(label, move || {
                        preview.set(None);
                        group_signal.set(index);
                    })
                    .into_element()
                }
            }),
        ))
}

fn target_options(
    group: &Group,
    archive: &Rc<Archive>,
    index: usize,
    profile: Signal<Profile>,
    controls: &ImportControls,
) -> impl IntoElement {
    let mut targets = profile.get().uids;
    let instruction = if let Some(uid) = &group.uid {
        targets.retain(|target| target == uid);
        targets
            .is_empty()
            .then(|| format!("请先创建 UID {uid} 的数据空间"))
    } else if targets.is_empty() {
        Some("文件 UID 无法识别，请先创建一个 UID 数据空间".to_owned())
    } else {
        Some("文件 UID 无法识别，请明确选择导入目标".to_owned())
    };
    let open_profile = controls.open_profile.clone();
    view().gap_2().child(instruction.map(text)).child(
        view()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .children(targets.iter().cloned().map(|uid| {
                let controls = controls.clone();
                let archive = archive.clone();
                button(format!("预览导入至 UID {uid}"), move || {
                    controls.preview(archive.clone(), index, &uid);
                })
                .into_element()
            }))
            .child(
                targets
                    .is_empty()
                    .then(|| button("前往角色资料", move || open_profile())),
            ),
    )
}

/// Renders file selection, focused import preview, overview statistics, and filtered wish history.
pub(super) fn section(context: WishesContext) -> View {
    let database = match context.database {
        Ok(path) => Rc::new(path),
        Err(error) => return view().gap_2().child(text(error)),
    };
    let profile = context.profile;
    let revision = context.revision;
    let open_profile = context.open_profile;
    let is_narrow = context.is_narrow;

    let controls = ImportControls {
        database: database.clone(),
        input: signal(String::new()),
        archive: signal_with(None, SignalEquals::Never),
        group: signal(0),
        preview: signal_with(None, SignalEquals::Never),
        message: signal(String::new()),
        revision,
        open_profile: open_profile.clone(),
    };
    let tab = signal(WishTab::Overview);
    let browser = RecordBrowserState {
        pool_filter: signal(None::<Pool>),
        search_query: signal(String::new()),
        page_position: signal(PagePosition::default()),
    };
    let export_message: Signal<Option<UidMessage>> = signal(None);
    let owner = Owner::current();

    let in_preview = computed(move || controls.preview.get().is_some());
    let main_controls = controls.clone();
    let main_workspace = with_scope(
        move || !in_preview.get_untracked(),
        move || {
            view()
                .gap_3()
                .style_when(move || in_preview.get(), Styled::hidden)
                .child(main_controls.file_input(profile))
                .child(main_controls.loaded_groups(profile))
                .child(status_text(main_controls.message))
                .child(module_body(ModuleBodyArgs {
                    database: database.clone(),
                    profile,
                    revision,
                    tab,
                    browser,
                    export_message,
                    owner,
                    open_profile: open_profile.clone(),
                    is_narrow: is_narrow.clone(),
                }))
        },
    );

    view()
        .gap_3()
        .child(context_bar(profile, in_preview))
        .child(dynamic(move || {
            controls
                .preview
                .get()
                .map(|pending| controls.preview_panel(&pending))
        }))
        .child(main_workspace)
}

#[derive(Clone)]
struct ModuleBodyArgs {
    database: Rc<PathBuf>,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    tab: Signal<WishTab>,
    browser: RecordBrowserState,
    export_message: Signal<Option<UidMessage>>,
    owner: Owner,
    open_profile: Rc<dyn Fn()>,
    is_narrow: Rc<dyn Fn() -> bool>,
}

fn context_bar(profile: Signal<Profile>, in_preview: Memo<bool>) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(text(move || {
            profile.get().active_uid.map_or_else(
                || "尚未选择游戏 UID".into(),
                |uid| format!("当前游戏 UID：{uid}"),
            )
        }))
        .child(dynamic(move || {
            (!in_preview.get()).then(|| {
                button("UIGF 数据格式规范", || {
                    drop(open_url("https://uigf.org/zh/standards/UIGF.html"));
                })
            })
        }))
}

fn status_text(message: Signal<String>) -> impl IntoElement {
    dynamic(move || {
        let value = message.get();
        (!value.is_empty()).then(|| text(value).w_full().min_w(px(0.0)))
    })
}

fn module_body(args: ModuleBodyArgs) -> View {
    let tabs = view()
        .test_id("wish-tabs")
        .flex_row()
        .flex_wrap()
        .gap_2()
        .children(WishTab::ALL.map(|target| {
            let meta = target.meta();
            selectable_button(
                meta.test_id,
                meta.label,
                move || args.tab.get() == target,
                move || {
                    args.tab.set(target);
                    args.browser.reset_page();
                },
            )
            .into_element()
        }));

    view()
        .gap_3()
        .child(tabs)
        .child(dynamic(move || {
            args.revision.get();
            let Some(uid) = args.profile.get().active_uid else {
                let open_profile = args.open_profile.clone();
                return view()
                    .gap_2()
                    .child(text("尚未选择游戏 UID，暂无祈愿记录").font_weight(FontWeight::BOLD))
                    .child(text(
                        "下一步：前往「角色资料」创建或选择 9 至 10 位游戏 UID 数据空间，再返回此页导入 UIGF 祈愿记录。",
                    ))
                    .child(button("前往角色资料", move || open_profile()));
            };
            let records = match store::load_uid(&args.database, &uid) {
                Ok(records) => records,
                Err(error) => return view().gap_2().child(text(error)),
            };
            if records.is_empty() {
                return view()
                    .gap_2()
                    .child(text(format!("UID {uid} 的祈愿分析")).font_weight(FontWeight::BOLD))
                    .child(text("暂无祈愿记录"))
                    .child(text(format!(
                        "UID {uid} 暂无祈愿记录。下一步：在上方选择或输入 UIGF v4.0–v4.2 JSON 文件并完成预览导入。"
                    )));
            }
            let export_controls =
                export_bar(args.owner, &args.database, &uid, args.export_message);
            let active_view = match args.tab.get().meta().record_view {
                None => overview_section(&uid, &records, args.is_narrow.clone()),
                Some(record_view) => records_section(&uid, record_view, &records, args.browser),
            };
            view().gap_3().child(export_controls).child(active_view)
        }))
}

fn export_bar(
    owner: Owner,
    database: &Rc<PathBuf>,
    uid: &str,
    export_message: Signal<Option<UidMessage>>,
) -> View {
    let default_database = database.clone();
    let default_uid = uid.to_owned();
    let picker_database = database.clone();
    let picker_uid = uid.to_owned();
    let message_uid = uid.to_owned();
    view()
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(button("导出 UIGF v4.2", move || {
                    let folder = default_database.with_file_name("wish-exports");
                    export_to(&default_database, &default_uid, &folder, export_message);
                }))
                .child(export_picker(
                    owner,
                    picker_database,
                    picker_uid,
                    export_message,
                )),
        )
        .child(dynamic(move || {
            export_message
                .get()
                .filter(|message| message.uid == message_uid)
                .map(|message| text(message.text).w_full().min_w(px(0.0)))
        }))
}

fn overview_section(uid: &str, records: &[Wish], is_narrow: Rc<dyn Fn() -> bool>) -> View {
    let pools = match statistics::summarize(records) {
        Ok(pools) => Rc::new(pools),
        Err(error) => return view().gap_2().child(text(error)),
    };
    let grid_pools = pools.clone();
    view()
        .gap_3()
        .child(
            text(format!("UID {uid} 的祈愿统计 · 共 {} 抽", records.len()))
                .font_weight(FontWeight::BOLD),
        )
        .child(
            text(
                "保底估算要求最近一次对应星级至今的同池记录完整；历史缺失或存在星级未知记录时，仅能确定已导入末尾至少未出货的抽数范围，UIGF 无法确认是否漏抽或漏导入。",
            )
            .text_color(MUTED_INK),
        )
        .child(
            text("集录祈愿与溯光祈愿共享 90 抽保底（UIGF 代码 500），估算需要两个祈愿的完整近期记录。")
                .text_color(MUTED_INK),
        )
        .child(dynamic(move || {
            let narrow = is_narrow();
            let mut grid = view().test_id("wish-overview-grid").gap_3();
            if !narrow {
                grid = grid.flex_row().flex_wrap();
            }
            grid.children(
                grid_pools
                    .iter()
                    .map(|(&pool, stats)| pool_card(pool, stats, narrow).into_element()),
            )
        }))
}

fn pool_card(pool: Pool, stats: &PoolStatistics, narrow: bool) -> View {
    let meta = pool.meta();
    let total = stats.total();
    let recent = stats.recent_five_stars();
    let shown_recent = recent.len().min(RECENT_FIVE_STAR_LIMIT);
    let extra_recent = recent.len().saturating_sub(RECENT_FIVE_STAR_LIMIT);

    let mut card = view()
        .test_id(meta.card_test_id)
        .p_4()
        .rounded(px(10.0))
        .bg(CARD)
        .gap_2();
    card = if narrow {
        card.w_full().min_w(px(0.0))
    } else {
        card.flex_1().min_w(px(236.0))
    };

    card.child(
        text(meta.label)
            .text_size(px(16.0))
            .font_weight(FontWeight::BOLD),
    )
    .child(text(format!("总抽数：{total} 抽")))
    .child(text(stats.five_pity_label(pool)).w_full().min_w(px(0.0)))
    .child(text(stats.four_pity_label()).w_full().min_w(px(0.0)))
    .child(rarity_bar(stats))
    .child(text(stats.rarity_label(pool)).w_full().min_w(px(0.0)))
    .child(
        text(stats.distribution_label())
            .text_size(px(13.0))
            .text_color(MUTED_INK)
            .w_full()
            .min_w(px(0.0)),
    )
    .child((pool == Pool::ChronicledAndLightrace).then(|| {
        text("集录与溯光共享保底，估算需要两个祈愿的完整近期记录。")
            .text_size(px(13.0))
            .text_color(MUTED_INK)
            .w_full()
            .min_w(px(0.0))
    }))
    .child(text("近期五星").font_weight(FontWeight::BOLD))
    .child(if recent.is_empty() {
        text("暂无五星记录").text_color(MUTED_INK).into_element()
    } else {
        view()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .children(recent.iter().take(shown_recent).map(|item| {
                view()
                    .px_2()
                    .py_1()
                    .rounded(px(6.0))
                    .bg(BORDER)
                    .child(text(item.label()).text_size(px(13.0)))
                    .into_element()
            }))
            .into_element()
    })
    .child((extra_recent > 0).then(|| {
        text(format!(
            "另含 {extra_recent} 条更早的五星记录，可在「历史」或「角色／武器」视图查看"
        ))
        .text_size(px(12.0))
        .text_color(MUTED_INK)
    }))
}

fn rarity_bar(stats: &PoolStatistics) -> View {
    let ratios = stats.rarity_ratios();
    let colors = [
        FIVE_STAR_COLOR,
        FOUR_STAR_COLOR,
        THREE_STAR_COLOR,
        MUTED_INK,
    ];
    view()
        .w_full()
        .h(px(8.0))
        .rounded(px(4.0))
        .overflow_hidden()
        .flex_row()
        .bg(BORDER)
        .children(
            ratios
                .into_iter()
                .zip(colors)
                .filter(|(width, _)| *width > 0.0)
                .map(|(width, color)| view().h_full().w(relative(width)).bg(color).into_element()),
        )
}

fn records_section(
    uid: &str,
    record_view: RecordView,
    records: &[Wish],
    browser: RecordBrowserState,
) -> View {
    let uid = uid.to_owned();
    let records: Rc<[Wish]> = records.into();
    let heading = record_view.heading(&uid);
    view()
        .gap_2()
        .child(text(heading).font_weight(FontWeight::BOLD))
        .child(record_filter_bar(browser))
        .child(dynamic(move || {
            record_results_list(&uid, record_view, &records, browser)
        }))
}

fn record_filter_bar(browser: RecordBrowserState) -> View {
    let filter_chips = view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(selectable_button(
            "wish-filter-pool-all",
            "全部卡池",
            move || browser.pool_filter.get().is_none(),
            move || {
                browser.pool_filter.set(None);
                browser.reset_page();
            },
        ))
        .children(Pool::ALL.map(|pool| {
            let meta = pool.meta();
            selectable_button(
                meta.filter_test_id,
                meta.label,
                move || browser.pool_filter.get() == Some(pool),
                move || {
                    browser.pool_filter.set(Some(pool));
                    browser.reset_page();
                },
            )
            .into_element()
        }));

    let search_input = register_input(
        input()
            .test_id("wish-search")
            .label("筛选祈愿记录")
            .placeholder("按名称、物品 ID、卡池或记录 ID 筛选")
            .h_10()
            .px_3()
            .bg(move || theme().secondary)
            .value(move || browser.search_query.get())
            .on_change(move |value: &str| {
                browser.search_query.set(value.to_owned());
                browser.reset_page();
            }),
    );

    let clear_filters = dynamic(move || {
        (browser.pool_filter.get().is_some() || !browser.search_query.get().trim().is_empty()).then(
            || {
                button("清空筛选", move || {
                    browser.pool_filter.set(None);
                    browser.search_query.set(String::new());
                    browser.reset_page();
                })
            },
        )
    });

    view()
        .gap_2()
        .child(filter_chips)
        .child(search_input)
        .child(clear_filters)
}

fn record_results_list(
    uid: &str,
    record_view: RecordView,
    records: &[Wish],
    browser: RecordBrowserState,
) -> View {
    let position = browser.page_position.get();
    let index = if position.uid == uid {
        position.index
    } else {
        0
    };
    let filtered = statistics::filter_records(
        records,
        &RecordFilter {
            view: record_view,
            pool: browser.pool_filter.get(),
            query: browser.search_query.get(),
        },
    );
    if filtered.is_empty() {
        return view().child(text("当前筛选条件下没有匹配的祈愿记录"));
    }
    let total = filtered.len();
    let page_count = total.div_ceil(PAGE_SIZE);
    let index = index.min(page_count - 1);
    let previous_uid = uid.to_owned();
    let next_uid = uid.to_owned();
    view()
        .gap_2()
        .child(text(format!(
            "共 {total} 条 · 第 {}/{page_count} 页 · 时间 UTC",
            index + 1
        )))
        .children(
            filtered
                .into_iter()
                .skip(index * PAGE_SIZE)
                .take(PAGE_SIZE)
                .map(|wish| text(wish.label()).w_full().min_w(px(0.0)).into_element()),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child((index > 0).then(|| {
                    button("上一页", move || {
                        browser.page_position.set(PagePosition {
                            uid: previous_uid.clone(),
                            index: index - 1,
                        });
                    })
                }))
                .child((index + 1 < page_count).then(|| {
                    button("下一页", move || {
                        browser.page_position.set(PagePosition {
                            uid: next_uid.clone(),
                            index: index + 1,
                        });
                    })
                })),
        )
}

fn export_to(database: &Path, uid: &str, folder: &Path, message: Signal<Option<UidMessage>>) {
    let text = match store::export(database, uid, folder) {
        Ok(path) => format!("UID {uid} 的 UIGF v4.2 已导出：{}", path.display()),
        Err(error) => format!("导出失败：{error}"),
    };
    message.set(Some(UidMessage {
        uid: uid.to_owned(),
        text,
    }));
}

fn export_picker(
    owner: Owner,
    database: Rc<PathBuf>,
    uid: String,
    message: Signal<Option<UidMessage>>,
) -> impl IntoElement {
    button("导出到其他目录", move || {
        let database = database.clone();
        let uid = uid.clone();
        owner.run(move || {
            let request = pick_paths(OpenDialog::folders().title("选择 UIGF 导出目录"));
            spawn(async move {
                match request.await {
                    Ok(Some(paths)) => {
                        if let Some(folder) = paths.first() {
                            export_to(&database, &uid, folder, message);
                        }
                    }
                    Ok(None) => (),
                    Err(error) => message.set(Some(UidMessage { uid, text: error })),
                }
            });
        });
    })
}
