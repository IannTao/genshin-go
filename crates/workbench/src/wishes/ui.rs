use super::WishesContext;
use super::archive::{Archive, Group, ItemKind, Pool, Rarity, Wish};
use super::statistics::{self, PityRecord, PoolStatistics, RecordFilter};
use super::store;
use crate::archive_json::file_button;
use crate::encyclopedia::{Data, EntryRef};
use crate::error_text::{Notice, danger, notice_banner};
use crate::image_cache::{ImageCache, ImageCategory, Placeholder};
use crate::item_icon::IconSlot;
use crate::profile::Profile;
use genshin_go_ui::components::{
    DisclosureProps, StyledTooltipProps, TooltipOffset, action_button, button, card_surface,
    disclosure_section, empty_state, focusable_button, path_input, primary_button,
    primary_button_with, search_input, segment_button, segmented_control, selectable_button,
    styled_tooltip,
};
use genshin_go_ui::dialog::{DialogContent, ModalDialogProps, modal_dialog};
use genshin_go_ui::icons;
use genshin_go_ui::keyboard::{FocusHandle, register_button, with_scope};
use genshin_go_ui::pagination::{PageWindow, PagerProps, page_status_text_compact, pager_buttons};
use genshin_go_ui::tokens::{
    BORDER, INK, METER_GOOD_FILL, METER_HIGH_FILL, METER_MID_FILL, MUTED_INK, NAV_HOVER_BG,
    NEGATIVE_BADGE_BG, NEGATIVE_BADGE_INK, POSITIVE_BADGE_BG, POSITIVE_BADGE_INK, PROGRESS_TRACK,
    RARITY_FIVE_INK, RARITY_FIVE_SOLID, RARITY_FOUR_INK, RARITY_FOUR_SOLID, RARITY_THREE_INK,
    RARITY_THREE_SOLID, SOLID_BADGE_INK, TABLE_HEADER,
};
use genshin_go_ui::typography::{
    body_text, card_heading, control_text, eyebrow_text, meta_text, muted_text,
};
use nsh_core::element::{SignalEquals, open_url, pick_paths, signal_with};
use nsh_core::file_dialog::OpenDialog;
use nsh_core::prelude::*;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

const PAGE_SIZE: usize = 50;
const EMPTY_PROGRESS_HEIGHT: f32 = 88.0;
const PITY_ESTIMATE_NOTE: &str = "保底估算要求最近一次对应星级至今的同池记录完整；历史缺失或存在星级未知记录时，仅能确定已导入末尾至少未出货的抽数范围，无法确认是否漏抽或漏导入。";
const CHRONICLED_PITY_NOTE: &str =
    "集录祈愿与溯光祈愿共享 90 抽保底，估算需要两个祈愿的完整近期记录。";
const DETAIL_ITEM_WIDTH: f32 = 220.0;
const DETAIL_KIND_WIDTH: f32 = 72.0;
const DETAIL_RARITY_WIDTH: f32 = 72.0;
const DETAIL_WATERMARK_WIDTH: f32 = 104.0;
const DETAIL_TIME_WIDTH: f32 = 170.0;

#[derive(Clone, Default, PartialEq, Eq)]
struct PagePosition {
    uid: String,
    index: usize,
}

#[derive(Clone, PartialEq, Eq)]
struct UidMessage {
    uid: String,
    notice: Notice,
}

#[derive(Clone, Copy)]
struct RecordBrowserState {
    pool_filter: Signal<Option<Pool>>,
    rarity_filter: Signal<Option<Rarity>>,
    kind_filter: Signal<Option<ItemKind>>,
    search_query: Signal<String>,
    page_position: Signal<PagePosition>,
}

impl RecordBrowserState {
    fn new() -> Self {
        Self {
            pool_filter: signal(None::<Pool>),
            rarity_filter: signal(None::<Rarity>),
            kind_filter: signal(None::<ItemKind>),
            search_query: signal(String::new()),
            page_position: signal(PagePosition::default()),
        }
    }

    fn reset_page(self) {
        self.page_position.set(PagePosition::default());
    }

    fn has_filters(self) -> bool {
        self.pool_filter.get().is_some()
            || self.rarity_filter.get().is_some()
            || self.kind_filter.get().is_some()
            || !self.search_query.get().trim().is_empty()
    }

    fn clear(self) {
        self.pool_filter.set(None);
        self.rarity_filter.set(None);
        self.kind_filter.set(None);
        self.search_query.set(String::new());
        self.reset_page();
    }
}

#[derive(Clone, Copy)]
struct OverviewCards {
    standard: Signal<Rarity>,
    character: Signal<Rarity>,
    weapon: Signal<Rarity>,
    chronicled: Signal<Rarity>,
}

impl OverviewCards {
    fn selected(self, pool: Pool) -> Option<Signal<Rarity>> {
        match pool {
            Pool::Standard => Some(self.standard),
            Pool::Character => Some(self.character),
            Pool::Weapon => Some(self.weapon),
            Pool::ChronicledAndLightrace => Some(self.chronicled),
            Pool::Beginner => None,
        }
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
    message: Signal<Option<Notice>>,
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
        self.message.set(None);
    }

    fn toggle_panel(&self) {
        if self.panel_open.get_untracked() {
            self.panel_open.set(false);
            self.clear_loaded();
            self.input.set(String::new());
            self.message.set(None);
        } else {
            self.panel_open.set(true);
        }
    }

    fn cancel_panel(&self) {
        self.panel_open.set(false);
        self.clear_loaded();
        self.input.set(String::new());
        self.message.set(None);
    }

    fn read(&self, profile: Signal<Profile>) {
        self.message.set(None);
        self.clear_loaded();
        let raw = self.input.get_untracked();
        let path = raw.trim().trim_matches('"').to_owned();
        if path.is_empty() {
            self.message
                .set(Some(Notice::warning("请先选择 UIGF 文件")));
            return;
        }
        match Archive::read(Path::new(&path)) {
            Ok(archive) => {
                if archive.groups.is_empty() {
                    self.message
                        .set(Some(Notice::warning("该文件不包含原神祈愿记录")));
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
            Err(error) => self.message.set(Some(danger(error))),
        }
    }

    fn import_direct(&self, archive: &Rc<Archive>, index: usize, uid: &str) {
        let Some(group) = archive.groups.get(index) else {
            return;
        };
        let plan = match store::preview(&self.db, uid, group) {
            Ok(plan) => plan,
            Err(error) => {
                self.message.set(Some(danger(error)));
                return;
            }
        };
        if !plan.has_changes() {
            self.message.set(Some(Notice::info(with_skipped_note(
                archive,
                format!(
                    "{}。没有可导入的新增记录，本机祈愿记录未变更",
                    plan.summary()
                ),
            ))));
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
                self.message.set(Some(Notice::success(with_skipped_note(
                    archive,
                    plan.result_summary(&backup),
                ))));
            }
            Err(error) => self.message.set(Some(danger(format!("导入失败：{error}")))),
        }
    }

    fn select_group(&self, index: usize, profile: Signal<Profile>) {
        self.group.set(index);
        if let Some(pending) = self.pending.get_untracked() {
            let target = default_target(&pending.archive, index, &profile.get_untracked());
            self.target.set(target);
        }
    }

    fn has_pending_changes(&self, pending: &Rc<PendingImport>, profile: Signal<Profile>) -> bool {
        let index = self.group.get();
        let Some(group) = pending.archive.groups.get(index) else {
            return false;
        };
        let Some(uid) =
            effective_target(&pending.archive, index, &profile.get(), &self.target.get())
        else {
            return false;
        };
        store::preview(&self.db, &uid, group).is_ok_and(|plan| plan.has_changes())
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
            self.message
                .set(Some(Notice::warning("请选择目标游戏 UID")));
            return;
        };
        let plan = match store::preview(&self.db, &uid, group) {
            Ok(plan) => plan,
            Err(error) => {
                self.message.set(Some(danger(error)));
                return;
            }
        };
        if !plan.has_changes() {
            self.pending.set(None);
            self.message.set(Some(Notice::info(format!(
                "{}。没有可导入的新增记录，本机祈愿记录未变更",
                plan.summary()
            ))));
            return;
        }
        match store::import(&self.db, group, &plan) {
            Ok(backup) => {
                self.pending.set(None);
                self.panel_open.set(false);
                self.input.set(String::new());
                self.revision.update(|revision| *revision += 1);
                self.message
                    .set(Some(Notice::success(plan.result_summary(&backup))));
            }
            Err(error) => self.message.set(Some(danger(format!("导入失败：{error}")))),
        }
    }

