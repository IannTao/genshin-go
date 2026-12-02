use super::WishesContext;
use super::archive::{Archive, Group, Pool, Wish};
use super::statistics::{self, PoolStatistics, RecordFilter};
use super::store;
use crate::archive_json::file_button;
use crate::keyboard::{FocusHandle, register_input, restore_focus, with_modal_scope, with_scope};
use crate::launcher::{
    ACCENT, BORDER, CARD, INK, MUTED_INK, button, focusable_button, selectable_button,
};
use crate::profile::Profile;
use nsh_base::theme;
use nsh_core::element::{
    KeyOptions, SignalEquals, input, on_key_with, open_url, pick_paths, signal_with,
};
use nsh_core::file_dialog::OpenDialog;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use std::path::Path;
use std::rc::Rc;

const PAGE_SIZE: usize = 30;
const RECENT_FIVE_STAR_LIMIT: usize = 8;

const FIVE_STAR_COLOR: AdaptiveColor = AdaptiveColor::rgb(0x00d9_7706, 0x00fb_bf24);
const FOUR_STAR_COLOR: AdaptiveColor = AdaptiveColor::rgb(0x007c_3aed, 0x00a7_8bfa);
const THREE_STAR_COLOR: AdaptiveColor = AdaptiveColor::rgb(0x0025_63eb, 0x0060_a5fa);
const DIALOG_BACKDROP: AdaptiveColor = AdaptiveColor::rgb(0x0026_3744, 0x0009_0e14);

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

struct PendingImport {
    source_path: String,
    archive: Rc<Archive>,
}

#[derive(Clone)]
struct ImportControls {
    db: crate::local_db::LocalDb,
    input: Signal<String>,
    panel_open: Signal<bool>,
    pending: Signal<Option<Rc<PendingImport>>>,
    group: Signal<usize>,
    target: Signal<String>,
    message: Signal<String>,
    revision: Signal<u64>,
    open_profile: Rc<dyn Fn()>,
    start_handle: Signal<Option<FocusHandle>>,
}

impl ImportControls {
    fn clear_loaded(&self) {
        if self.pending.get_untracked().is_some() {
            self.pending.set(None);
        }
        self.group.set(0);
        self.target.set(String::new());
    }

    fn set_input(&self, value: String) {
        self.input.set(value);
        self.clear_loaded();
        self.message.set(String::new());
    }

    fn toggle_panel(&self) {
        if self.panel_open.get_untracked() {
            self.panel_open.set(false);
            self.clear_loaded();
            self.input.set(String::new());
            self.message.set(String::new());
        } else {
            self.panel_open.set(true);
        }
    }

    fn cancel_panel(&self) {
        self.panel_open.set(false);
        self.clear_loaded();
        self.input.set(String::new());
        self.message.set(String::new());
    }

    fn read(&self, profile: Signal<Profile>) {
        self.message.set(String::new());
        self.clear_loaded();
        let raw = self.input.get_untracked();
        let path = raw.trim().trim_matches('"').to_owned();
        if path.is_empty() {
            self.message.set("请先选择 UIGF JSON 文件".into());
            return;
        }
        match Archive::read(Path::new(&path)) {
            Ok(archive) => {
                if archive.groups.is_empty() {
                    self.message.set("该文件不包含原神祈愿记录".into());
                    return;
                }
                let archive = Rc::new(archive);
                let profile_state = profile.get_untracked();
                if let [group] = archive.groups.as_slice()
                    && let Some(uid) = group.uid.as_deref()
                    && profile_state.uids.iter().any(|candidate| candidate == uid)
                {
                    self.import_direct(&archive, 0, uid);
                    return;
                }
                self.group.set(0);
                self.target.set(default_target(&archive, 0, &profile_state));
                self.pending.set(Some(Rc::new(PendingImport {
                    source_path: path,
                    archive,
                })));
            }
            Err(error) => self.message.set(error),
        }
    }

