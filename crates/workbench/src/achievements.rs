mod progress;
pub(crate) use genshin_go_core::achievements::*;

use crate::archive_json::file_button_labeled;
use crate::error_text::{Notice, danger, notice_banner};
use crate::local_db::LocalDb;
use crate::profile::Profile;
use archive::Archive;
use genshin_go_ui::components::{button, focusable_button, styled_input};
use genshin_go_ui::keyboard::{
    FocusHandle, register_button_with_handle, restore_focus, with_modal_scope,
};
use genshin_go_ui::tokens::{BORDER, CARD, DIALOG_BACKDROP, MUTED_INK};
use genshin_go_ui::typography::{card_heading, control_text};
use nsh_core::element::{KeyOptions, on_key_with, open_url};
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

#[derive(Clone)]
pub(crate) struct AchievementsContext {
    pub(crate) db: Result<LocalDb, String>,
    pub(crate) profile: Signal<Profile>,
    pub(crate) revision: Signal<u64>,
    pub(crate) is_narrow: Rc<dyn Fn() -> bool>,
    pub(crate) open_profile: Rc<dyn Fn()>,
    pub(crate) encyclopedia: Option<crate::encyclopedia::Encyclopedia>,
}

#[derive(Clone)]
struct ImportControls {
    db: LocalDb,
    path: Signal<String>,
    pending: Signal<Option<Rc<Archive>>>,
    message: Signal<Option<Notice>>,
    revision: Signal<u64>,
    open_profile: Rc<dyn Fn()>,
    read_handle: Rc<Cell<Option<FocusHandle>>>,
}

impl ImportControls {
    fn set_path(&self, path: String) {
        self.path.set(path);
        if self.pending.get_untracked().is_some() {
            self.pending.set(None);
        }
        self.message.set(None);
    }

    fn load(&self, profile: Signal<Profile>) {
        if self.pending.get_untracked().is_some() {
            self.pending.set(None);
        }
        let path = self.path.get_untracked();
        let path = path.trim().trim_matches('"');
        if path.is_empty() {
            self.message
                .set(Some(Notice::warning("请先选择 UIAF JSON 文件")));
            return;
        }
        match Archive::read(Path::new(path)) {
            Ok(archive) => {
                let archive = Rc::new(archive);
                let uids = profile.get_untracked().uids;
                match archive.uid.as_deref() {
                    Some(uid) if uids.iter().any(|target| target == uid) => {
                        let uid = uid.to_owned();
                        self.import_into(&uid, &archive);
                    }
                    Some(_) | None => {
                        self.message.set(None);
                        self.pending.set(Some(archive));
                    }
                }
            }
            Err(error) => self.message.set(Some(danger(error))),
        }
    }

    fn import_into(&self, uid: &str, archive: &Archive) {
        self.pending.set(None);
        let preview = match store::preview(&self.db, uid, archive) {
            Ok(preview) => preview,
            Err(error) => {
                self.message.set(Some(danger(format!("导入失败：{error}"))));
                return;
            }
        };
        if !preview.has_changes() {
            self.message.set(Some(Notice::info(format!(
                "已检查 UID {uid} 的成就进度：{}\n{}",
                preview.summary(),
                preview.overlap(),
            ))));
            return;
        }
        match store::import(&self.db, &preview) {
            Ok(backup) => {
                self.revision.update(|revision| *revision += 1);
                self.message.set(Some(Notice::success(format!(
                    "已导入 UID {uid} 的成就进度。导入前备份：{}\n{}\n{}",
                    backup.display(),
                    preview.summary(),
                    preview.overlap(),
                ))));
            }
            Err(error) => self.message.set(Some(danger(format!("导入失败：{error}")))),
        }
    }