    fn cancel_pending(&self) {
        if self.pending.get_untracked().is_none() {
            return;
        }
        self.pending.set(None);
        self.message
            .set(Some(Notice::info("已取消 UIGF 导入，本机祈愿记录未变更")));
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
        card_surface()
            .test_id("wish-import-panel")
            .p_3()
            .gap_2()
            .style_when(move || !panel_open.get(), Styled::hidden)
            .child(
                control_text("导入 UIGF")
                    .tabular_nums()
                    .font_weight(FontWeight::BOLD)
                    .w_full()
                    .min_w(px(0.0)),
            )
            .child(
                path_input()
                    .test_id("uigf-file")
                    .label("UIGF 文件路径")
                    .placeholder("选择或输入 UIGF 文件路径")
                    .value(move || value.get())
                    .on_change(move |value: &str| edit.set_input(value.to_owned())),
            )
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
                        Err(error) => browse.message.set(Some(danger(error))),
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
            .child(control_text("原神记录组").font_weight(FontWeight::BOLD))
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
                                control_text(format!("已选{label}")).into_element()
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
                    muted_text(format!("原始时区：{}", group.timezone_label())).tabular_nums()
                })
            }))
            .child(control_text("目标游戏 UID").font_weight(FontWeight::BOLD))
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
                    view().child(
                        control_text(format!("目标 UID：{uid}（仅写入该 UID，不影响其他 UID）"))
                            .tabular_nums(),
                    )
                } else {
                    let controls = self.clone();
                    view()
                        .gap_2()
                        .child(
                            control_text(format!("请先创建 UID {uid} 的数据空间")).tabular_nums(),
                        )
                        .child(button("前往账号管理", move || {
                            controls.open_profile_action();
                        }))
                }
            }
            None => {
                if profile_state.uids.is_empty() {
                    let controls = self.clone();
                    view()
                        .gap_2()
                        .child(control_text("文件 UID 无法识别，请先创建一个 UID 数据空间"))
                        .child(button("前往账号管理", move || {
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
                        .child(control_text("文件 UID 无法识别，请明确选择导入目标"))
                        .child(view().flex_row().flex_wrap().gap_2().children(
                            profile_state.uids.iter().map(|uid| {
                                let controls = controls.clone();
                                let target = uid.clone();
                                if selected.as_deref() == Some(uid.as_str()) {
                                    control_text(format!("已选目标 UID {uid}"))
                                        .tabular_nums()
                                        .into_element()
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
            return view().child(muted_text("请选择目标 UID 后再导入"));
        };
        let mut area = view().gap_2();
        match store::preview(&self.db, &uid, group) {
            Ok(plan) => {
                area = area.child(control_text(plan.summary()));
                if plan.has_conflicts() {
                    area = area.child(muted_text("冲突记录将跳过，已保存记录会保留"));
                }
                if !plan.has_changes() {
                    area = area.child(muted_text("没有可导入的新增记录"));
                }
            }
            Err(error) => area = area.child(notice_banner(&danger(error))),
        }
        area.child(
            muted_text("确认后将先备份目标 UID 的现有祈愿记录，再直接写入新增记录。")
                .w_full()
                .min_w(px(0.0)),
        )
    }

    fn import_dialog(
        &self,
        pending: &Rc<PendingImport>,
        profile: Signal<Profile>,
    ) -> nsh_core::element::Dialog {
        let controls = self.clone();
        let restore_to = controls.start_handle.get_untracked();
        let content_controls = controls.clone();
        let content_pending = pending.clone();
        let cancel_controls = controls;
        modal_dialog(
            ModalDialogProps {
                dialog_test_id: "wish-import-dialog",
                card_test_id: "wish-import-card",
                title: "选择 UIGF 导入归属".into(),
                cancel_test_id: "wish-import-cancel",
                cancel_label: "取消导入".into(),
                max_width: 560.0,
                restore_to,
            },
            move || cancel_controls.cancel_pending(),
            move || {
                let confirm_controls = content_controls.clone();
                let confirm_pending = content_pending.clone();
                let check_controls = content_controls.clone();
                let check_pending = content_pending.clone();
                let can_confirm: Rc<dyn Fn() -> bool> =
                    Rc::new(move || check_controls.has_pending_changes(&check_pending, profile));
                let disabled_check = Rc::clone(&can_confirm);
                let confirm_button = primary_button_with(
                    "备份并导入",
                    move || confirm_controls.confirm_pending(&confirm_pending, profile),
                    Some(can_confirm),
                )
                .0
                .test_id("wish-import-confirm")
                .disabled(move || !disabled_check());

                let body_controls = content_controls.clone();
                let body_pending = content_pending.clone();
                let body = scroll().flex_1().min_h(px(0.0)).w_full().child(
                    view()
                        .w_full()
                        .min_w(px(0.0))
                        .gap(px(12.0))
                        .child(
                            muted_text(format!("来源文件：{}", content_pending.source_path))
                                .w_full()
                                .min_w(px(0.0)),
                        )
                        .child((!content_pending.archive.skipped.is_empty()).then(|| {
                            muted_text(format!(
                                "已跳过其他游戏数据：{}",
                                content_pending.archive.skipped.join("、")
                            ))
                            .w_full()
                            .min_w(px(0.0))
                        }))
                        .child(body_controls.pending_body(&body_pending, profile)),
                );
                DialogContent::new(body, vec![confirm_button])
            },
        )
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
        Err(error) => return view().gap_2().child(notice_banner(&danger(error))),
    };
    let profile = context.profile;
    let revision = context.revision;
    let open_profile = context.open_profile;
    let overview_columns = context.overview_columns;
    let data = context
        .encyclopedia
        .as_ref()
        .and_then(|encyclopedia| encyclopedia.data().ok());
    let image_cache = context.image_cache;
    let open_library = context.open_library;

    let controls = ImportControls {
        db: db.clone(),
        input: signal(String::new()),
        panel_open: signal(false),
        pending: signal_with(None, SignalEquals::Never),
        group: signal(0),
        target: signal(String::new()),
        message: signal(None::<Notice>),
        revision,
        open_profile: open_profile.clone(),
        start_handle: signal(None),
    };
    let cards = OverviewCards {
        standard: signal(Rarity::Five),
        character: signal(Rarity::Five),
        weapon: signal(Rarity::Five),
        chronicled: signal(Rarity::Five),
    };
    let export_message: Signal<Option<UidMessage>> = signal(None);
    let export_menu_open: Signal<bool> = signal(false);
    let owner = Owner::current();
    let module_controls = controls.clone();

    let panel_controls = controls.clone();
    let dialog_controls = controls.clone();
    let bar_controls = controls.clone();
    view()
        .gap_3()
        .child(context_bar(
            owner,
            &db,
            profile,
            revision,
            export_message,
            export_menu_open,
            &bar_controls,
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
            cards,
            open_profile,
            overview_columns,
            data,
            image_cache,
            open_library,
            open_import: Rc::new(move || module_controls.toggle_panel()),
        }))
}

#[derive(Clone)]
struct ModuleBodyArgs {
    db: crate::local_db::LocalDb,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    cards: OverviewCards,
    open_profile: Rc<dyn Fn()>,
    overview_columns: Rc<dyn Fn() -> u16>,
    data: Option<Arc<Data>>,
    image_cache: Option<ImageCache>,
    open_library: Rc<dyn Fn(EntryRef)>,
    open_import: Rc<dyn Fn()>,
}

#[expect(
    clippy::too_many_lines,
    reason = "the wishes toolbar keeps the UID actions, merged export menu, and status feedback together"
)]
fn context_bar(
    owner: Owner,
    db: &crate::local_db::LocalDb,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    export_message: Signal<Option<UidMessage>>,
    export_menu_open: Signal<bool>,
    controls: &ImportControls,
) -> View {
    let controls = controls.clone();
    let export_db = db.clone();
    let record_db = db.clone();
    let menu_record_db = db.clone();
    let menu_db = db.clone();
    let switch_controls = controls.clone();
    let link_controls = controls.clone();
    let import_controls = controls.clone();
    view()
        .w_full()
        .min_w(px(0.0))
        .gap_2()
        .child(dynamic(move || {
            revision.get();
            let active_uid = profile.get().active_uid;
            let has_records = active_uid
                .as_deref()
                .is_some_and(|uid| uid_has_records(&record_db, uid));
            let mut left = view().flex_row().flex_wrap().items_center().gap_2().child(
                control_text(active_uid.as_ref().map_or_else(
                    || "尚未选择游戏 UID".into(),
                    |uid| format!("当前游戏 UID：{uid}"),
                ))
                .tabular_nums(),
            );
            if active_uid.is_some() {
                let switch_controls = switch_controls.clone();
                left = left.child(
                    button("切换 UID", move || {
                        (switch_controls.open_profile)();
                    })
                    .test_id("wish-switch-uid"),
                );
            }
            let mut actions = view().flex_row().flex_wrap().items_center().gap_2().child(
                inline_help_link("UIGF 规范", move || {
                    spawn(async move {
                        if !open_url("https://uigf.org/zh/standards/UIGF.html").await {
                            link_controls.message.set(Some(Notice::warning(
                                "无法打开浏览器，请检查默认浏览器设置后重试。",
                            )));
                        }
                    });
                })
                .test_id("wish-standard-link"),
            );
            if has_records {
                let import_controls = import_controls.clone();
                let export_menu_open = export_menu_open;
                actions = actions
                    .child(
                        button("导出 UIGF", move || {
                            export_menu_open.update(|open| *open = !*open);
                        })
                        .test_id("wish-export-open"),
                    )
                    .child(
                        primary_button("导入 UIGF", move || import_controls.toggle_panel())
                            .test_id("wish-import-open"),
                    );
            }
            view()
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(left)
                .child(actions)
        }))
        .child(dynamic(move || {
            let active_uid = profile.get().active_uid;
            if !export_menu_open.get()
                || !active_uid
                    .as_deref()
                    .is_some_and(|uid| uid_has_records(&menu_record_db, uid))
            {
                return view();
            }
            let default_db = export_db.clone();
            let picker_db = menu_db.clone();
            card_surface()
                .test_id("wish-export-menu")
                .w_full()
                .max_w(px(520.0))
                .p_3()
                .gap_2()
                .child(meta_text("选择导出位置"))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            button("导出到本机数据目录", move || {
                                export_menu_open.set(false);
                                export_current(&default_db, profile, export_message);
                            })
                            .test_id("wish-export-default"),
                        )
                        .child(
                            button("选择其他目录…", move || {
                                export_menu_open.set(false);
                                export_picker(owner, picker_db.clone(), profile, export_message);
                            })
                            .test_id("wish-export-picker"),
                        )
                        .child(
                            button("取消", move || export_menu_open.set(false))
                                .test_id("wish-export-cancel"),
                        ),
                )
        }))
        .child(dynamic(move || {
            let current_uid = profile.get().active_uid.unwrap_or_default();
            export_message
                .get()
                .filter(|message| message.uid == current_uid)
                .map(|message| notice_banner(&message.notice))
        }))
}

fn uid_has_records(db: &crate::local_db::LocalDb, uid: &str) -> bool {
    store::load_uid(db, uid).is_ok_and(|records| !records.is_empty())
}

fn inline_help_link(label: &'static str, action: impl Fn() + 'static) -> View {
    let link = view()
        .h(px(24.0))
        .px_1()
        .rounded(px(6.0))
        .flex_row()
        .items_center()
        .cursor_pointer()
        .role(AccessibilityRole::Link)
        .label(label)
        .hover(|style| style.bg(NAV_HOVER_BG))
        .child(meta_text(label).font_weight(FontWeight::SEMIBOLD));
    register_button(link, Rc::new(action), None).0
}

fn status_text(message: Signal<Option<Notice>>) -> impl IntoElement {
    dynamic(move || message.get().as_ref().map(notice_banner))
}

fn module_body(args: ModuleBodyArgs) -> View {
    view().gap_3().child(dynamic(move || {
        args.revision.get();
        let Some(uid) = args.profile.get().active_uid else {
            let open_profile = args.open_profile.clone();
            return empty_state(
                "尚未选择游戏 UID",
                "下一步：前往「账号管理」创建或选择 9 至 10 位游戏 UID 数据空间，再返回此页导入祈愿记录。",
                Some(primary_button("前往账号管理", move || open_profile())),
            )
            .test_id("wishes-empty-state");
        };
        let records = match store::load_uid(&args.db, &uid) {
            Ok(records) => records,
            Err(error) => {
                return view().gap_2().child(notice_banner(&danger(error)));
            }
        };
        if records.is_empty() {
            let open_import = args.open_import.clone();
            return empty_state(
                format!("UID {uid} 暂无祈愿记录"),
                "导入祈愿记录后，这里会显示卡池总览、当次水位与抽卡明细；导入前会自动备份该 UID 的现有记录。",
                Some(
                    primary_button("导入 UIGF 记录", move || open_import())
                        .test_id("wish-import-empty-open"),
                ),
            )
            .test_id("wishes-empty-state");
        }
        let overview = overview_section(
            &uid,
            &records,
            args.overview_columns.clone(),
            args.cards,
            args.data.clone(),
            args.image_cache.clone(),
            args.open_library.clone(),
        );
        view().gap_3().child(overview).child(records_section(
            &uid,
            &records,
            args.data.clone(),
            args.image_cache.clone(),
            args.open_library.clone(),
        ))
    }))
}

fn overview_section(
    uid: &str,
    records: &[Wish],
    overview_columns: Rc<dyn Fn() -> u16>,
    cards: OverviewCards,
    data: Option<Arc<Data>>,
    image_cache: Option<ImageCache>,
    open_library: Rc<dyn Fn(EntryRef)>,
) -> View {
    let growth = data.as_deref().and_then(Data::growth);
    let pools = match statistics::summarize(records, growth) {
        Ok(pools) => Rc::new(pools),
        Err(error) => return view().gap_2().child(notice_banner(&danger(error))),
    };
    let grid_pools = pools.clone();
    view()
        .gap_3()
        .child(
            card_heading(format!("UID {uid} 的祈愿统计 · 共 {} 抽", records.len()))
                .tabular_nums()
                .w_full()
                .min_w(px(0.0)),
        )
        .child(pity_estimate_disclosure())
        .child(dynamic(move || {
            let columns = overview_columns();
            let grid = view()
                .test_id("wish-overview-grid")
                .w_full()
                .min_w(px(0.0))
                .grid()
                .grid_cols(columns)
                .gap_3();
            grid.children(Pool::OVERVIEW.into_iter().filter_map(|pool| {
                let selected = cards.selected(pool)?;
                Some(
                    pool_card(
                        pool,
                        grid_pools.get(&pool),
                        selected,
                        data.as_ref(),
                        image_cache.clone(),
                        &open_library,
                    )
                    .into_element(),
                )
            }))
        }))
}

fn pity_estimate_disclosure() -> View {
    disclosure_section(
        DisclosureProps {
            toggle_test_id: "wish-estimate-toggle",
            content_test_id: "wish-estimate-content",
            title: "保底估算说明".into(),
            summary: None,
            default_open: false,
        },
        || {
            view()
                .w_full()
                .min_w(px(0.0))
                .gap_2()
                .child(muted_text(PITY_ESTIMATE_NOTE).w_full().min_w(px(0.0)))
                .child(muted_text(CHRONICLED_PITY_NOTE).w_full().min_w(px(0.0)))
        },
    )
}

fn pool_stats_ids(pool: Pool) -> (&'static str, &'static str) {
    match pool {
        Pool::Standard => (
            "wish-pool-standard-stats-toggle",
            "wish-pool-standard-stats",
        ),
        Pool::Character => (
            "wish-pool-character-stats-toggle",
            "wish-pool-character-stats",
        ),
        Pool::Weapon => ("wish-pool-weapon-stats-toggle", "wish-pool-weapon-stats"),
        Pool::ChronicledAndLightrace => (
            "wish-pool-chronicled-stats-toggle",
            "wish-pool-chronicled-stats",
        ),
        Pool::Beginner => (
            "wish-pool-beginner-stats-toggle",
            "wish-pool-beginner-stats",
        ),
    }
}

fn pool_card(
    pool: Pool,
    stats: Option<&PoolStatistics>,
    selected: Signal<Rarity>,
    data: Option<&Arc<Data>>,
    image_cache: Option<ImageCache>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let empty_stats = PoolStatistics::default();
    let stats = stats.unwrap_or(&empty_stats);
    let meta = pool.meta();
    let total = stats.total();
    let five_records = Rc::new(stats.five_star_records().to_vec());
    let four_records = Rc::new(stats.four_star_records().to_vec());
    let data = data.cloned();
    let open_library = open_library.clone();
    let five_bar = PityBarState::new(stats, pool, Rarity::Five);
    let four_bar = PityBarState::new(stats, pool, Rarity::Four);

    card_surface()
        .test_id(meta.card_test_id)
        .w_full()
        .min_w(px(0.0))
        .overflow_hidden()
        .child(pool_card_summary(pool, total))
        .child(dynamic(move || {
            let rarity = selected.get();
            let (records, bar) = if rarity == Rarity::Four {
                (four_records.clone(), four_bar.clone())
            } else {
                (five_records.clone(), five_bar.clone())
            };
            view()
                .w_full()
                .min_w(px(0.0))
                .gap_2()
                .child(rarity_toggle(pool, selected))
                .child(pity_bar(&bar))
                .child(progress_list(
                    pool,
                    rarity,
                    records,
                    data.as_ref(),
                    image_cache.clone(),
                    &open_library,
                ))
        }))
        .child(view().flex_1())
        .child(pool_stats_disclosure(pool, stats))
}

fn pool_card_summary(pool: Pool, total: usize) -> View {
    let meta = pool.meta();
    let title_test_id = format!("{}-title", meta.card_test_id);
    view()
        .w_full()
        .min_w(px(0.0))
        .gap_1()
        .child(
            view()
                .test_id(&title_test_id)
                .w_full()
                .min_w(px(0.0))
                .tooltip(styled_tooltip(
                    StyledTooltipProps::new(Placement::Top).offset(TooltipOffset::Tight),
                    meta.label,
                ))
                .child(card_heading(meta.label).w_full().min_w(px(0.0))),
        )
        .child(
            meta_text(format!("{total} 抽"))
                .tabular_nums()
                .w_full()
                .min_w(px(0.0)),
        )
}

fn pool_stats_disclosure(pool: Pool, stats: &PoolStatistics) -> View {
    let (toggle_test_id, content_test_id) = pool_stats_ids(pool);
    let date_label = format!("起止日期：{}", stats.date_range_label());
    let average_title = if pool == Pool::Character {
        "5 星 平均 / UP"
    } else {
        "5 星 平均"
    };
    let average_label = if pool == Pool::Character {
        stats.up_summary_label()
    } else {
        stats.five_average_label()
    };
    let five_label = stats.stat_label(Rarity::Five);
    let four_label = stats.stat_label(Rarity::Four);
    let three_label = stats.stat_label(Rarity::Three);
    let unknown_label =
        (stats.rarity_count(Rarity::Unknown) > 0).then(|| stats.stat_label(Rarity::Unknown));
    disclosure_section(
        DisclosureProps {
            toggle_test_id,
            content_test_id,
            title: "详细统计".into(),
            summary: None,
            default_open: false,
        },
        move || {
            let mut content = view()
                .w_full()
                .min_w(px(0.0))
                .gap_1()
                .child(
                    muted_text(date_label.clone())
                        .tabular_nums()
                        .w_full()
                        .min_w(px(0.0)),
                )
                .child(metric_row(average_title, average_label.clone()))
                .child(metric_row("5 星 统计", five_label.clone()))
                .child(metric_row("4 星 统计", four_label.clone()))
                .child(metric_row("3 星 统计", three_label.clone()));
            if let Some(unknown) = unknown_label.clone() {
                content = content.child(metric_row("星级未知", unknown));
            }
            content
        },
    )
}

fn metric_row(label: &'static str, value: String) -> View {
    view()
        .w_full()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_1()
        .child(meta_text(label))
        .child(
            body_text(value)
                .tabular_nums()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(INK),
        )
}

fn rarity_toggle(pool: Pool, selected: Signal<Rarity>) -> View {
    let meta = pool.meta();
    segmented_control([
        segment_button(
            meta.five_toggle_test_id,
            "5 星",
            move || selected.get() == Rarity::Five,
            move || selected.set(Rarity::Five),
        ),
        segment_button(
            meta.four_toggle_test_id,
            "4 星",
            move || selected.get() == Rarity::Four,
            move || selected.set(Rarity::Four),
        ),
    ])
}

#[derive(Clone)]
struct PityBarState {
    ratio: f32,
    label: String,
    short: String,
    fill: AdaptiveColor,
}

impl PityBarState {
    fn new(stats: &PoolStatistics, pool: Pool, rarity: Rarity) -> Self {
        let (ratio, draws, label, short) = if rarity == Rarity::Four {
            (
                stats.four_pity_ratio(),
                stats.four_pity_draws(),
                stats.four_pity_label(),
                stats.four_pity_short(),
            )
        } else {
            (
                stats.five_pity_ratio(pool),
                stats.five_pity_draws(),
                stats.five_pity_label(pool),
                stats.five_pity_short(pool),
            )
        };
        Self {
            ratio,
            label,
            short,
            fill: tier_color(draws, pool, rarity),
        }
    }
}

fn pity_bar(state: &PityBarState) -> View {
    view()
        .gap_1()
        .child(
            view()
                .relative()
                .w_full()
                .h(px(28.0))
                .rounded(px(6.0))
                .overflow_hidden()
                .bg(PROGRESS_TRACK)
                .child(
                    view()
                        .absolute()
                        .left(px(0.0))
                        .top(px(0.0))
                        .bottom(px(0.0))
                        .w(relative(state.ratio))
                        .bg(state.fill),
                )
                .child(
                    view()
                        .relative()
                        .w_full()
                        .h_full()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .child(body_text("已垫").font_weight(FontWeight::BOLD))
                        .child(
                            body_text(state.short.clone())
                                .tabular_nums()
                                .font_weight(FontWeight::BOLD),
                        ),
                ),
        )
        .child(
            meta_text(state.label.clone())
                .tabular_nums()
                .w_full()
                .min_w(px(0.0)),
        )
}

/// Virtualized list of one pool's five- or four-star records: only the rows
/// near the viewport exist, so a long imported history mounts a bounded number
/// of focus stops (issue #185).
fn progress_list(
    pool: Pool,
    rarity: Rarity,
    records: Rc<Vec<PityRecord>>,
    data: Option<&Arc<Data>>,
    image_cache: Option<ImageCache>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> Scroll {
    let meta = pool.meta();
    let mut content = view().w_full().min_w(px(0.0));
    if records.is_empty() {
        content = content.child(progress_empty(pool, rarity));
    } else {
        content = content.child(progress_rows(
            pool,
            rarity,
            records,
            data.cloned(),
            image_cache,
            open_library.clone(),
        ));
    }
    scroll()
        .test_id(meta.progress_test_id)
        .w_full()
        .max_h(px(super::PROGRESS_MAX_HEIGHT))
        .child(content)
}

fn progress_rows(
    pool: Pool,
    rarity: Rarity,
    records: Rc<Vec<PityRecord>>,
    data: Option<Arc<Data>>,
    image_cache: Option<ImageCache>,
    open_library: Rc<dyn Fn(EntryRef)>,
) -> List {
    // A cell's content is made once and then reused for other rows, so a
    // per-row test id cannot follow the row. Cells still need distinct ids.
    let next_cell = Rc::new(std::cell::Cell::new(0_u64));
    list(records.len(), move |at| {
        let cell = next_cell.get();
        next_cell.set(cell + 1);
        let record = computed({
            let records = records.clone();
            move || records.get(at.index()).cloned()
        });
        progress_row(
            record,
            cell,
            pool,
            rarity,
            data.as_ref(),
            image_cache.as_ref(),
            &open_library,
        )
    })
    .estimated_item_size(px(32.0))
    .row_gap(px(4.0))
    .w_full()
    // The card's bounded scroll is the viewport: the list lays out at its
    // full length and only renders the rows near what the card shows.
    .viewport(ListViewport::Parent)
}

fn progress_empty(pool: Pool, rarity: Rarity) -> View {
    let mut empty = view()
        .w_full()
        .h(px(EMPTY_PROGRESS_HEIGHT))
        .items_center()
        .justify_center()
        .gap_1()
        .child(
            muted_text(format!(
                "暂无 {} 星记录",
                if rarity == Rarity::Four { 4 } else { 5 }
            ))
            .tabular_nums(),
        );
    if pool == Pool::ChronicledAndLightrace && rarity == Rarity::Five {
        empty = empty.child(meta_text("集录与溯光共享 90 抽保底"));
    }
    empty
}

#[expect(
    clippy::too_many_lines,
    reason = "one record row keeps its progress bar, name, optional library link and badges together"
)]
fn progress_row(
    record: Memo<Option<PityRecord>>,
    cell: u64,
    pool: Pool,
    rarity: Rarity,
    data: Option<&Arc<Data>>,
    image_cache: Option<&ImageCache>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let limit = if rarity == Rarity::Four {
        statistics::FOUR_STAR_LIMIT
    } else {
        pool.meta().five_star_limit.unwrap_or(90)
    };
    let ratio = {
        move || {
            record.with(|record| {
                record
                    .as_ref()
                    .map_or(0.0, |record| statistics_ratio(record.draws(), limit))
            })
        }
    };
    let fill = {
        move || {
            record.with(|record| {
                record.as_ref().map_or(METER_GOOD_FILL, |record| {
                    tier_color(record.draws(), pool, rarity)
                })
            })
        }
    };
    let resolved = computed({
        let data = data.cloned();
        move || {
            record.with(|record| {
                let record = record.as_ref()?;
                resolve_item(
                    data.as_deref()?,
                    record.item_id(),
                    Some(record.name()),
                    record.item_kind(),
                )
            })
        }
    });
    let name = {
        move || {
            record.with(|record| {
                record.as_ref().map_or_else(String::new, |record| {
                    resolved.with(|resolved| {
                        resolved
                            .as_ref()
                            .map_or_else(|| record.name().to_owned(), |(name, _)| name.clone())
                    })
                })
            })
        }
    };
    let icon_state = computed({
        let data = data.cloned();
        move || {
            record.with(|record| {
                let Some(record) = record.as_ref() else {
                    return (
                        ItemKind::Unknown,
                        None,
                        wish_placeholder(ItemKind::Unknown, rarity),
                    );
                };
                let kind = record.item_kind();
                let resolved = data.as_deref().and_then(|data| {
                    let entry = crate::item_icon::resolve_wish_entry(
                        data,
                        record.item_id(),
                        Some(record.name()),
                        kind,
                    )?;
                    Some((
                        crate::item_icon::entry_icon_url(data, entry),
                        crate::item_icon::placeholder_for_entry(data, entry),
                    ))
                });
                let (url, placeholder) =
                    resolved.unwrap_or_else(|| (None, wish_placeholder(kind, rarity)));
                (kind, url, placeholder)
            })
        }
    });
    let pool_key = pool
        .meta()
        .filter_test_id
        .trim_start_matches("wish-filter-pool-");
    let icon_id = format!("wish-progress-icon-{pool_key}-{cell}");
    let image_id = format!("wish-progress-image-{pool_key}-{cell}");
    let placeholder_id = format!("wish-progress-placeholder-{pool_key}-{cell}");
    let open_library = open_library.clone();
    let link = dynamic({
        move || {
            resolved.get().map(|(_, entry)| {
                let open_library = open_library.clone();
                action_button("资料", move || open_library(entry))
                    .test_id(&format!("wish-progress-link-{pool_key}-{cell}"))
                    .h(px(24.0))
                    .px_1()
                    .py(px(0.0))
            })
        }
    });
    let up_badge = dynamic({
        move || {
            record
                .with(|record| record.as_ref().and_then(PityRecord::up_label))
                .map(|label| {
                    let (background, ink_color) = if label == "up!" {
                        (POSITIVE_BADGE_BG, POSITIVE_BADGE_INK)
                    } else {
                        (NEGATIVE_BADGE_BG, NEGATIVE_BADGE_INK)
                    };
                    view()
                        .flex_shrink_0()
                        .px_1()
                        .rounded(px(2.0))
                        .bg(background)
                        .child(
                            eyebrow_text(label)
                                .font_weight(FontWeight::BOLD)
                                .text_color(ink_color),
                        )
                })
        }
    });
    let draws = {
        move || {
            record.with(|record| {
                record
                    .as_ref()
                    .map_or_else(String::new, PityRecord::draws_label)
            })
        }
    };
    let content = view()
        .relative()
        .w_full()
        .min_w(px(0.0))
        .h_full()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .child(dynamic({
            let image_cache = image_cache.cloned();
            move || {
                let (kind, url, placeholder) = icon_state.get();
                IconSlot {
                    images: image_cache.as_ref(),
                    url,
                    placeholder,
                    fallback_icon: wish_item_icon(kind),
                    size: 20.0,
                    test_id: icon_id.clone(),
                    image_test_id: Some(image_id.clone()),
                    placeholder_test_id: Some(placeholder_id.clone()),
                }
                .view()
            }
        }))
        .child(body_text(name).truncate().flex_1().min_w(px(0.0)))
        .child(link)
        .child(up_badge)
        .child(
            body_text(draws)
                .tabular_nums()
                .font_weight(FontWeight::BOLD),
        );

    view()
        .relative()
        .w_full()
        .h(px(32.0))
        .rounded(px(6.0))
        .overflow_hidden()
        .bg(PROGRESS_TRACK)
        .child(
            view()
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .bottom(px(0.0))
                .w(move || relative(ratio()))
                .bg(fill),
        )
        .child(content)
}

/// Returns the neutral Lucide icon fallback for an item kind in wish rows.
const fn wish_item_icon(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Character => icons::USER,
        ItemKind::Weapon => icons::SWORD,
        ItemKind::Unknown => icons::PACKAGE,
    }
}

