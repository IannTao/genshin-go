//! Locally managed game UID spaces and the current verified account.
use crate::error_text::{Notice, danger, notice_banner, status_notice};
use crate::local_db::LocalDb;
use crate::role_data::{RoleDataChanges, RoleDataRevisions};
use genshin_go_ui::components::{ConfirmDialogProps, confirm_dialog};
use genshin_go_ui::components::{
    action_button, focusable_button, primary_button, segment_button, segmented_control,
    styled_input,
};
use genshin_go_ui::keyboard::{FocusHandle, restore_focus};
use genshin_go_ui::tokens::{BORDER, CARD, INK};
use genshin_go_ui::typography::control_text;
use nsh_core::prelude::*;

pub use genshin_go_core::model::{Profile, VerifiedAccount, validate_uid};

pub(crate) struct ProfilePanels {
    pub(crate) roster: Box<dyn FnOnce() -> View>,
    pub(crate) growth: Box<dyn FnOnce() -> View>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProfileTab {
    Roster,
    Growth,
}

#[derive(Clone, Copy)]
struct ProfileTabMeta {
    test_id: &'static str,
    panel_test_id: &'static str,
    label: &'static str,
}

impl ProfileTab {
    const ALL: [Self; 2] = [Self::Roster, Self::Growth];

    fn meta(self) -> ProfileTabMeta {
        match self {
            Self::Roster => ProfileTabMeta {
                test_id: "profile-tab-roster",
                panel_test_id: "profile-roster-panel",
                label: "已拥有角色",
            },
            Self::Growth => ProfileTabMeta {
                test_id: "profile-tab-growth",
                panel_test_id: "profile-growth-panel",
                label: "养成计划",
            },
        }
    }
}

pub(crate) fn spaces(
    db: Result<LocalDb, String>,
    profile: Signal<Profile>,
    revisions: RoleDataRevisions,
    load_error: Option<String>,
    panels: Option<ProfilePanels>,
) -> impl IntoElement {
    let message = signal(None::<Notice>);
    let managing = signal(false);
    let switch = db.clone();
    view()
        .gap_2()
        .child(load_error.map(|error| notice_banner(&danger(error))))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    view().test_id("profile-active-uid").child(
                        control_text(move || {
                            profile.get().active_uid.map_or_else(
                                || "尚未选择游戏 UID".into(),
                                |uid| format!("当前游戏 UID：{uid}"),
                            )
                        })
                        .tabular_nums(),
                    ),
                )
                .child(dynamic(move || {
                    let state = profile.get();
                    state
                        .uids
                        .into_iter()
                        .filter(|uid| Some(uid) != state.active_uid.as_ref())
                        .map(|uid| {
                            let db = switch.clone();
                            let switch_id = format!("profile-switch-uid-{uid}");
                            action_button(format!("切换至 UID：{uid}"), move || {
                                match db
                                    .as_ref()
                                    .map_err(Clone::clone)
                                    .and_then(|db| db.select_uid(&uid, false))
                                {
                                    Ok(state) => {
                                        profile.set(state);
                                        managing.set(false);
                                        message.set(None);
                                    }
                                    Err(error) => message.set(Some(danger(error))),
                                }
                            })
                            .test_id(&switch_id)
                            .bg(CARD)
                            .text_color(INK)
                            .border_1()
                            .border_color(BORDER)
                            .into_element()
                        })
                        .collect::<Vec<_>>()
                })),
        )
        .child(uid_creation(db.clone(), profile, managing, message))
        .child(history_controls(db, profile, managing, message, revisions))
        .child(status_notice(message))
        .child(panels.map(profile_tabs))
}

fn profile_tabs(panels: ProfilePanels) -> View {
    let tab = signal(ProfileTab::Roster);
    let tabs = segmented_control(ProfileTab::ALL.into_iter().map(|target| {
        let meta = target.meta();
        segment_button(
            meta.test_id,
            meta.label,
            move || tab.get() == target,
            move || tab.set(target),
        )
    }));
    view()
        .gap_3()
        .child(tabs)
        .child(tab_panel(tab, ProfileTab::Roster, panels.roster))
        .child(tab_panel(tab, ProfileTab::Growth, panels.growth))
}

fn tab_panel(
    tab: Signal<ProfileTab>,
    target: ProfileTab,
    build: Box<dyn FnOnce() -> View>,
) -> View {
    genshin_go_ui::keyboard::with_scope(
        move || tab.get_untracked() == target,
        || {
            view()
                .test_id(target.meta().panel_test_id)
                .style_when(move || tab.get() != target, Styled::hidden)
                .child(build())
        },
    )
}

fn uid_creation(
    db: Result<LocalDb, String>,
    profile: Signal<Profile>,
    managing: Signal<bool>,
    message: Signal<Option<Notice>>,
) -> impl IntoElement {
    let input = signal(String::new());
    view()
        .gap_2()
        .child(
            styled_input()
                .test_id("game-uid")
                .label("游戏 UID")
                .placeholder("输入要添加的游戏 UID")
                .value(move || input.get())
                .on_change(move |value: &str| input.set(value.to_owned())),
        )
        .child(primary_button("创建 UID 数据空间", move || {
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
        }))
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
            let delete_db = db;
            let dialog_db = delete_db.clone();
            view()
                .gap_2()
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