    fn import_direct(&self, archive: &Rc<Archive>, index: usize, uid: &str) {
        let Some(group) = archive.groups.get(index) else {
            return;
        };
        let plan = match store::preview(&self.db, uid, group) {
            Ok(plan) => plan,
            Err(error) => {
                self.message.set(error);
                return;
            }
        };
        if !plan.has_changes() {
            self.message.set(with_skipped_note(
                archive,
                format!(
                    "{}。没有可导入的新增记录，本机祈愿记录未变更",
                    plan.summary()
                ),
            ));
            return;
        }
        match store::import(&self.db, group, &plan) {
            Ok(backup) => {
                self.panel_open.set(false);
                self.input.set(String::new());
                if self.pending.get_untracked().is_some() {
                    self.pending.set(None);
                }
                self.revision.update(|revision| *revision += 1);
                self.message
                    .set(with_skipped_note(archive, plan.result_summary(&backup)));
            }
            Err(error) => self.message.set(format!("导入失败：{error}")),
        }
    }

    fn select_group(&self, index: usize, profile: Signal<Profile>) {
        self.group.set(index);
        if let Some(pending) = self.pending.get_untracked() {
            let target = default_target(&pending.archive, index, &profile.get_untracked());
            self.target.set(target);
        }
    }

    fn confirm_pending(&self, pending: &Rc<PendingImport>, profile: Signal<Profile>) {
        if !self
            .pending
            .get_untracked()
            .is_some_and(|current| Rc::ptr_eq(&current, pending))
        {
            return;
        }
        let index = self.group.get_untracked();
        let Some(group) = pending.archive.groups.get(index) else {
            return;
        };
        let Some(uid) = effective_target(
            &pending.archive,
            index,
            &profile.get_untracked(),
            &self.target.get_untracked(),
        ) else {
            self.message.set("请选择目标游戏 UID".into());
            return;
        };
        let plan = match store::preview(&self.db, &uid, group) {
            Ok(plan) => plan,
            Err(error) => {
                self.message.set(error);
                return;
            }
        };
        if !plan.has_changes() {
            self.pending.set(None);
            self.message.set(format!(
                "{}。没有可导入的新增记录，本机祈愿记录未变更",
                plan.summary()
            ));
            return;
        }
        match store::import(&self.db, group, &plan) {
            Ok(backup) => {
                self.pending.set(None);
                self.panel_open.set(false);
                self.input.set(String::new());
                self.revision.update(|revision| *revision += 1);
                self.message.set(plan.result_summary(&backup));
            }
            Err(error) => self.message.set(format!("导入失败：{error}")),
        }
    }

    fn cancel_pending(&self) {
        if self.pending.get_untracked().is_none() {
            return;
        }
        self.pending.set(None);
        self.message
            .set("已取消 UIGF 导入，本机祈愿记录未变更".into());
    }

    fn open_profile_action(&self) {
        self.pending.set(None);
        self.panel_open.set(false);
        (self.open_profile)();
    }