fn wish_placeholder(kind: ItemKind, rarity: Rarity) -> Placeholder {
    let category = match kind {
        ItemKind::Character => ImageCategory::Character,
        ItemKind::Weapon => ImageCategory::Weapon,
        ItemKind::Unknown => ImageCategory::Material,
    };
    let rarity = match rarity {
        Rarity::Five => 5,
        Rarity::Four => 4,
        Rarity::Three => 3,
        Rarity::Unknown => 0,
    };
    Placeholder::new(category).with_rarity(rarity)
}

fn statistics_ratio(draws: usize, limit: usize) -> f32 {
    if limit == 0 || draws == 0 {
        return 0.0;
    }
    let draws = u16::try_from(draws.min(limit)).unwrap_or(u16::MAX);
    let limit = u16::try_from(limit).unwrap_or(u16::MAX).max(1);
    f32::from(draws) / f32::from(limit)
}

fn tier_color(draws: usize, pool: Pool, rarity: Rarity) -> AdaptiveColor {
    if rarity == Rarity::Four {
        return if draws <= 4 {
            METER_GOOD_FILL
        } else if draws <= 7 {
            METER_MID_FILL
        } else {
            METER_HIGH_FILL
        };
    }
    let (green_max, blue_max) = if pool == Pool::Weapon {
        (35, 62)
    } else {
        (40, 69)
    };
    if draws <= green_max {
        METER_GOOD_FILL
    } else if draws <= blue_max {
        METER_MID_FILL
    } else {
        METER_HIGH_FILL
    }
}