    fn file_input(&self, profile: Signal<Profile>) -> impl IntoElement {
        let path = self.path;
        let edit = self.clone();
        let browse = self.clone();
        let load = self.clone();
        let read_handle = self.read_handle.clone();
        let (read_button, handle) =
            focusable_button("读取 UIAF 文件", move |_| load.load(profile));
        read_handle.set(handle);
        view()
            .flex_1()
            .min_w(px(220.0))
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                styled_input()
                    .test_id("uiaf-file")
                    .label("UIAF JSON 文件路径")
                    .placeholder("UIAF JSON 文件路径")
                    .value(move || path.get())
                    .on_change(move |value: &str| edit.set_path(value.to_owned()))
                    .flex_1()
                    .min_w(px(160.0)),
            )
            .child(file_button_labeled(
                "导入 UIAF",
                "UIAF",
                move |result| match result {
                    Ok(path) => {
                        browse.set_path(path.to_string_lossy().into_owned());
                        browse.load(profile);
                    }
                    Err(error) => {
                        log::warn!("选择 UIAF 文件失败：{error}");
                        browse
                            .message
                            .set(Some(Notice::danger("无法打开文件选择窗口，请稍后重试。")));
                    }
                },
            ))
            .child(read_button)
    }

    fn import_dialog(
        &self,
        profile: Signal<Profile>,
        archive: Rc<Archive>,
    ) -> nsh_core::element::Dialog {
        let controls = self.clone();
        with_modal_scope(self.read_handle.get(), move || {
            let escape_controls = controls.clone();
            on_key_with(
                "escape",
                KeyOptions {
                    when: When::Always,
                    ..KeyOptions::default()
                },
                move |_| escape_controls.pending.set(None),
            );

            let (cancel, cancel_handle) =
                dialog_button("uiaf-import-cancel", "取消", move || {
                    controls.pending.set(None);
                });
            restore_focus(cancel_handle);

            let uids = profile.get_untracked().uids;
            let mut content = view()
                .test_id("uiaf-import-card")
                .w_full()
                .max_w(px(440.0))
                .p(px(24.0))
                .gap(px(12.0))
                .rounded(px(6.0))
                .bg(CARD)
                .border_1()
                .border_color(BORDER);
            let mut actions = view()
                .w_full()
                .flex_row()
                .flex_wrap()
                .justify_end()
                .gap_2()
                .child(cancel);
            let mut instruction = None;
            let mut target_options = None;
            match archive.uid.as_deref() {
                Some(uid) if uids.iter().any(|target| target == uid) => {
                    let target = controls.clone();
                    let archive = archive.clone();
                    let uid = uid.to_owned();
                    actions = actions.child(button(format!("导入至 UID {uid}"), move || {
                        target.import_into(&uid, &archive);
                    }));
                }
                Some(uid) => {
                    instruction = Some(
                        control_text(format!(
                            "文件声明的 UID 为 {uid}，请先在角色资料中创建该数据空间"
                        ))
                        .tabular_nums(),
                    );
                    actions = actions.child(profile_guide_button(&controls));
                }
                None if uids.is_empty() => {
                    instruction = Some(control_text(
                        "文件未声明 UID，请先在角色资料中创建 UID 数据空间",
                    ));
                    actions = actions.child(profile_guide_button(&controls));
                }
                None => {
                    instruction = Some(control_text("文件未声明 UID，请选择导入目标"));
                    target_options = Some(import_target_options(&controls, &archive, uids));
                }
            }
            content = content
                .child(card_heading("导入 UIAF"))
                .child(control_text(format!(
                    "已读取 {} 项成就",
                    archive.records.len()
                )));
            if let Some(instruction) = instruction {
                content = content.child(instruction.text_color(MUTED_INK));
            }
            if let Some(options) = target_options {
                content = content.child(options);
            }
            content = content.child(actions);
            nsh_base::dialog()
                .test_id("uiaf-import-dialog")
                .role(AccessibilityRole::AlertDialog)
                .label("导入 UIAF")
                .close_on_escape(true)
                .close_on_backdrop_press(false)
                .on_cancel(move || controls.pending.set(None))
                .w_full()
                .h_full()
                .items_center()
                .justify_center()
                .p_4()
                .bg(DIALOG_BACKDROP.opacity(0.45))
                .child(content)
        })
    }
}

fn profile_guide_button(controls: &ImportControls) -> impl IntoElement {
    let controls = controls.clone();
    let open_profile = controls.open_profile.clone();
    button("前往角色资料", move || {
        controls.pending.set(None);
        open_profile();
    })
}