    fn import_panel(&self, profile: Signal<Profile>) -> View {
        let value = self.input;
        let panel_open = self.panel_open;
        let edit = self.clone();
        let browse = self.clone();
        let cancel = self.clone();
        let load = self.clone();
        let (start, handle) = focusable_button("开始导入", move |_| load.read(profile));
        self.start_handle.set(handle);
        view()
            .test_id("wish-import-panel")
            .p_3()
            .rounded(px(10.0))
            .bg(CARD)
            .gap_2()
            .style_when(move || !panel_open.get(), Styled::hidden)
            .child(
                text("导入 UIGF v4.0–v4.2")
                    .font_weight(FontWeight::BOLD)
                    .w_full()
                    .min_w(px(0.0)),
            )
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
                            browse.read(profile);
                        }
                        Err(error) => browse.message.set(error),
                    }))
                    .child(start.test_id("wish-import-start"))
                    .child(button("取消", move || cancel.cancel_panel())),
            )
    }

    fn pending_body(&self, pending: &Rc<PendingImport>, profile: Signal<Profile>) -> View {
        let group_controls = self.clone();
        let group_pending = pending.clone();
        let timezone_controls = self.clone();
        let timezone_pending = pending.clone();
        let target_controls = self.clone();
        let target_pending = pending.clone();
        let plan_controls = self.clone();
        let plan_pending = pending.clone();
        view()
            .gap_2()
            .child(text("原神记录组").font_weight(FontWeight::BOLD))
            .child(dynamic(move || {
                let selected = group_controls.group.get();
                view().flex_row().flex_wrap().gap_2().children(
                    group_pending
                        .archive
                        .groups
                        .iter()
                        .enumerate()
                        .map(|(index, group)| {
                            let label = group_label(index, group);
                            if index == selected {
                                text(format!("已选{label}")).into_element()
                            } else {
                                let controls = group_controls.clone();
                                button(label, move || {
                                    controls.select_group(index, profile);
                                })
                                .into_element()
                            }
                        }),
                )
            }))
            .child(dynamic(move || {
                let index = timezone_controls.group.get();
                timezone_pending.archive.groups.get(index).map(|group| {
                    text(format!("原始时区：{}", group.timezone_label()))
                        .text_size(px(13.0))
                        .text_color(MUTED_INK)
                })
            }))
            .child(text("目标游戏 UID").font_weight(FontWeight::BOLD))
            .child(dynamic(move || {
                target_controls.target_area(&target_pending, profile)
            }))
            .child(dynamic(move || {
                plan_controls.plan_area(&plan_pending, profile)
            }))
    }

    fn target_area(&self, pending: &Rc<PendingImport>, profile: Signal<Profile>) -> View {
        let profile_state = profile.get();
        let index = self.group.get();
        let Some(group) = pending.archive.groups.get(index) else {
            return view();
        };
        match group.uid.as_deref() {
            Some(uid) => {
                if profile_state.uids.iter().any(|candidate| candidate == uid) {
                    view().child(text(format!(
                        "目标 UID：{uid}（仅写入该 UID，不影响其他 UID）"
                    )))
                } else {
                    let controls = self.clone();
                    view()
                        .gap_2()
                        .child(text(format!("请先创建 UID {uid} 的数据空间")))
                        .child(button("前往角色资料", move || {
                            controls.open_profile_action();
                        }))
                }
            }
            None => {
                if profile_state.uids.is_empty() {
                    let controls = self.clone();
                    view()
                        .gap_2()
                        .child(text("文件 UID 无法识别，请先创建一个 UID 数据空间"))
                        .child(button("前往角色资料", move || {
                            controls.open_profile_action();
                        }))
                } else {
                    let selected = effective_target(
                        &pending.archive,
                        index,
                        &profile_state,
                        &self.target.get(),
                    );
                    let controls = self.clone();
                    view()
                        .gap_2()
                        .child(text("文件 UID 无法识别，请明确选择导入目标"))
                        .child(view().flex_row().flex_wrap().gap_2().children(
                            profile_state.uids.iter().map(|uid| {
                                let controls = controls.clone();
                                let target = uid.clone();
                                if selected.as_deref() == Some(uid.as_str()) {
                                    text(format!("已选目标 UID {uid}")).into_element()
                                } else {
                                    button(format!("导入至 UID {uid}"), move || {
                                        controls.target.set(target.clone());
                                    })
                                    .into_element()
                                }
                            }),
                        ))
                }
            }
        }
    }

    fn plan_area(&self, pending: &Rc<PendingImport>, profile: Signal<Profile>) -> View {
        let profile_state = profile.get();
        let index = self.group.get();
        let Some(group) = pending.archive.groups.get(index) else {
            return view();
        };
        let Some(uid) =
            effective_target(&pending.archive, index, &profile_state, &self.target.get())
        else {
            return view().child(text("请选择目标 UID 后再导入").text_color(MUTED_INK));
        };
        let mut area = view().gap_2();
        match store::preview(&self.db, &uid, group) {
            Ok(plan) => {
                area = area.child(text(plan.summary()));
                if plan.has_conflicts() {
                    area =
                        area.child(text("冲突记录将跳过，已保存记录会保留").text_color(MUTED_INK));
                }
                if plan.has_changes() {
                    let controls = self.clone();
                    let plan_pending = pending.clone();
                    area = area.child(button("备份并导入", move || {
                        controls.confirm_pending(&plan_pending, profile);
                    }));
                } else {
                    area = area.child(text("没有可导入的新增记录").text_color(MUTED_INK));
                }
            }
            Err(error) => area = area.child(text(error)),
        }
        area.child(
            text("确认后将先备份目标 UID 的现有祈愿记录，再直接写入新增记录。")
                .text_size(px(13.0))
                .text_color(MUTED_INK)
                .w_full()
                .min_w(px(0.0)),
        )
    }

    fn import_dialog(
        &self,
        pending: &Rc<PendingImport>,
        profile: Signal<Profile>,
    ) -> nsh_core::element::Modal {
        let controls = self.clone();
        let trigger = controls.start_handle.get_untracked();
        with_modal_scope(trigger, move || {
            let escape_controls = controls.clone();
            on_key_with(
                "escape",
                KeyOptions {
                    when: When::Always,
                    ..KeyOptions::default()
                },
                move |_| escape_controls.cancel_pending(),
            );

            let cancel_controls = controls.clone();
            let (cancel_button, cancel_handle) =
                focusable_button("取消导入", move |_| cancel_controls.cancel_pending());
            restore_focus(cancel_handle);

            let body_controls = controls.clone();
            let body_pending = pending.clone();
            let backdrop_color = DIALOG_BACKDROP.opacity(0.45);
            let cancel_modal = controls;
            nsh_base::dialog()
                .test_id("wish-import-dialog")
                .role(AccessibilityRole::AlertDialog)
                .label("选择 UIGF 导入归属")
                .close_on_escape(true)
                .close_on_backdrop_press(false)
                .on_cancel(move || cancel_modal.cancel_pending())
                .flex_1()
                .w_full()
                .h_full()
                .bg(backdrop_color)
                .items_center()
                .justify_center()
                .p_4()
                .child(
                    view()
                        .test_id("wish-import-card")
                        .w_full()
                        .max_w(px(560.0))
                        .p(px(24.0))
                        .gap(px(14.0))
                        .rounded(px(12.0))
                        .bg(CARD)
                        .border_1()
                        .border_color(BORDER)
                        .child(
                            text("选择 UIGF 导入归属")
                                .w_full()
                                .min_w(px(0.0))
                                .text_size(px(19.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(INK),
                        )
                        .child(
                            text(format!("来源文件：{}", pending.source_path))
                                .w_full()
                                .min_w(px(0.0))
                                .text_size(px(13.0))
                                .text_color(MUTED_INK),
                        )
                        .child(
                            text(format!("来源格式：UIGF {}", pending.archive.version))
                                .w_full()
                                .min_w(px(0.0))
                                .text_size(px(13.0))
                                .text_color(MUTED_INK),
                        )
                        .child((!pending.archive.skipped.is_empty()).then(|| {
                            text(format!(
                                "已跳过其他游戏数据：{}",
                                pending.archive.skipped.join("、")
                            ))
                            .w_full()
                            .min_w(px(0.0))
                            .text_size(px(13.0))
                            .text_color(MUTED_INK)
                        }))
                        .child(body_controls.pending_body(&body_pending, profile))
                        .child(
                            view()
                                .w_full()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .justify_end()
                                .gap(px(10.0))
                                .child(cancel_button.test_id("wish-import-cancel")),
                        ),
                )
        })
    }
}

fn with_skipped_note(archive: &Archive, text: String) -> String {
    if archive.skipped.is_empty() {
        text
    } else {
        format!("已跳过其他游戏数据：{}。{text}", archive.skipped.join("、"))
    }
}

fn default_target(archive: &Archive, index: usize, profile: &Profile) -> String {
    let Some(group) = archive.groups.get(index) else {
        return String::new();
    };
    match group.uid.as_deref() {
        Some(uid) if profile.uids.iter().any(|candidate| candidate == uid) => uid.to_owned(),
        Some(_) | None => String::new(),
    }
}

fn effective_target(
    archive: &Archive,
    index: usize,
    profile: &Profile,
    selected: &str,
) -> Option<String> {
    let group = archive.groups.get(index)?;
    match group.uid.as_deref() {
        Some(uid) => profile
            .uids
            .iter()
            .any(|candidate| candidate == uid)
            .then(|| uid.to_owned()),
        None => profile
            .uids
            .iter()
            .any(|candidate| candidate == selected)
            .then(|| selected.to_owned()),
    }
}

fn group_label(index: usize, group: &Group) -> String {
    group.uid.as_deref().map_or_else(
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
    )
}

pub(super) fn section(context: WishesContext) -> View {
    let db = match context.db {
        Ok(db) => db,
        Err(error) => return view().gap_2().child(text(error)),
    };
    let profile = context.profile;
    let revision = context.revision;
    let open_profile = context.open_profile;
    let is_narrow = context.is_narrow;

    let controls = ImportControls {
        db: db.clone(),
        input: signal(String::new()),
        panel_open: signal(false),
        pending: signal_with(None, SignalEquals::Never),
        group: signal(0),
        target: signal(String::new()),
        message: signal(String::new()),
        revision,
        open_profile: open_profile.clone(),
        start_handle: signal(None),
    };
    let browser = RecordBrowserState {
        pool_filter: signal(None::<Pool>),
        search_query: signal(String::new()),
        page_position: signal(PagePosition::default()),
    };
    let export_message: Signal<Option<UidMessage>> = signal(None);
    let owner = Owner::current();

    let panel_controls = controls.clone();
    let dialog_controls = controls.clone();
    let bar_controls = controls.clone();
    view()
        .gap_3()
        .child(context_bar(
            owner,
            &db,
            profile,
            export_message,
            bar_controls,
        ))
        .child(with_scope(
            move || panel_controls.panel_open.get_untracked(),
            move || panel_controls.import_panel(profile),
        ))
        .child(status_text(controls.message))
        .child(when(
            move || dialog_controls.pending.get().is_some(),
            move || {
                dialog_controls
                    .pending
                    .get_untracked()
                    .map(|pending| dialog_controls.import_dialog(&pending, profile))
            },
        ))
        .child(module_body(ModuleBodyArgs {
            db: db.clone(),
            profile,
            revision,
            browser,
            open_profile,
            is_narrow,
        }))
}

#[derive(Clone)]
struct ModuleBodyArgs {
    db: crate::local_db::LocalDb,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    browser: RecordBrowserState,
    open_profile: Rc<dyn Fn()>,
    is_narrow: Rc<dyn Fn() -> bool>,
}

fn context_bar(
    owner: Owner,
    db: &crate::local_db::LocalDb,
    profile: Signal<Profile>,
    export_message: Signal<Option<UidMessage>>,
    controls: ImportControls,
) -> View {
    let export_db = db.clone();
    let picker_db = db.clone();
    let switch_controls = controls.clone();
    let (import_button, _) = focusable_button("导入 UIGF", move |_| controls.toggle_panel());
    view()
        .gap_2()
        .child(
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
                .child(button("切换 UID", move || {
                    (switch_controls.open_profile)();
                }))
                .child(button("UIGF 规范", || {
                    drop(open_url("https://uigf.org/zh/standards/UIGF.html"));
                }))
                .child(button("导出 UIGF v4.2", move || {
                    export_current(&export_db, profile, export_message);
                }))
                .child(export_picker(owner, picker_db, profile, export_message))
                .child(import_button.test_id("wish-import-open")),
        )
        .child(dynamic(move || {
            let current_uid = profile.get().active_uid.unwrap_or_default();
            export_message
                .get()
                .filter(|message| message.uid == current_uid)
                .map(|message| text(message.text).w_full().min_w(px(0.0)))
        }))
}

fn status_text(message: Signal<String>) -> impl IntoElement {
    dynamic(move || {
        let value = message.get();
        (!value.is_empty()).then(|| text(value).w_full().min_w(px(0.0)))
    })
}

fn module_body(args: ModuleBodyArgs) -> View {
    view().gap_3().child(dynamic(move || {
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
        let records = match store::load_uid(&args.db, &uid) {
            Ok(records) => records,
            Err(error) => return view().gap_2().child(text(error)),
        };
        let overview = overview_section(&uid, &records, args.is_narrow.clone());
        if records.is_empty() {
            return view().gap_3().child(empty_banner(&uid)).child(overview);
        }
        view()
            .gap_3()
            .child(overview)
            .child(records_section(&uid, &records, args.browser))
    }))
}

fn empty_banner(uid: &str) -> View {
    view()
        .p_4()
        .rounded(px(10.0))
        .bg(CARD)
        .gap_2()
        .child(
            text(format!("UID {uid} 暂无祈愿记录"))
                .font_weight(FontWeight::BOLD)
                .w_full()
                .min_w(px(0.0)),
        )
        .child(
            text("点击上方「导入 UIGF」选择 UIGF v4.0–v4.2 文件；导入前会自动备份该 UID 的现有记录。")
                .text_color(MUTED_INK)
                .w_full()
                .min_w(px(0.0)),
        )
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
                .font_weight(FontWeight::BOLD)
                .w_full()
                .min_w(px(0.0)),
        )
        .child(
            text(
                "保底估算要求最近一次对应星级至今的同池记录完整；历史缺失或存在星级未知记录时，仅能确定已导入末尾至少未出货的抽数范围，UIGF 无法确认是否漏抽或漏导入。",
            )
            .text_color(MUTED_INK)
            .w_full()
            .min_w(px(0.0)),
        )
        .child(
            text("集录祈愿与溯光祈愿共享 90 抽保底（UIGF 代码 500），估算需要两个祈愿的完整近期记录。")
                .text_color(MUTED_INK)
                .w_full()
                .min_w(px(0.0)),
        )
        .child(dynamic(move || {
            let narrow = is_narrow();
            let mut grid = view().test_id("wish-overview-grid").gap_3();
            if !narrow {
                grid = grid.flex_row().flex_wrap();
            }
            grid.children(
                Pool::OVERVIEW
                    .into_iter()
                    .map(|pool| {
                        pool_card(pool, grid_pools.get(&pool), narrow).into_element()
                    }),
            )
        }))
}