#[derive(Clone, Copy)]
struct RarityMeta {
    label: &'static str,
    ink: AdaptiveColor,
    badge: AdaptiveColor,
    filter_test_id: &'static str,
}

fn rarity_meta(rarity: Rarity) -> RarityMeta {
    match rarity {
        Rarity::Five => RarityMeta {
            label: "5 星",
            ink: RARITY_FIVE_INK,
            badge: RARITY_FIVE_SOLID,
            filter_test_id: "wish-filter-rarity-5",
        },
        Rarity::Four => RarityMeta {
            label: "4 星",
            ink: RARITY_FOUR_INK,
            badge: RARITY_FOUR_SOLID,
            filter_test_id: "wish-filter-rarity-4",
        },
        Rarity::Three => RarityMeta {
            label: "3 星",
            ink: RARITY_THREE_INK,
            badge: RARITY_THREE_SOLID,
            filter_test_id: "wish-filter-rarity-3",
        },
        Rarity::Unknown => RarityMeta {
            label: "未知",
            ink: MUTED_INK,
            badge: RARITY_THREE_SOLID,
            filter_test_id: "",
        },
    }
}

fn records_section(
    uid: &str,
    records: &[Wish],
    data: Option<Arc<Data>>,
    image_cache: Option<ImageCache>,
    open_library: Rc<dyn Fn(EntryRef)>,
) -> View {
    let uid = uid.to_owned();
    let records: Rc<[Wish]> = records.into();
    // The watermarks are computed over the full imported history, so they do
    // not depend on the filter: compute them once here instead of on every
    // keystroke or page change (issue #185).
    let watermarks: Rc<BTreeMap<String, String>> = Rc::new(statistics::watermarks(&records));
    // Rebuilt with the section, so switching UID (or importing new records)
    // starts from an unfiltered table instead of a stale empty result.
    let browser = RecordBrowserState::new();
    let summary = format!("共 {} 条", records.len());
    let detail_uid = uid.clone();
    card_surface()
        .test_id("wish-detail-card")
        .gap_2()
        .child(disclosure_section(
            DisclosureProps {
                toggle_test_id: "wish-detail-toggle",
                content_test_id: "wish-detail-content",
                title: format!("UID {detail_uid} 的抽卡明细").into(),
                summary: Some(summary.into()),
                default_open: false,
            },
            move || {
                let uid = uid.clone();
                let records = records.clone();
                let watermarks = watermarks.clone();
                let open_library = open_library.clone();
                let data = data.clone();
                let image_cache = image_cache.clone();
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .gap_2()
                    .child(record_filter_bar(&records, browser))
                    .child(dynamic(move || {
                        record_table(
                            &uid,
                            &records,
                            &watermarks,
                            browser,
                            data.as_deref(),
                            image_cache.as_ref(),
                            &open_library,
                        )
                    }))
            },
        ))
}

