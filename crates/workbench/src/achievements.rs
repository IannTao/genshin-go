pub(crate) mod bridge;
mod progress;
pub(crate) use genshin_go_core::achievements::*;

use crate::archive_json::{file_button_labeled, json_file_action};
use crate::error_text::{Notice, danger, notice_banner};
use crate::local_db::LocalDb;
use crate::profile::Profile;
use archive::Archive;
use genshin_go_ui::components::{
    action_row, button, focusable_button, form_stack, path_input, primary_focusable_button,
};
use genshin_go_ui::dialog::{DialogContent, ModalDialogProps, modal_dialog};
use genshin_go_ui::keyboard::FocusHandle;
use genshin_go_ui::tokens::MUTED_INK;
use genshin_go_ui::typography::control_text;
use nsh_core::element::open_url;
use nsh_core::prelude::*;
use std::cell::Cell;
use std::path::{Path, PathBuf};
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

    fn handle_pick(&self, profile: Signal<Profile>, result: Result<PathBuf, String>) {
        match result {
            Ok(path) => {
                self.set_path(path.to_string_lossy().into_owned());
                self.load(profile);
            }
            Err(error) => {
                log::warn!("选择 UIAF 文件失败：{error}");
                self.message
                    .set(Some(Notice::danger("无法打开文件选择窗口，请稍后重试。")));
            }
        }
    }

    fn pick_action(&self, profile: Signal<Profile>) -> impl Fn() + 'static {
        let controls = self.clone();
        json_file_action("UIAF", move |result| controls.handle_pick(profile, result))
    }

    fn load(&self, profile: Signal<Profile>) {
        if self.pending.get_untracked().is_some() {
            self.pending.set(None);
        }
        let path = self.path.get_untracked();
        let path = path.trim().trim_matches('"');
        if path.is_empty() {
            self.message
                .set(Some(Notice::warning("请先选择 UIAF 文件")));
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

    fn file_input(&self, profile: Signal<Profile>, primary: bool) -> View {
        let path = self.path;
        let edit = self.clone();
        let picker = self.clone();
        let load = self.clone();
        let read_handle = self.read_handle.clone();
        let (import_button, handle) = if primary {
            primary_focusable_button("导入 UIAF", move |_| load.load(profile))
        } else {
            focusable_button("导入 UIAF", move |_| load.load(profile))
        };
        read_handle.set(handle);
        action_row()
            .test_id("achievement-import-group")
            .child(
                view()
                    .test_id("achievement-uiaf-path")
                    .flex_1()
                    .min_w(px(180.0))
                    .max_w(px(520.0))
                    .child(
                        path_input()
                            .test_id("uiaf-file")
                            .label("UIAF 文件路径")
                            .placeholder("UIAF 文件路径")
                            .value(move || path.get())
                            .on_change(move |value: &str| edit.set_path(value.to_owned())),
                    ),
            )
            .child(
                file_button_labeled("选择文件…", "UIAF", move |result| {
                    picker.handle_pick(profile, result);
                })
                .test_id("achievement-uiaf-pick"),
            )
            .child(import_button.test_id("achievement-uiaf-import"))
    }

    fn import_dialog(
        &self,
        profile: Signal<Profile>,
        archive: &Rc<Archive>,
    ) -> nsh_core::element::Dialog {
        let controls = self.clone();
        let restore_to = self.read_handle.get();
        let uids = profile.get_untracked().uids;
        let archive = archive.clone();
        let content_controls = controls.clone();
        let cancel_controls = controls;
        modal_dialog(
            ModalDialogProps {
                dialog_test_id: "uiaf-import-dialog",
                card_test_id: "uiaf-import-card",
                title: "导入 UIAF".into(),
                cancel_test_id: "uiaf-import-cancel",
                cancel_label: "取消".into(),
                max_width: 440.0,
                restore_to,
            },
            move || cancel_controls.pending.set(None),
            move || {
                let mut actions = Vec::<View>::new();
                let mut instructions = Vec::<View>::new();
                let mut target_options = None;
                match archive.uid.as_deref() {
                    Some(uid) if uids.iter().any(|target| target == uid) => {
                        let target = content_controls.clone();
                        let archive = archive.clone();
                        let uid = uid.to_owned();
                        actions.push(button(format!("导入至 UID {uid}"), move || {
                            target.import_into(&uid, &archive);
                        }));
                    }
                    Some(uid) => {
                        instructions.push(
                            view().child(
                                control_text(format!(
                                    "文件声明的 UID 为 {uid}，请先在账号管理中创建该数据空间"
                                ))
                                .tabular_nums()
                                .text_color(MUTED_INK),
                            ),
                        );
                        actions.push(profile_guide_button(&content_controls));
                    }
                    None if uids.is_empty() => {
                        instructions.push(
                            view().child(
                                control_text("文件未声明 UID，请先在账号管理中创建 UID 数据空间")
                                    .text_color(MUTED_INK),
                            ),
                        );
                        actions.push(profile_guide_button(&content_controls));
                    }
                    None => {
                        instructions.push(view().child(
                            control_text("文件未声明 UID，请选择导入目标").text_color(MUTED_INK),
                        ));
                        target_options =
                            Some(import_target_options(&content_controls, &archive, uids));
                    }
                }
                let mut body = view()
                    .gap(px(12.0))
                    .child(control_text(format!(
                        "已读取 {} 项成就",
                        archive.records.len()
                    )))
                    .children(instructions);
                if let Some(options) = target_options {
                    body = body.child(options);
                }
                DialogContent::new(body, actions)
            },
        )
    }
}

fn profile_guide_button(controls: &ImportControls) -> View {
    let controls = controls.clone();
    let open_profile = controls.open_profile.clone();
    button("前往账号管理", move || {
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
    let bar_controls = controls.clone();
    let start_import_pick = controls.pick_action(profile);
    let start_import: Rc<dyn Fn()> = Rc::new(start_import_pick);
    view()
        .gap_3()
        .child(operation_bar(
            &bar_controls,
            &db,
            profile,
            revision,
            progress_message,
        ))
        .child(dynamic({
            let controls = controls.clone();
            move || {
                controls
                    .pending
                    .get()
                    .map(|archive| controls.import_dialog(profile, &archive))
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
                    uid.is_empty() || profile.get().active_uid.as_deref() == Some(uid)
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
            start_import,
        }))
}

fn operation_bar(
    controls: &ImportControls,
    db: &LocalDb,
    profile: Signal<Profile>,
    revision: Signal<u64>,
    export_message: Signal<Option<(String, Notice)>>,
) -> View {
    let import_message = controls.message;
    let import_controls = controls.clone();
    let export_db = db.clone();
    let records_db = db.clone();
    form_stack()
        .test_id("achievement-operation-bar")
        .child(
            action_row()
                .child(
                    control_text(move || {
                        profile.get().active_uid.map_or_else(
                            || "尚未选择游戏 UID".into(),
                            |uid| format!("当前游戏 UID：{uid}"),
                        )
                    })
                    .tabular_nums(),
                )
                .child(view().flex_1().min_w(px(0.0)))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            button("UIAF 规范", move || {
                                spawn(async move {
                                    if !open_url("https://uigf.org/zh/standards/uiaf.html").await {
                                        import_message.set(Some(Notice::warning(
                                            "无法打开浏览器，请检查默认浏览器设置后重试。",
                                        )));
                                    }
                                });
                            })
                            .test_id("achievement-uiaf-spec"),
                        )
                        .child(
                            button("导出 UIAF", move || {
                                let Some(uid) = profile.get_untracked().active_uid else {
                                    export_message
                                        .set(Some((String::new(), danger("请先选择游戏 UID"))));
                                    return;
                                };
                                export_uid(&export_db, &uid, export_message);
                            })
                            .test_id("achievement-uiaf-export"),
                        ),
                ),
        )
        .child(dynamic(move || {
            let active_uid = profile.get().active_uid;
            let _revision = revision.get();
            let primary = active_uid.is_some_and(|uid| {
                store::records(&records_db, &uid).is_ok_and(|records| !records.is_empty())
            });
            import_controls.file_input(profile, primary)
        }))
}

fn export_uid(db: &LocalDb, uid: &str, message: Signal<Option<(String, Notice)>>) {
    let folder = db
        .app_data()
        .bucket_dir(crate::local_db::ArchiveBucket::AchievementExports);
    let notice = match store::export(db, uid, &folder) {
        Ok(path) => Notice::success(format!("UID {uid} 的 UIAF 已导出：{}", path.display())),
        Err(error) => danger(format!("导出失败：{error}")),
    };
    message.set(Some((uid.to_owned(), notice)));
}