fn pool_card(pool: Pool, stats: Option<&PoolStatistics>, narrow: bool) -> View {
    let empty_stats = PoolStatistics::default();
    let stats = stats.unwrap_or(&empty_stats);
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
        card.flex_1().min_w(px(180.0))
    };

    card.child(
        text(meta.label)
            .text_size(px(16.0))
            .font_weight(FontWeight::BOLD)
            .w_full()
            .min_w(px(0.0)),
    )
    .child(pity_bar(
        stats.five_pity_ratio(pool),
        &stats.five_pity_label(pool),
    ))
    .child(text(format!("总抽数：{total} 抽")).w_full().min_w(px(0.0)))
    .child(
        text(format!("起止日期：{}", stats.date_range_label()))
            .text_size(px(13.0))
            .text_color(MUTED_INK)
            .w_full()
            .min_w(px(0.0)),
    )
    .child(text(stats.counts_label()).w_full().min_w(px(0.0)))
    .child(rarity_bar(stats))
    .child(
        text(stats.distribution_label())
            .text_size(px(13.0))
            .text_color(MUTED_INK)
            .w_full()
            .min_w(px(0.0)),
    )
    .child(
        text(stats.four_pity_label())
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
    .child(
        text("近期五星")
            .font_weight(FontWeight::BOLD)
            .w_full()
            .min_w(px(0.0)),
    )
    .child(if recent.is_empty() {
        text("暂无 5★ 记录").text_color(MUTED_INK).into_element()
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
        text(format!("另含 {extra_recent} 条更早的五星记录"))
            .text_size(px(12.0))
            .text_color(MUTED_INK)
    }))
}