fn record_filter_bar(records: &[Wish], browser: RecordBrowserState) -> View {
    let counts = statistics::pool_counts(records);
    view()
        .w_full()
        .min_w(px(0.0))
        .gap_1()
        .items_start()
        .child(filter_label("卡池"))
        .child(pool_filter_chips(&counts, records.len(), browser))
        .child(filter_label("星级"))
        .child(rarity_filter_chips(browser))
        .child(filter_label("物品类型"))
        .child(kind_filter_chips(browser))
        .child(filter_search_input(browser))
        .child(clear_filters_button(browser))
}

fn filter_label(label: &'static str) -> impl IntoElement {
    meta_text(label)
}

fn pool_filter_chips(
    counts: &BTreeMap<Pool, usize>,
    total: usize,
    browser: RecordBrowserState,
) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(selectable_button(
            "wish-filter-pool-all",
            format!("全部卡池 · {total} 抽"),
            move || browser.pool_filter.get().is_none(),
            move || {
                browser.pool_filter.set(None);
                browser.reset_page();
            },
        ))
        .children(Pool::ALL.map(|pool| {
            let meta = pool.meta();
            let count = counts.get(&pool).copied().unwrap_or(0);
            selectable_button(
                meta.filter_test_id,
                format!("{} · {count} 抽", meta.filter_label),
                move || browser.pool_filter.get() == Some(pool),
                move || {
                    browser.pool_filter.set(Some(pool));
                    browser.reset_page();
                },
            )
            .into_element()
        }))
}