fn import_target_options(
    controls: &ImportControls,
    archive: &Rc<Archive>,
    uids: Vec<String>,
) -> View {
    view().child(
        scroll()
            .max_h(px(220.0))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .children(uids.into_iter().map(|uid| {
                        let target = controls.clone();
                        let archive = archive.clone();
                        button(format!("导入至 UID {uid}"), move || {
                            target.import_into(&uid, &archive);
                        })
                        .into_element()
                    })),
            ),
    )
}

pub(super) fn dialog_button(
    test_id: &'static str,
    label: &'static str,
    action: impl Fn() + 'static,
) -> (View, Option<FocusHandle>) {
    register_button_with_handle(
        view()
            .test_id(test_id)
            .px_4()
            .py_2()
            .rounded(px(6.0))
            .bg(CARD)
            .border_1()
            .border_color(BORDER)
            .role(AccessibilityRole::Button)
            .label(label)
            .child(control_text(label).min_w(px(0.0))),
        move |_| action(),
        None,
    )
}

pub(crate) fn section(context: AchievementsContext) -> View {
    let AchievementsContext {
        db,
        profile,
        revision,
        is_narrow,
        open_profile,
        encyclopedia,
    } = context;
    let db = match db {
        Ok(db) => db,
        Err(error) => return view().gap_4().child(notice_banner(&danger(error))),
    };
    let import_message = signal(None::<Notice>);
    let progress_message = signal(None::<(String, Notice)>);
    let controls = ImportControls {
        db: db.clone(),
        path: signal(String::new()),
        pending: signal(None),
        message: import_message,
        revision,
        open_profile: open_profile.clone(),
        read_handle: Rc::new(Cell::new(None)),
    };
    let export_db = db.clone();
    let export_message = progress_message;
    let current_profile = profile;
    view()
        .gap_3()
        .child(
            view()
                .test_id("achievement-operation-bar")
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    control_text(move || {
                        current_profile.get().active_uid.map_or_else(
                            || "尚未选择游戏 UID".into(),
                            |uid| format!("当前游戏 UID：{uid}"),
                        )
                    })
                    .tabular_nums(),
                )
                .child(button("UIAF v1.1 格式规范", move || {
                    spawn(async move {
                        if !open_url("https://uigf.org/zh/standards/uiaf.html").await {
                            import_message.set(Some(Notice::warning(
                                "无法打开浏览器，请检查默认浏览器设置后重试。",
                            )));
                        }
                    });
                }))
                .child(button("导出 UIAF v1.1", move || {
                    let Some(uid) = current_profile.get_untracked().active_uid else {
                        export_message.set(Some((String::new(), danger("请先选择游戏 UID"))));
                        return;
                    };
                    export_uid(&export_db, &uid, export_message);
                }))
                .child(controls.file_input(profile)),
        )
        .child(dynamic({
            let controls = controls.clone();
            move || {
                controls
                    .pending
                    .get()
                    .map(|archive| controls.import_dialog(profile, archive))
            }
        }))
        .child(dynamic({
            let controls = controls.clone();
            move || controls.message.get().as_ref().map(notice_banner)
        }))
        .child(dynamic(move || {
            progress_message
                .get()
                .filter(|(uid, _)| {
                    uid.is_empty() || current_profile.get().active_uid.as_deref() == Some(uid)
                })
                .map(|(_, notice)| notice_banner(&notice))
        }))
        .child(progress::section(progress::Context {
            db,
            profile,
            revision,
            is_narrow,
            message: progress_message,
            open_profile,
            encyclopedia,
        }))
}

fn export_uid(db: &LocalDb, uid: &str, message: Signal<Option<(String, Notice)>>) {
    let folder = db
        .app_data()
        .bucket_dir(crate::local_db::ArchiveBucket::AchievementExports);
    let notice = match store::export(db, uid, &folder) {
        Ok(path) => Notice::success(format!("UID {uid} 的 UIAF v1.1 已导出：{}", path.display())),
        Err(error) => danger(format!("导出失败：{error}")),
    };
    message.set(Some((uid.to_owned(), notice)));
}
