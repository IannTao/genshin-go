//! Game UID space switcher, creation, and local history cleanup drawer mounted inside 「账号管理」.

use crate::error_text::{Notice, danger, status_notice};
use crate::local_db::LocalDb;
use crate::profile::{Profile, validate_uid};
use crate::role_data::{RoleDataChanges, RoleDataRevisions};
use genshin_go_ui::components::{
    ConfirmDialogProps, action_button, action_row, card_surface, confirm_dialog, focusable_button,
    form_stack, tone_badge, uid_input,
};
use genshin_go_ui::keyboard::{FocusHandle, restore_focus, with_scope};
use genshin_go_ui::tokens::Tone;
use genshin_go_ui::typography::{card_heading, control_text, muted_text};
use nsh_core::prelude::*;

/// Stably mounted UID management panel containing UID switching, creation, and history deletion.
pub(crate) fn spaces_panel(
    db: Result<LocalDb, String>,
    profile: Signal<Profile>,
    revisions: RoleDataRevisions,
    open: Signal<bool>,
) -> View {
    let message = signal(None::<Notice>);
    let managing_history = signal(false);
    let uid_draft = signal(String::new());

    with_scope(
        move || open.get_untracked(),
        move || {
            card_surface()
                .test_id("account-spaces-panel")
                .style_when(move || !open.get(), Styled::hidden)
                .child(card_heading("游戏 UID 数据空间"))
                .child(muted_text(
                    "每个游戏 UID 拥有独立的已拥有角色记录、祈愿记录、背包快照、成就与养成计划。",
                ))
                .child(
                    view().test_id("account-active-uid-label").child(
                        control_text(move || {
                            profile.get().active_uid.map_or_else(
                                || "尚未选择游戏 UID".into(),
                                |uid| format!("当前游戏 UID：{uid}"),
                            )
                        })
                        .tabular_nums(),
                    ),
                )
                .child(uid_switcher_buttons(
                    db.clone(),
                    profile,
                    managing_history,
                    message,
                ))
                .child(uid_creation_form(
                    db.clone(),
                    profile,
                    uid_draft,
                    managing_history,
                    message,
                ))
                .child(history_controls(
                    db,
                    profile,
                    managing_history,
                    message,
                    revisions,
                ))
                .child(status_notice(message))
        },
    )
}

fn uid_switcher_buttons(
    db: Result<LocalDb, String>,
    profile: Signal<Profile>,
    managing: Signal<bool>,
    message: Signal<Option<Notice>>,
) -> impl IntoElement {
    dynamic(move || {
        let state = profile.get();
        if state.uids.is_empty() {
            return None;
        }
        let bound_uid = state.account.as_ref().map(|account| account.uid.clone());
        let active_uid = state.active_uid;
        let db = db.clone();
        Some(
            view()
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .children(state.uids.into_iter().map(|uid| {
                    let db = db.clone();
                    let switch_id = format!("account-switch-uid-{uid}");
                    let is_active = active_uid.as_deref() == Some(uid.as_str());
                    let is_bound = bound_uid.as_deref() == Some(uid.as_str());
                    let label = if is_active {
                        format!("UID {uid}（当前）")
                    } else {
                        format!("切换至 UID：{uid}")
                    };
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(
                            action_button(label, move || {
                                match db
                                    .as_ref()
                                    .map_err(Clone::clone)
                                    .and_then(|db| db.select_uid(&uid, false))
                                {
                                    Ok(next) => {
                                        profile.set(next);
                                        managing.set(false);
                                        message.set(None);
                                    }
                                    Err(error) => message.set(Some(danger(error))),
                                }
                            })
                            .test_id(&switch_id),
                        )
                        .child(is_bound.then(|| tone_badge("已绑定", Tone::Accent)))
                        .into_element()
                })),
        )
    })
}

fn uid_creation_form(
    db: Result<LocalDb, String>,
    profile: Signal<Profile>,
    input: Signal<String>,
    managing: Signal<bool>,
    message: Signal<Option<Notice>>,
) -> impl IntoElement {
    form_stack()
        .child(
            uid_input()
                .test_id("game-uid")
                .label("游戏 UID")
                .placeholder("输入要添加的游戏 UID")
                .value(move || input.get())
                .on_change(move |value: &str| input.set(value.to_owned())),
        )
        .child(
            action_row().child(
                action_button("创建 UID 数据空间", move || {
                    let value = input.get_untracked();
                    let uid = value.trim();
                    if uid.is_empty()
                        && let Some(account) = profile.get_untracked().account
                    {
                        message.set(Some(Notice::info(format!(
                            "扫码验证的 UID {} 已有数据空间。添加其他角色时，请输入游戏 UID。",
                            account.uid
                        ))));
                        return;
                    }
                    match validate_uid(uid).and_then(|()| {
                        db.as_ref()
                            .map_err(Clone::clone)
                            .and_then(|db| db.select_uid(uid, true))
                    }) {
                        Ok(state) => {
                            profile.set(state);
                            managing.set(false);
                            input.set(String::new());
                            message.set(Some(Notice::success(format!(
                                "已打开 UID {uid} 的数据空间"
                            ))));
                        }
                        Err(error) => message.set(Some(danger(error))),
                    }
                })
                .test_id("account-create-uid"),
            ),
        )
}