fn rarity_filter_chips(browser: RecordBrowserState) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(selectable_button(
            "wish-filter-rarity-all",
            "全部星级",
            move || browser.rarity_filter.get().is_none(),
            move || {
                browser.rarity_filter.set(None);
                browser.reset_page();
            },
        ))
        .children([Rarity::Five, Rarity::Four, Rarity::Three].map(|rarity| {
            let meta = rarity_meta(rarity);
            selectable_button(
                meta.filter_test_id,
                meta.label,
                move || browser.rarity_filter.get() == Some(rarity),
                move || {
                    browser.rarity_filter.set(Some(rarity));
                    browser.reset_page();
                },
            )
            .into_element()
        }))
}

fn kind_filter_chips(browser: RecordBrowserState) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(selectable_button(
            "wish-filter-kind-all",
            "全部类型",
            move || browser.kind_filter.get().is_none(),
            move || {
                browser.kind_filter.set(None);
                browser.reset_page();
            },
        ))
        .children(
            [
                (ItemKind::Character, "角色", "wish-filter-kind-character"),
                (ItemKind::Weapon, "武器", "wish-filter-kind-weapon"),
            ]
            .map(|(kind, label, test_id)| {
                selectable_button(
                    test_id,
                    label,
                    move || browser.kind_filter.get() == Some(kind),
                    move || {
                        browser.kind_filter.set(Some(kind));
                        browser.reset_page();
                    },
                )
                .into_element()
            }),
        )
}