fn pity_bar(ratio: f32, label: &str) -> View {
    view()
        .gap_1()
        .child(
            text(format!("已垫 · {label}"))
                .text_size(px(13.0))
                .text_color(MUTED_INK)
                .w_full()
                .min_w(px(0.0)),
        )
        .child(
            view()
                .w_full()
                .h(px(8.0))
                .rounded(px(4.0))
                .overflow_hidden()
                .bg(BORDER)
                .child(view().h_full().w(relative(ratio)).bg(ACCENT)),
        )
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

fn records_section(uid: &str, records: &[Wish], browser: RecordBrowserState) -> View {
    let uid = uid.to_owned();
    let records: Rc<[Wish]> = records.into();
    view()
        .gap_2()
        .child(
            text(format!("UID {uid} 的祈愿记录"))
                .font_weight(FontWeight::BOLD)
                .w_full()
                .min_w(px(0.0)),
        )
        .child(record_filter_bar(browser))
        .child(dynamic(move || {
            record_results_list(&uid, &records, browser)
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

fn record_results_list(uid: &str, records: &[Wish], browser: RecordBrowserState) -> View {
    let position = browser.page_position.get();
    let index = if position.uid == uid {
        position.index
    } else {
        0
    };
    let filtered = statistics::filter_records(
        records,
        &RecordFilter {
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

fn export_current(
    database: &crate::local_db::LocalDb,
    profile: Signal<Profile>,
    message: Signal<Option<UidMessage>>,
) {
    let Some(uid) = profile.get_untracked().active_uid else {
        message.set(Some(UidMessage {
            uid: String::new(),
            text: "请先选择游戏 UID".into(),
        }));
        return;
    };
    let folder = database
        .app_data()
        .bucket_dir(crate::local_db::ArchiveBucket::WishExports);
    export_to(database, &uid, &folder, message);
}

fn export_to(
    database: &crate::local_db::LocalDb,
    uid: &str,
    folder: &Path,
    message: Signal<Option<UidMessage>>,
) {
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
    database: crate::local_db::LocalDb,
    profile: Signal<Profile>,
    message: Signal<Option<UidMessage>>,
) -> impl IntoElement {
    button("导出到其他目录", move || {
        let Some(uid) = profile.get_untracked().active_uid else {
            message.set(Some(UidMessage {
                uid: String::new(),
                text: "请先选择游戏 UID".into(),
            }));
            return;
        };
        let database = database.clone();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(uid: Option<&str>, skipped: Vec<&'static str>) -> Archive {
        Archive {
            version: "v4.2".into(),
            groups: vec![Group {
                uid: uid.map(str::to_owned),
                timezone: 0,
                list: Vec::new(),
            }],
            skipped,
        }
    }

    #[test]
    fn prefixes_skipped_games_when_direct_import_drops_them() {
        let with_other_games = archive(Some("123450541"), vec!["崩坏：星穹铁道", "绝区零"]);
        assert_eq!(
            with_skipped_note(&with_other_games, "已导入".into()),
            "已跳过其他游戏数据：崩坏：星穹铁道、绝区零。已导入"
        );
        let without_other_games = archive(Some("123450541"), Vec::new());
        assert_eq!(
            with_skipped_note(&without_other_games, "已导入".into()),
            "已导入"
        );
    }

    #[test]
    fn unknown_uid_requires_an_explicit_target_selection() {
        let unknown = archive(None, Vec::new());
        let profile = Profile {
            uids: vec!["123450541".into()],
            active_uid: Some("123450541".into()),
            account: None,
        };
        assert_eq!(default_target(&unknown, 0, &profile), "");
        assert_eq!(effective_target(&unknown, 0, &profile, ""), None);
        assert_eq!(
            effective_target(&unknown, 0, &profile, "123450541").as_deref(),
            Some("123450541")
        );
    }
}