#[derive(Clone, Copy)]
struct HistoryControls {
    profile: Signal<Profile>,
    managing: Signal<bool>,
    message: Signal<Option<Notice>>,
    revisions: RoleDataRevisions,
    manage_handle: Signal<Option<FocusHandle>>,
    focus_manage_button: Signal<bool>,
    pending_delete: Signal<Option<String>>,
    delete_handle: Signal<Option<FocusHandle>>,
    deleting: Signal<bool>,
}

fn history_controls(
    db: Result<LocalDb, String>,
    profile: Signal<Profile>,
    managing: Signal<bool>,
    message: Signal<Option<Notice>>,
    revisions: RoleDataRevisions,
) -> impl IntoElement {
    let controls = HistoryControls {
        profile,
        managing,
        message,
        revisions,
        manage_handle: signal(None),
        focus_manage_button: signal(false),
        pending_delete: signal(None),
        delete_handle: signal(None),
        deleting: signal(false),
    };
    dynamic(move || {
        controls.profile.get().active_uid.map(|uid| {
            let db = db.clone();
            let (manage_button, handle) = focusable_button("资料管理", move |_| {
                controls.managing.update(|open| *open = !*open);
            });
            controls.manage_handle.set(handle);
            if controls.focus_manage_button.get_untracked() {
                controls.focus_manage_button.set(false);
                restore_focus(handle);
            }
            let delete_uid = uid.clone();
            let dialog_db = db;
            action_row()
                .child(manage_button)
                .child(when(
                    move || controls.managing.get(),
                    move || {
                        let uid = delete_uid.clone();
                        let (delete_button, delete_handle) =
                            focusable_button("删除历史记录", move |_| {
                                controls.message.set(None);
                                controls.confirm_deletion(uid.clone());
                            });
                        controls.delete_handle.set(delete_handle);
                        delete_button
                    },
                ))
                .child(when(
                    move || controls.pending_delete.get().is_some(),
                    move || controls.deletion_dialog(dialog_db.clone()),
                ))
        })
    })
}

impl HistoryControls {
    fn confirm_deletion(self, uid: String) {
        if self.pending_delete.get_untracked().is_some() || self.deleting.get_untracked() {
            return;
        }
        self.pending_delete.set(Some(uid));
    }

    fn cancel_deletion(self) {
        if self.pending_delete.get_untracked().is_some() {
            self.pending_delete.set(None);
        }
    }

    fn deletion_dialog(self, db: Result<LocalDb, String>) -> nsh_core::element::Dialog {
        let uid = self.pending_delete.get_untracked().unwrap_or_default();
        let cancel_controls = self;
        let accept_controls = self;
        let accept_uid = uid.clone();
        let accept_db = db;
        confirm_dialog(
            ConfirmDialogProps {
                dialog_test_id: "profile-history-delete-dialog",
                card_test_id: "profile-history-delete-card",
                body_test_id: "profile-history-delete-body",
                cancel_test_id: "profile-history-delete-cancel",
                accept_test_id: "profile-history-delete-confirm",
                title: format!("删除 UID {uid} 的历史记录？").into(),
                body: format!(
                    "将清除 UID {uid} 在本机保存的祈愿、成就、已拥有角色、背包快照、养成计划与圣遗物预设。该 UID 的数据空间、其他 UID 的记录和米游社授权会保留。"
                )
                .into(),
                cancel_label: "取消".into(),
                accept_label: format!("确认删除 UID：{uid}").into(),
                destructive: true,
                restore_to: self.delete_handle.get_untracked(),
            },
            move || cancel_controls.cancel_deletion(),
            move || accept_controls.perform_deletion(&accept_db, &accept_uid),
        )
    }

    fn perform_deletion(self, db: &Result<LocalDb, String>, uid: &str) {
        self.pending_delete.set(None);
        if self.deleting.get_untracked() {
            return;
        }
        self.deleting.set(true);
        match db
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|db| db.delete_uid_history(uid))
        {
            Ok(state) => {
                self.managing.set(false);
                self.focus_manage_button.set(true);
                self.profile.set(state);
                self.revisions.notify(RoleDataChanges::all());
                self.message.set(Some(Notice::success(format!(
                    "已清除 UID {uid} 的本机历史记录"
                ))));
            }
            Err(error) => {
                self.message
                    .set(Some(danger(format!("删除历史记录失败：{error}"))));
                restore_focus(self.delete_handle.get_untracked());
            }
        }
        self.deleting.set(false);
    }
}