fn filter_search_input(browser: RecordBrowserState) -> impl IntoElement {
    search_input()
        .test_id("wish-search")
        .label("筛选抽卡明细")
        .placeholder("按名称、物品 ID 或记录 ID 搜索")
        .value(move || browser.search_query.get())
        .on_change(move |value: &str| {
            browser.search_query.set(value.to_owned());
            browser.reset_page();
        })
}

fn clear_filters_button(browser: RecordBrowserState) -> impl IntoElement {
    dynamic(move || {
        browser
            .has_filters()
            .then(|| button("清空筛选", move || browser.clear()))
    })
}

fn record_table(
    uid: &str,
    records: &[Wish],
    watermarks: &BTreeMap<String, String>,
    browser: RecordBrowserState,
    data: Option<&Data>,
    image_cache: Option<&ImageCache>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let position = browser.page_position.get();
    let filtered = statistics::filter_records(
        records,
        &RecordFilter {
            pool: browser.pool_filter.get(),
            rarity: browser.rarity_filter.get(),
            kind: browser.kind_filter.get(),
            query: browser.search_query.get(),
        },
    );
    if filtered.is_empty() {
        return empty_state(
            "当前筛选条件下没有匹配的祈愿记录",
            "可以清除筛选条件，或调整关键词后重试。",
            Some(button("清除筛选", move || browser.clear())),
        );
    }
    let total = filtered.len();
    let window = PageWindow::new(
        total,
        PAGE_SIZE,
        if position.uid == uid {
            position.index
        } else {
            0
        },
    );
    let page_uid = uid.to_owned();
    let pager = PagerProps::new(window)
        .id_prefix("wish-detail")
        .hide_unavailable();
    view()
        .w_full()
        .min_w(px(0.0))
        .gap_2()
        .child(
            control_text(format!(
                "共 {total} 条 · {} · 时间 UTC+8",
                page_status_text_compact(window)
            ))
            .tabular_nums(),
        )
        .child(
            scroll()
                .test_id("wish-detail-scroll")
                .horizontal()
                .w_full()
                .child(
                    view()
                        .test_id("wish-detail-table")
                        .w_full()
                        .min_w(px(super::DETAIL_TABLE_MIN_WIDTH))
                        .gap_1()
                        .child(detail_header())
                        .children(window.slice(&filtered).iter().map(|wish| {
                            let watermark = watermarks.get(&wish.id).map_or("?", String::as_str);
                            detail_row(wish, watermark, data, image_cache, open_library)
                                .into_element()
                        })),
                ),
        )
        .child(pager_buttons(&pager, move |target| {
            browser.page_position.set(PagePosition {
                uid: page_uid.clone(),
                index: target,
            });
        }))
}

fn detail_header() -> View {
    view()
        .w_full()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .py_2()
        .rounded(px(6.0))
        .bg(TABLE_HEADER)
        .border_1()
        .border_color(BORDER)
        .child(
            meta_text("物品")
                .flex_1()
                .min_w(px(DETAIL_ITEM_WIDTH))
                .font_weight(FontWeight::BOLD),
        )
        .child(detail_header_cell("类型", DETAIL_KIND_WIDTH))
        .child(detail_header_cell("星级", DETAIL_RARITY_WIDTH))
        .child(detail_header_cell("当次水位", DETAIL_WATERMARK_WIDTH))
        .child(detail_header_cell("祈愿时间", DETAIL_TIME_WIDTH))
}

fn detail_header_cell(label: &'static str, width: f32) -> impl IntoElement {
    meta_text(label)
        .w(px(width))
        .flex_shrink_0()
        .font_weight(FontWeight::BOLD)
}

#[expect(
    clippy::too_many_lines,
    reason = "one detail row keeps its item icon, library link, rarity badge, watermark, and time columns together"
)]
fn detail_row(
    wish: &Wish,
    watermark: &str,
    data: Option<&Data>,
    image_cache: Option<&ImageCache>,
    open_library: &Rc<dyn Fn(EntryRef)>,
) -> View {
    let rarity = wish.rarity();
    let row_id = format!("wish-detail-row-{}", wish.id);
    let watermark_id = format!("wish-detail-watermark-{}", wish.id);
    let resolved = data.and_then(|data| {
        let entry = crate::item_icon::resolve_wish_entry(
            data,
            wish.item_id(),
            Some(&wish.display_name()),
            wish.item_kind(),
        )?;
        Some((
            data.name(entry).to_owned(),
            entry,
            crate::item_icon::entry_icon_url(data, entry),
            crate::item_icon::placeholder_for_entry(data, entry),
        ))
    });
    let (name, target, icon_url, icon_placeholder) = resolved.map_or_else(
        || {
            (
                wish.display_name(),
                None,
                None,
                wish_placeholder(wish.item_kind(), rarity),
            )
        },
        |(name, entry, url, placeholder)| (name, Some(entry), url, placeholder),
    );
    let mut item_cell = view()
        .flex_1()
        .min_w(px(DETAIL_ITEM_WIDTH))
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            IconSlot {
                images: image_cache,
                url: icon_url,
                placeholder: icon_placeholder,
                fallback_icon: wish_item_icon(wish.item_kind()),
                size: 20.0,
                test_id: format!("wish-detail-icon-{}", wish.id),
                image_test_id: Some(format!("wish-detail-image-{}", wish.id)),
                placeholder_test_id: Some(format!("wish-detail-placeholder-{}", wish.id)),
            }
            .view(),
        )
        .child(
            body_text(name.clone())
                .font_weight(FontWeight::BOLD)
                .text_color(rarity_meta(rarity).ink)
                .truncate()
                .min_w(px(0.0)),
        );
    if let Some(entry) = target {
        let open_library = open_library.clone();
        item_cell = item_cell.child(
            action_button("查看资料", move || open_library(entry))
                .test_id(&format!("wish-detail-link-{}", wish.id))
                .h(px(24.0))
                .px_2()
                .py(px(2.0)),
        );
    } else {
        item_cell = item_cell.child(eyebrow_text("暂无对应资料").flex_shrink_0());
    }
    view()
        .test_id(&row_id)
        .w_full()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .child(item_cell)
        .child(
            meta_text(wish.item_kind().label())
                .w(px(DETAIL_KIND_WIDTH))
                .flex_shrink_0(),
        )
        .child(
            view().w(px(DETAIL_RARITY_WIDTH)).flex_shrink_0().child(
                view()
                    .px_2()
                    .py(px(1.0))
                    .rounded(px(2.0))
                    .bg(rarity_meta(rarity).badge)
                    .child(
                        eyebrow_text(rarity_meta(rarity).label)
                            .tabular_nums()
                            .font_weight(FontWeight::BOLD)
                            .text_color(SOLID_BADGE_INK),
                    ),
            ),
        )
        .child(
            meta_text(watermark.to_owned())
                .tabular_nums()
                .test_id(&watermark_id)
                .w(px(DETAIL_WATERMARK_WIDTH))
                .flex_shrink_0(),
        )
        .child(
            meta_text(wish.display_time_utc8())
                .tabular_nums()
                .w(px(DETAIL_TIME_WIDTH))
                .flex_shrink_0(),
        )
}

fn resolve_item(
    data: &Data,
    item_id: &str,
    name: Option<&str>,
    kind: ItemKind,
) -> Option<(String, EntryRef)> {
    let entry = crate::item_icon::resolve_wish_entry(data, item_id, name, kind)?;
    Some((data.name(entry).to_owned(), entry))
}

fn export_current(
    database: &crate::local_db::LocalDb,
    profile: Signal<Profile>,
    message: Signal<Option<UidMessage>>,
) {
    let Some(uid) = profile.get_untracked().active_uid else {
        message.set(Some(UidMessage {
            uid: String::new(),
            notice: Notice::warning("请先选择游戏 UID"),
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
    let notice = match store::export(database, uid, folder) {
        Ok(path) => Notice::success(format!("UID {uid} 的祈愿记录已导出：{}", path.display())),
        Err(error) => danger(format!("导出失败：{error}")),
    };
    message.set(Some(UidMessage {
        uid: uid.to_owned(),
        notice,
    }));
}

fn export_picker(
    owner: Owner,
    database: crate::local_db::LocalDb,
    profile: Signal<Profile>,
    message: Signal<Option<UidMessage>>,
) {
    let Some(uid) = profile.get_untracked().active_uid else {
        message.set(Some(UidMessage {
            uid: String::new(),
            notice: Notice::warning("请先选择游戏 UID"),
        }));
        return;
    };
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
                Err(error) => {
                    log::warn!("选择 UIGF 导出目录失败：{error}");
                    message.set(Some(UidMessage {
                        uid,
                        notice: Notice::danger("无法打开目录选择窗口，请稍后重试。"),
                    }));
                }
            }
        });
    });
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
    fn wish_rows_use_neutral_stroked_icons_instead_of_name_characters() {
        for (kind, expected) in [
            (ItemKind::Character, icons::USER),
            (ItemKind::Weapon, icons::SWORD),
            (ItemKind::Unknown, icons::PACKAGE),
        ] {
            let icon = wish_item_icon(kind);
            assert_eq!(icon, expected, "{kind:?}");
            assert!(icon.contains("stroke=\"currentColor\""), "{kind:?}");
            assert!(
                !icon.contains("<text"),
                "{kind:?} icon must not embed a text glyph"
            );
        }
    }

    #[test]
    fn tier_colors_follow_pool_and_rarity_thresholds() {
        for (draws, expected) in [
            (40, METER_GOOD_FILL),
            (41, METER_MID_FILL),
            (69, METER_MID_FILL),
            (70, METER_HIGH_FILL),
        ] {
            assert_eq!(tier_color(draws, Pool::Character, Rarity::Five), expected);
        }
        for (draws, expected) in [
            (35, METER_GOOD_FILL),
            (36, METER_MID_FILL),
            (62, METER_MID_FILL),
            (63, METER_HIGH_FILL),
        ] {
            assert_eq!(tier_color(draws, Pool::Weapon, Rarity::Five), expected);
        }
        for (draws, expected) in [
            (4, METER_GOOD_FILL),
            (5, METER_MID_FILL),
            (7, METER_MID_FILL),
            (8, METER_HIGH_FILL),
        ] {
            assert_eq!(tier_color(draws, Pool::Character, Rarity::Four), expected);
        }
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

    #[cfg(target_os = "windows")]
    #[test]
    fn wish_progress_and_detail_rows_render_cached_official_item_images() -> Result<(), String> {
        use crate::launcher::page_harness::{PageHarness, TempDirGuard, test_png};
        use crate::local_db::{AppDataDir, LocalDb};
        use nsh_core::ViewKind;

        const UID: &str = "123450949";
        const ORIGIN: &str = "https://upload-os-bbs.mihoyo.com/game_record/genshin";
        let root = TempDirGuard::new("wishes-page-icons")?;
        let app_data = AppDataDir::new(&root.0)?;
        let db = LocalDb::open(app_data.clone())?;
        db.select_uid(UID, true)?;
        let wishes: Vec<Wish> = serde_json::from_str(
            r#"[
                {"id":"1","time":"2025-10-09 08:00:00","item_id":"10000002","name":"神里绫华","gacha_type":"301","uigf_gacha_type":"301","rank_type":"5","item_type":"角色"},
                {"id":"2","time":"2025-10-09 08:01:00","item_id":"11509","name":"雾切之回光","gacha_type":"301","uigf_gacha_type":"301","rank_type":"5","item_type":"武器"},
                {"id":"3","time":"2025-10-09 08:02:00","item_id":"11301","name":"冷刃","gacha_type":"301","uigf_gacha_type":"301","rank_type":"4","item_type":"武器"},
                {"id":"4","time":"2025-10-09 08:03:00","item_id":"10000021","name":"安柏","gacha_type":"301","uigf_gacha_type":"301","rank_type":"4","item_type":"角色"},
                {"id":"5","time":"2025-10-09 08:04:00","item_id":"11401","name":"西风剑","gacha_type":"301","uigf_gacha_type":"301","rank_type":"3","item_type":"武器"}
            ]"#,
        )
        .map_err(|error| error.to_string())?;
        let plan = store::plan(UID, &wishes, &[]);
        db.write(|tx| store::insert(tx, &plan))?;
        let cache = crate::image_cache::ImageCache::open(&app_data);
        let png = test_png()?;
        for icon in [
            "character_icon/UI_AvatarIcon_Ayaka.png",
            "character_icon/UI_AvatarIcon_Ambor.png",
            "equip/UI_EquipIcon_Sword_Narukami.png",
            "equip/UI_EquipIcon_Sword_Steel.png",
            "equip/UI_EquipIcon_Sword_Zephyrus.png",
        ] {
            let url = format!("{ORIGIN}/{icon}");
            cache
                .preload_for_test(&url, &png)
                .ok_or_else(|| format!("failed to preload {url}"))?;
        }
        let initial_profile = db.load_profile()?;
        let db_for_view = db;
        let cache_for_view = cache;
        let app_data_for_view = app_data;
        let mut app = PageHarness::open(1200.0, 1000.0, move || {
            let _keyboard = genshin_go_ui::keyboard::KeyboardFocus::install();
            let profile = signal(initial_profile);
            let section = crate::wishes::section(crate::wishes::WishesContext {
                db: Ok(db_for_view),
                profile,
                revision: signal(0_u64),
                open_profile: Rc::new(|| {}),
                overview_columns: Rc::new(|| 2),
                encyclopedia: crate::encyclopedia::Encyclopedia::open(&app_data_for_view).ok(),
                image_cache: Some(cache_for_view),
                open_library: Rc::new(|_| {}),
            });
            view().w_full().h_full().p(px(16.0)).child(section)
        });
        app.run_tasks();

        assert_eq!(
            app.kind("wish-progress-image-character-0"),
            Some(ViewKind::Image)
        );
        assert_eq!(
            app.kind("wish-progress-image-character-1"),
            Some(ViewKind::Image)
        );
        assert!(!app.has("wish-progress-placeholder-character-0"));

        app.press("wish-detail-toggle");
        app.run_tasks();
        for id in ["1", "2", "3", "4", "5"] {
            assert_eq!(
                app.kind(&format!("wish-detail-image-{id}")),
                Some(ViewKind::Image),
                "wish detail row {id}"
            );
            assert!(!app.has(&format!("wish-detail-placeholder-{id}")));
        }
        Ok(())
    }
}
