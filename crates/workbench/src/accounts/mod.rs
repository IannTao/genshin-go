//! Account authorization, overview, and UID space management UI; external effects use the application's environment.

mod bridge;
mod overview;
mod spaces;

pub use bridge::NativeAccount;
pub(crate) use bridge::{AccountBridge, mount_notifications};
pub(crate) use overview::AccountOverviewSession;

use crate::error_text::{Notice, danger, local_db, notice_banner, status_notice};
use crate::launcher::{MiyoushePort, Page};
use crate::local_db::{GrantScope, LocalDb};
use crate::profile::{Profile, VerifiedAccount};
use crate::role_data::RoleDataRevisions;
use genshin_go_ui::components::{
    ConfirmDialogProps, IconSize, StyledTooltipProps, action_row, button, card_surface,
    confirm_dialog, focusable_button, icon_svg, primary_button, primary_focusable_button,
    reactive_primary_button_with, secondary_button_style, styled_tooltip, tone_badge,
};
use genshin_go_ui::icons;
use genshin_go_ui::keyboard::{FocusHandle, register_button, restore_focus};
use genshin_go_ui::spacing::{RADIUS_CONTROL, SPACE_2, SPACE_4};
use genshin_go_ui::tokens::{INK, MUTED_INK, Tone};
use genshin_go_ui::typography::{body_text, card_heading, control_text, muted_text};
use nsh_core::element::AnyElement;
use nsh_core::prelude::*;
use std::{future::Future, pin::Pin, rc::Rc};

/// Represents an asynchronous account operation at the application boundary.
pub type AccountOperation<T> = Pin<Box<dyn Future<Output = Result<T, String>>>>;

pub use genshin_go_core::miyoushe::game_record::{GameRecordOperation, GameRecordRequest};
pub use genshin_go_core::model::{
    AccountProfileCache, Authorization, QrSession, QrStatus, VerifiedRoleInfo,
};

#[derive(Clone, PartialEq)]
enum Scan {
    Idle,
    Creating,
    Ready(String),
    Verifying,
    Retry,
}

fn qr_image(url: &str) -> Result<String, String> {
    use std::fmt::Write;
    let qr = qrcodegen::QrCode::encode_text(url, qrcodegen::QrCodeEcc::Medium)
        .map_err(|_| "二维码内容过长，请刷新二维码")?;
    let size = qr.size() + 8;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {size} {size}\"><rect width=\"{size}\" height=\"{size}\" fill=\"white\"/><path fill=\"black\" d=\""
    );
    for y in 0..qr.size() {
        for x in 0..qr.size() {
            if qr.get_module(x, y) {
                let _ = write!(svg, "M{},{}h1v1h-1z ", x + 4, y + 4);
            }
        }
    }
    svg.push_str("\"/></svg>");
    Ok(svg)
}

fn qr_element(url: &str) -> impl IntoElement + use<> {
    match qr_image(url) {
        Ok(markup) => nsh_core::element::svg(nsh_core::element::ImageSrc::svg_markup(&markup))
            .w(px(260.0))
            .h(px(260.0))
            .test_id("authorization-qr")
            .label("米游社授权二维码")
            .into_element(),
        Err(error) => notice_banner(&danger(error)).into_element(),
    }
}

/// Shared UI control signals for the 「账号管理」 page header actions and body.
#[derive(Clone, Copy)]
pub(crate) struct AccountControls {
    page_owner: Owner,
    profile: Signal<Profile>,
    message: Signal<Option<Notice>>,
    scan: Signal<Scan>,
    target: Signal<Option<VerifiedAccount>>,
    generation: Signal<u64>,
    checking: Signal<bool>,
    managing: Signal<bool>,
    focus_add_button: Signal<bool>,
    removal: Signal<Option<VerifiedAccount>>,
    removal_handle: Signal<Option<FocusHandle>>,
    removing: Signal<bool>,
}

impl AccountControls {
    /// Creates the per-session account authorization and QR scan controller.
    pub(crate) fn new(profile: Signal<Profile>) -> Self {
        Self {
            page_owner: Owner::current(),
            profile,
            message: signal(None),
            scan: signal(Scan::Idle),
            target: signal(None),
            generation: signal(0),
            checking: signal(false),
            managing: signal(false),
            focus_add_button: signal(false),
            removal: signal(None),
            removal_handle: signal(None),
            removing: signal(false),
        }
    }
}

fn uid_switcher_label(profile: Signal<Profile>) -> SharedString {
    profile.get().active_uid.map_or_else(
        || "切换 UID".into(),
        |uid| format!("切换 UID · {uid}").into(),
    )
}

fn uid_switcher_tooltip(profile: Signal<Profile>) -> SharedString {
    profile.get().active_uid.map_or_else(
        || "打开 UID 空间管理，切换或创建游戏 UID 数据空间".into(),
        |uid| format!("打开 UID 空间管理，切换或创建游戏 UID 数据空间（当前 UID {uid}）").into(),
    )
}

/// Renders the 「账号管理」 header-right UID switcher and single primary CTA.
#[expect(
    clippy::too_many_lines,
    reason = "renders the header UID switcher and the single reactive primary action at one site"
)]
pub(crate) fn account_header_actions(
    controls: AccountControls,
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    overview: AccountOverviewSession,
    community_sign_in: &crate::community_sign_in::CommunitySignIn,
    game_sign_in: &crate::game_sign_in::GameSignIn,
) -> View {
    let profile = controls.profile;
    let community_needs_renewal = community_sign_in.needs_renewal();
    let game_needs_renewal = game_sign_in.needs_renewal();
    let switcher_overview = overview.clone();
    let switcher_open = overview.uid_panel_open_signal();

    let switcher_button = register_button(
        secondary_button_style(
            view()
                .test_id("account-uid-switcher-toggle")
                .px(px(SPACE_4))
                .py(px(SPACE_2))
                .rounded(px(RADIUS_CONTROL))
                .flex_row()
                .items_center()
                .gap_1()
                .role(AccessibilityRole::Button)
                .cursor_pointer()
                .accessibility_state(move || AccessibilityState {
                    expanded: Some(switcher_open.get()),
                    ..Default::default()
                })
                .label(move || uid_switcher_label(profile))
                .tooltip(styled_tooltip(
                    StyledTooltipProps::new(Placement::Bottom),
                    move || uid_switcher_tooltip(profile),
                ))
                .child(control_text(move || uid_switcher_label(profile)).min_w(px(0.0)))
                .child(icon_svg(icons::CHEVRON_DOWN, IconSize::Small).text_color(MUTED_INK)),
        ),
        Rc::new(move || switcher_overview.toggle_uid_panel()),
        None,
    )
    .0;

    let primary_cta = dynamic(move || {
        let idle = controls.scan.get() == Scan::Idle;
        let state = profile.get();
        let db = db.clone();
        let miyoushe = miyoushe.clone();
        let scan_overview = overview.clone();
        if state.account.is_none() {
            if state.active_uid.is_none() || !idle {
                return None;
            }
            let (btn, handle) =
                primary_focusable_button("扫码添加米哈游账号", move |_| {
                    controls.start_with_overview(
                        db.clone(),
                        miyoushe.clone(),
                        Some(scan_overview.clone()),
                    );
                });
            if controls.focus_add_button.get_untracked() {
                controls.focus_add_button.set(false);
                restore_focus(handle);
            }
            Some(btn.test_id("account-primary-cta").into_element())
        } else if community_needs_renewal.get() || game_needs_renewal.get() {
            if !idle {
                return None;
            }
            Some(
                primary_button("重新扫码续期", move || {
                    controls.start_with_overview(
                        db.clone(),
                        miyoushe.clone(),
                        Some(scan_overview.clone()),
                    );
                })
                .test_id("account-primary-cta")
                .into_element(),
            )
        } else {
            let refresh_overview = overview.clone();
            let enabled_overview = overview.clone();
            let (btn, _) = reactive_primary_button_with(
                move || {
                    if refresh_overview.is_refreshing() {
                        "正在刷新资料…"
                    } else {
                        "刷新米游社资料"
                    }
                },
                {
                    let refresh = overview.clone();
                    move || refresh.refresh_profile(true)
                },
                Some(Rc::new(move || {
                    !enabled_overview.is_refreshing() && controls.scan.get() == Scan::Idle
                })),
            );
            Some(btn.test_id("account-primary-cta").into_element())
        }
    });

    view()
        .test_id("account-header-actions")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(switcher_button)
        .child(primary_cta)
}

/// Renders the 「账号管理」 page body: overview, UID drawer, sign-in, and authorization cards.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::needless_pass_by_value,
    reason = "wires shared workbench account handles into cloned closures at one page root"
)]
pub(crate) fn account_page(
    controls: AccountControls,
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    page: Signal<Page>,
    revisions: RoleDataRevisions,
    overview: AccountOverviewSession,
    community_sign_in: &crate::community_sign_in::CommunitySignIn,
    game_sign_in: &crate::game_sign_in::GameSignIn,
) -> impl IntoElement {
    let profile = controls.profile;
    let scan = controls.scan;
    let message = controls.message;
    let managing = controls.managing;
    let (today, history) = community_sign_in.controls();
    let game_card_sign_in = game_sign_in.clone();
    let game_visible = {
        let game_sign_in = game_sign_in.clone();
        computed(move || game_sign_in.visible())
    };
    let community_needs_renewal = community_sign_in.needs_renewal();
    let game_needs_renewal = game_sign_in.needs_renewal();
    let needs_renewal = computed(move || community_needs_renewal.get() || game_needs_renewal.get());
    let spaces_panel = spaces::spaces_panel(
        db.clone(),
        profile,
        revisions,
        overview.uid_panel_open_signal(),
    );
    let overview_section = {
        let empty_add: Rc<dyn Fn() -> Option<AnyElement>> = {
            let db = db.clone();
            let miyoushe = miyoushe.clone();
            let overview = overview.clone();
            Rc::new(move || {
                if controls.scan.get() != Scan::Idle {
                    return None;
                }
                let db = db.clone();
                let miyoushe = miyoushe.clone();
                let scan_overview = overview.clone();
                let (btn, handle) =
                    primary_focusable_button("扫码添加米哈游账号", move |_| {
                        controls.start_with_overview(
                            db.clone(),
                            miyoushe.clone(),
                            Some(scan_overview.clone()),
                        );
                    });
                if controls.focus_add_button.get_untracked() {
                    controls.focus_add_button.set(false);
                    restore_focus(handle);
                }
                Some(btn.test_id("account-primary-cta").into_element())
            })
        };
        let auth_section: Rc<dyn Fn() -> AnyElement> = {
            let db = db.clone();
            let miyoushe = miyoushe.clone();
            let overview = overview.clone();
            Rc::new(move || {
                saved_account_view(
                    controls,
                    db.clone(),
                    miyoushe.clone(),
                    profile,
                    scan,
                    managing,
                    needs_renewal,
                    overview.clone(),
                )
                .into_element()
            })
        };
        overview.clone().overview_section(empty_add, auth_section)
    };
    let data_overview = {
        let overview = overview.clone();
        dynamic(move || {
            let state = profile.get();
            if state.active_uid.is_none() && state.account.is_none() {
                return None;
            }
            Some(overview.data_overview_section(page))
        })
    };
    let refresh_db = db.clone();
    let refresh_miyoushe = miyoushe.clone();
    let feedback_overview = overview;
    let feedback = move || {
        controls.feedback(
            refresh_db.clone(),
            refresh_miyoushe.clone(),
            feedback_overview.clone(),
        )
    };

    view()
        .gap_3()
        .child(overview_section)
        .child(when(
            move || scan.get() != Scan::Idle || message.get().is_some(),
            feedback,
        ))
        .child(spaces_panel)
        .child(today)
        .child(history)
        .child(when(
            move || game_visible.get(),
            move || {
                card_surface()
                    .test_id("game-sign-in-card")
                    .child(game_card_sign_in.section())
            },
        ))
        .child(data_overview)
}

#[expect(
    clippy::too_many_arguments,
    reason = "keeps the account state signals explicit at the single render site"
)]
fn saved_account_view(
    controls: AccountControls,
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    profile: Signal<Profile>,
    scan: Signal<Scan>,
    managing: Signal<bool>,
    needs_renewal: Memo<bool>,
    overview: AccountOverviewSession,
) -> impl IntoElement {
    dynamic(move || {
        let idle = scan.get() == Scan::Idle;
        let start_db = db.clone();
        let start_miyoushe = miyoushe.clone();
        let Some(account) = profile.get().account else {
            return view()
                .test_id("account-authorization-card")
                .w_full()
                .min_w(px(0.0))
                .gap_2()
                .child(card_heading("米游社授权"))
                .child(control_text("尚未保存米哈游账号"))
                .child(
                    muted_text(
                        "请点击上方「扫码添加米哈游账号」；授权后将自动检查社区签到与游戏签到，并同步米游社资料。",
                    )
                    .w_full()
                    .min_w(px(0.0)),
                )
                .into_element();
        };
        let id = account.account_id.clone();
        let manage_db = db.clone();
        let manage_miyoushe = miyoushe.clone();
        let mut actions = view()
            .w_full()
            .min_w(px(0.0))
            .flex_row()
            .flex_wrap()
            .gap_2();
        if idle && !needs_renewal.get() {
            actions = actions.child(button(format!("重新扫码：{id}"), {
                let db = start_db.clone();
                let miyoushe = start_miyoushe.clone();
                let overview = overview.clone();
                move || {
                    controls.start_with_overview(
                        db.clone(),
                        miyoushe.clone(),
                        Some(overview.clone()),
                    );
                }
            }));
        }
        if idle {
            actions = actions.child(button("管理授权", move || {
                managing.update(|open| *open = !*open);
            }));
        }
        view()
            .test_id("account-authorization-card")
            .w_full()
            .min_w(px(0.0))
            .gap_2()
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(card_heading(format!("米哈游账号：{id}")).tabular_nums())
                    .child(tone_badge(
                        if needs_renewal.get() {
                            "需续期"
                        } else {
                            "有效"
                        },
                        if needs_renewal.get() {
                            Tone::Neutral
                        } else {
                            Tone::Accent
                        },
                    )),
            )
            .child(
                body_text(format!("已验证游戏 UID：{}", account.uid))
                    .tabular_nums()
                    .text_color(INK),
            )
            .child(
                muted_text("自动签到策略：启动器打开、北京跨日与系统唤醒时检查社区签到与已开启的游戏签到。")
                    .w_full()
                    .min_w(px(0.0)),
            )
            .child(actions)
            .child(when(
                move || idle && managing.get(),
                move || {
                    controls.management(
                        manage_db.clone(),
                        manage_miyoushe.clone(),
                        account.clone(),
                    )
                },
            ))
            .into_element()
    })
}

impl AccountControls {
    fn feedback(
        self,
        db: Result<LocalDb, String>,
        miyoushe: Rc<dyn MiyoushePort>,
        overview: AccountOverviewSession,
    ) -> impl IntoElement {
        let scan = self.scan;
        view()
            .gap_2()
            .child(dynamic(move || {
                (scan.get() != Scan::Idle)
                    .then(|| self.target.get())
                    .flatten()
                    .map(|account| {
                        control_text(format!("正在续期米哈游账号：{}", account.account_id))
                            .tabular_nums()
                    })
            }))
            .child(status_notice(self.message))
            .child(dynamic(move || match scan.get() {
                Scan::Ready(url) => Some(qr_element(&url)),
                Scan::Idle | Scan::Creating | Scan::Verifying | Scan::Retry => None,
            }))
            .child(when(
                move || scan.get() == Scan::Retry,
                move || {
                    let db = db.clone();
                    let miyoushe = miyoushe.clone();
                    let overview = overview.clone();
                    button("刷新二维码", move || {
                        self.start_with_overview(
                            db.clone(),
                            miyoushe.clone(),
                            Some(overview.clone()),
                        );
                    })
                },
            ))
            .child(when(
                move || scan.get() != Scan::Idle,
                move || button("取消扫码", move || self.cancel_scan()),
            ))
    }

    fn spawn_on_page(self, task: impl Future<Output = ()> + 'static) {
        self.page_owner.run(|| {
            spawn(task);
        });
    }

    fn start_with_overview(
        self,
        db: Result<LocalDb, String>,
        miyoushe: Rc<dyn MiyoushePort>,
        overview: Option<AccountOverviewSession>,
    ) {
        if self.scan.get_untracked() == Scan::Idle {
            self.target.set(self.profile.get_untracked().account);
        }
        self.generation.update(|g| *g += 1);
        let current = self.generation.get_untracked();
        self.scan.set(Scan::Creating);
        self.message.set(Some(Notice::info("正在获取二维码…")));
        self.spawn_on_page(self.authorize(
            db,
            miyoushe,
            current,
            self.target.get_untracked(),
            overview,
        ));
    }

    fn cancel_scan(self) {
        self.generation.update(|g| *g += 1);
        self.scan.set(Scan::Idle);
        self.message.set(Some(Notice::info("已取消扫码")));
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the account is cloned into the render closures before the view is built"
    )]
    fn management(
        self,
        db: Result<LocalDb, String>,
        miyoushe: Rc<dyn MiyoushePort>,
        account: VerifiedAccount,
    ) -> impl IntoElement {
        let check_db = db.clone();
        let id = account.account_id.clone();
        let remove_account = account.clone();
        let (remove_button, remove_handle) = focusable_button(
            format!("移除账号：{}", account.account_id),
            move |_| {
                self.confirm_removal(&remove_account);
            },
        );
        self.removal_handle.set(remove_handle);
        view()
            .w_full()
            .min_w(px(0.0))
            .gap_2()
            .child(
                action_row()
                    .child(button(format!("检查授权：{id}"), move || {
                        self.check(check_db.clone(), miyoushe.clone(), id.clone());
                    }))
                    .child(remove_button),
            )
            .child(when(
                move || self.removal.get().is_some(),
                move || self.removal_dialog(db.clone()),
            ))
    }

    fn check(self, db: Result<LocalDb, String>, miyoushe: Rc<dyn MiyoushePort>, id: String) {
        if self.checking.get_untracked() {
            return;
        }
        self.checking.set(true);
        let current = self.generation.get_untracked();
        self.message
            .set(Some(Notice::info(format!("正在检查账号 {id} 授权…"))));
        let grant = db.and_then(|db| db.grant(GrantScope::WebAccountById(&id)));
        self.spawn_on_page(async move {
            let result = match grant {
                Ok(grant) => match grant.authorization {
                    Some(auth) => miyoushe.check_authorization(auth, grant.device_id).await,
                    None => Err("账号授权不存在，请重新扫码".into()),
                },
                Err(error) => Err(error),
            };
            self.checking.set(false);
            if self.generation.get_untracked() == current {
                self.message.set(Some(match result {
                    Ok(true) => Notice::success(format!("账号 {id} 米游社授权有效")),
                    Ok(false) => Notice::warning(format!("账号 {id} 授权已失效，请重新扫码")),
                    Err(error) => danger(error),
                }));
            }
        });
    }

    fn confirm_removal(self, account: &VerifiedAccount) {
        if self.removal.get_untracked().is_some() || self.removing.get_untracked() {
            return;
        }
        self.removal.set(Some(account.clone()));
    }

    fn cancel_removal(self) {
        if self.removal.get_untracked().is_some() {
            self.removal.set(None);
        }
    }

    fn removal_dialog(self, db: Result<LocalDb, String>) -> nsh_core::element::Dialog {
        let Some(account) = self.removal.get_untracked() else {
            return confirm_dialog(
                ConfirmDialogProps {
                    dialog_test_id: "account-removal-dialog",
                    card_test_id: "account-removal-card",
                    body_test_id: "account-removal-body",
                    cancel_test_id: "account-removal-cancel",
                    accept_test_id: "account-removal-confirm",
                    title: "确认移除米哈游账号？".into(),
                    body: "移除后，该账号的自动签到将暂停，需重新授权。各游戏 UID 数据空间和本地已拥有角色记录会保留。".into(),
                    cancel_label: "取消".into(),
                    accept_label: "移除米哈游账号".into(),
                    destructive: true,
                    restore_to: self.removal_handle.get_untracked(),
                },
                move || self.cancel_removal(),
                move || self.cancel_removal(),
            );
        };
        let cancel_controls = self;
        let accept_controls = self;
        let accept_account = account.clone();
        confirm_dialog(
            ConfirmDialogProps {
                dialog_test_id: "account-removal-dialog",
                card_test_id: "account-removal-card",
                body_test_id: "account-removal-body",
                cancel_test_id: "account-removal-cancel",
                accept_test_id: "account-removal-confirm",
                title: format!("移除米哈游账号 {}？", account.account_id).into(),
                body: format!(
                    "移除后，米哈游账号 {} 的自动签到将暂停，需重新授权。各游戏 UID 数据空间和本地已拥有角色记录会保留。",
                    account.account_id
                )
                .into(),
                cancel_label: "取消".into(),
                accept_label: "移除米哈游账号".into(),
                destructive: true,
                restore_to: self.removal_handle.get_untracked(),
            },
            move || cancel_controls.cancel_removal(),
            move || accept_controls.perform_removal(&db, &accept_account),
        )
    }

    fn perform_removal(self, db: &Result<LocalDb, String>, account: &VerifiedAccount) {
        self.removal.set(None);
        if self.removing.get_untracked() {
            return;
        }
        self.removing.set(true);
        match db
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|db| db.remove_authorization(account))
        {
            Ok(state) => {
                self.generation.update(|g| *g += 1);
                self.focus_add_button.set(true);
                self.managing.set(false);
                self.profile.set(state);
                self.message
                    .set(Some(Notice::success("已移除米游社授权，已保留 UID 数据")));
            }
            Err(error) => {
                self.message
                    .set(Some(danger(format!("移除账号失败：{}", local_db(&error)))));
                restore_focus(self.removal_handle.get_untracked());
            }
        }
        self.removing.set(false);
    }

    async fn authorize(
        self,
        db: Result<LocalDb, String>,
        miyoushe: Rc<dyn MiyoushePort>,
        current: u64,
        expected_account: Option<VerifiedAccount>,
        overview: Option<AccountOverviewSession>,
    ) {
        let Self {
            generation,
            scan,
            message,
            profile,
            ..
        } = self;
        let device_id = match db
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|db| db.grant(GrantScope::DeviceOnly))
        {
            Ok(grant) => grant.device_id,
            Err(error) => {
                scan.set(Scan::Retry);
                message.set(Some(danger(error)));
                return;
            }
        };
        let result = miyoushe.create_qr(device_id).await;
        if generation.get_untracked() != current {
            return;
        }
        match result {
            Ok(qr) => {
                scan.set(Scan::Ready(qr.url.clone()));
                message.set(Some(Notice::info("等待扫描：请使用米游社扫码")));
                loop {
                    nsh_core::element::timer(std::time::Duration::from_secs(2)).await;
                    if generation.get_untracked() != current {
                        return;
                    }
                    let result = miyoushe.poll_qr(qr.clone()).await;
                    if generation.get_untracked() != current {
                        return;
                    }
                    match result {
                        Ok(QrStatus::Waiting) => continue,
                        Ok(QrStatus::Scanned) => {
                            message.set(Some(Notice::info("等待确认：请在米游社确认授权")));
                            continue;
                        }
                        Ok(QrStatus::Confirmed(authorization)) => {
                            scan.set(Scan::Verifying);
                            message.set(Some(Notice::info("正在验证游戏 UID 归属…")));
                            let result = verify_authorization(
                                miyoushe.as_ref(),
                                &authorization,
                                &qr.device,
                                expected_account.as_ref(),
                            )
                            .await;
                            if generation.get_untracked() != current {
                                return;
                            }
                            scan.set(Scan::Idle);
                            let role = match result {
                                Ok(role) => role,
                                Err(error) => {
                                    message.set(Some(danger(error)));
                                    break;
                                }
                            };
                            let committed = commit_authorization_with_role(
                                db.as_ref(),
                                authorization,
                                role,
                                expected_account.as_ref(),
                                profile,
                                message,
                            );
                            if committed && let Some(overview) = overview {
                                overview.reload_now();
                                overview.refresh_profile(false);
                            }
                            break;
                        }
                        Ok(QrStatus::Expired) => {
                            message.set(Some(Notice::warning("二维码已过期，请刷新二维码")));
                        }
                        Ok(QrStatus::Cancelled) => {
                            self.cancel_scan();
                            break;
                        }
                        Err(error) => message.set(Some(danger(error))),
                    }
                    scan.set(Scan::Retry);
                    break;
                }
            }
            Err(error) => {
                scan.set(Scan::Retry);
                message.set(Some(danger(error)));
            }
        }
    }
}

fn persist_verified_role_cache(db: Result<&LocalDb, &String>, role: VerifiedRoleInfo) {
    if let Ok(db) = db {
        let seed = AccountProfileCache {
            uid: role.uid,
            nickname: role.nickname,
            region_name: role.region_name,
            avatar_url: None,
            adventure_rank: role.adventure_rank,
            active_days: None,
            achievement_number: None,
            avatar_number: None,
            full_fetter_avatar_num: None,
            spiral_abyss: None,
            role_combat_round: None,
            updated_at: 0,
        };
        let _ = db.save_account_profile_cache(&seed);
    }
}

fn commit_authorization_with_role(
    db: Result<&LocalDb, &String>,
    authorization: Authorization,
    role: VerifiedRoleInfo,
    expected_account: Option<&VerifiedAccount>,
    profile: Signal<Profile>,
    message: Signal<Option<Notice>>,
) -> bool {
    let uid = role.uid.clone();
    commit_authorization_inner(
        db,
        authorization,
        &uid,
        Some(role),
        expected_account,
        profile,
        message,
    )
}

#[cfg(all(test, target_os = "windows"))]
fn commit_authorization(
    db: Result<&LocalDb, &String>,
    authorization: Authorization,
    uid: &str,
    expected_account: Option<&VerifiedAccount>,
    profile: Signal<Profile>,
    message: Signal<Option<Notice>>,
) {
    commit_authorization_inner(
        db,
        authorization,
        uid,
        None,
        expected_account,
        profile,
        message,
    );
}

fn commit_authorization_inner(
    db: Result<&LocalDb, &String>,
    authorization: Authorization,
    uid: &str,
    role: Option<VerifiedRoleInfo>,
    expected_account: Option<&VerifiedAccount>,
    profile: Signal<Profile>,
    message: Signal<Option<Notice>>,
) -> bool {
    let resolved_db = db.map_err(Clone::clone);
    match resolved_db
        .clone()
        .and_then(|db| db.save_authorization(authorization, uid, expected_account))
    {
        Ok(state) => {
            if let Some(role) = role {
                persist_verified_role_cache(db, role);
            }
            profile.set(state);
            let status = if expected_account.is_some() {
                "米游社授权已续期"
            } else {
                "米游社授权已保存"
            };
            message.set(Some(Notice::success(status)));
            true
        }
        Err(error) => {
            let mut status = format!("保存米游社授权失败：{}", local_db(&error));
            match resolved_db.and_then(LocalDb::load_profile) {
                Ok(state) => profile.set(state),
                Err(_) => status.push_str("。请重新打开启动器"),
            }
            message.set(Some(danger(status)));
            false
        }
    }
}

async fn verify_authorization(
    miyoushe: &dyn MiyoushePort,
    authorization: &Authorization,
    device_id: &str,
    expected: Option<&VerifiedAccount>,
) -> Result<VerifiedRoleInfo, String> {
    if expected.is_some_and(|account| account.account_id != authorization.account_id) {
        return Err("扫码账号与待更新账号不一致，请使用原账号重新扫码".into());
    }
    let role = miyoushe
        .verify_role(authorization.clone(), device_id.to_owned())
        .await?;
    crate::profile::validate_uid(&role.uid).map_err(|_| "米游社返回的游戏 UID 无效")?;
    if expected.is_some_and(|account| account.uid != role.uid) {
        return Err("验证所得游戏 UID 与原授权不一致，已保留原授权".into());
    }
    Ok(role)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_cookie_secrets() {
        let authorization = Authorization {
            account_id: "10001".into(),
            cookie_header: "cookie_token=secret-web-token".into(),
            community_cookie: Some("stoken=secret-community-token".into()),
        };
        let formatted = format!("{authorization:?}");
        assert!(formatted.contains("10001"));
        assert!(formatted.contains("[REDACTED]"));
        assert!(!formatted.contains("secret-web-token"));
        assert!(!formatted.contains("secret-community-token"));
    }

    #[test]
    fn masks_uid_and_formats_mora_values() {
        assert_eq!(overview::mask_uid("100000007"), "10*****07");
        assert_eq!(overview::mask_uid("1234"), "1234");
        assert_eq!(overview::format_mora_value(7_000_000), "700万");
        assert_eq!(overview::format_mora_value(7_128), "7,128");
    }
}

#[cfg(all(test, target_os = "windows"))]
mod windows_tests {
    use super::*;
    use crate::local_db::{AppDataDir, ToggleFailingCipher};
    use nsh_core::{ApproxTextEngine, Core, element::Root};
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct DirGuard(std::path::PathBuf);

    impl DirGuard {
        fn new(tag: &str) -> Result<Self, String> {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let dir = std::env::temp_dir().join(format!(
                "genshin-go-accounts-{tag}-{}-{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            Ok(Self(dir))
        }
    }

    impl Drop for DirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    static RENEWAL_FAILURE_RAN: AtomicBool = AtomicBool::new(false);
    static CONFLICT_RELOAD_RAN: AtomicBool = AtomicBool::new(false);

    #[derive(Clone, PartialEq, Props)]
    struct CommitProbeProps {
        mode: Prop<String>,
    }

    fn verify_renewal_failure_keeps_old_account() -> Result<(), String> {
        let dir = DirGuard::new("renewal")?;
        let (cipher, fail_protect) = ToggleFailingCipher::new();
        let db = LocalDb::open_with_cipher(AppDataDir::new(&dir.0)?, Arc::new(cipher))?;
        let initial = db.save_authorization(
            Authorization {
                account_id: "10001".into(),
                cookie_header: "account_id=10001; cookie_token=old".into(),
                community_cookie: Some("stoken=old-comm".into()),
            },
            "100000001",
            None,
        )?;
        let profile = signal(initial.clone());
        let message = signal(None::<Notice>);

        fail_protect.store(true, Ordering::Release);
        commit_authorization(
            Ok(&db),
            Authorization {
                account_id: "10001".into(),
                cookie_header: "account_id=10001; cookie_token=new".into(),
                community_cookie: Some("stoken=new-comm".into()),
            },
            "100000001",
            initial.account.as_ref(),
            profile,
            message,
        );
        assert!(
            message
                .get_untracked()
                .as_ref()
                .is_some_and(|notice| notice.message().starts_with("保存米游社授权失败："))
        );
        assert_eq!(profile.get_untracked().account, initial.account);
        let kept = db
            .grant(GrantScope::WebAccountById("10001"))?
            .authorization
            .ok_or("old authorization missing")?;
        assert_eq!(kept.cookie_header, "account_id=10001; cookie_token=old");

        fail_protect.store(false, Ordering::Release);
        commit_authorization(
            Ok(&db),
            Authorization {
                account_id: "10001".into(),
                cookie_header: "account_id=10001; cookie_token=new".into(),
                community_cookie: None,
            },
            "100000001",
            initial.account.as_ref(),
            profile,
            message,
        );
        assert_eq!(
            message.get_untracked().as_ref().map(Notice::message),
            Some("米游社授权已续期")
        );
        assert_ne!(profile.get_untracked().account, initial.account);
        let updated = db
            .grant(GrantScope::WebAccountById("10001"))?
            .authorization
            .ok_or("renewed authorization missing")?;
        assert_eq!(updated.cookie_header, "account_id=10001; cookie_token=new");
        Ok(())
    }

    fn verify_conflict_reloads_latest_account() -> Result<(), String> {
        let dir = DirGuard::new("conflict")?;
        let (cipher, _) = ToggleFailingCipher::new();
        let db = LocalDb::open_with_cipher(AppDataDir::new(&dir.0)?, Arc::new(cipher))?;
        let initial = db.save_authorization(
            Authorization {
                account_id: "10001".into(),
                cookie_header: "account_id=10001; cookie_token=old".into(),
                community_cookie: None,
            },
            "100000001",
            None,
        )?;
        let expected = initial
            .account
            .clone()
            .ok_or("initial authorization missing")?;
        db.remove_authorization(&expected)?;
        let other = db.save_authorization(
            Authorization {
                account_id: "20002".into(),
                cookie_header: "account_id=20002; cookie_token=other".into(),
                community_cookie: None,
            },
            "100000002",
            None,
        )?;
        let profile = signal(initial);
        let message = signal(None::<Notice>);
        commit_authorization(
            Ok(&db),
            Authorization {
                account_id: "10001".into(),
                cookie_header: "account_id=10001; cookie_token=new".into(),
                community_cookie: None,
            },
            "100000001",
            Some(&expected),
            profile,
            message,
        );
        assert!(
            message
                .get_untracked()
                .as_ref()
                .is_some_and(|notice| notice.message().starts_with("保存米游社授权失败："))
        );
        assert_eq!(profile.get_untracked().account, other.account);
        Ok(())
    }

    #[component]
    fn CommitProbe(props: CommitProbeProps) -> impl IntoElement {
        let mode = props.mode.get_untracked();
        if mode == "renewal" {
            assert_eq!(verify_renewal_failure_keeps_old_account(), Ok(()));
            RENEWAL_FAILURE_RAN.store(true, Ordering::Release);
        } else {
            assert_eq!(verify_conflict_reloads_latest_account(), Ok(()));
            CONFLICT_RELOAD_RAN.store(true, Ordering::Release);
        }
        view()
    }

    #[test]
    fn failed_renewal_write_preserves_old_account_and_recovers_on_retry() {
        let mut core = Core::new(ApproxTextEngine, size(px(200.0), px(200.0)));
        core.mount_root(&Root::new::<CommitProbe>(|| CommitProbeProps {
            mode: Prop::new("renewal".to_owned()),
        }));
        let _ = core.commit();
        assert!(RENEWAL_FAILURE_RAN.load(Ordering::Acquire));
    }

    #[test]
    fn conflicted_save_reloads_latest_account_in_ui_signal() {
        let mut core = Core::new(ApproxTextEngine, size(px(200.0), px(200.0)));
        core.mount_root(&Root::new::<CommitProbe>(|| CommitProbeProps {
            mode: Prop::new("conflict".to_owned()),
        }));
        let _ = core.commit();
        assert!(CONFLICT_RELOAD_RAN.load(Ordering::Acquire));
    }

    struct StartupNicknamePort {
        verify_calls: Rc<Cell<usize>>,
        record_calls: Rc<Cell<usize>>,
    }

    impl MiyoushePort for StartupNicknamePort {
        fn verify_role(
            &self,
            _authorization: Authorization,
            _device_id: String,
        ) -> AccountOperation<VerifiedRoleInfo> {
            let calls = Rc::clone(&self.verify_calls);
            Box::pin(async move {
                calls.set(calls.get() + 1);
                Ok(VerifiedRoleInfo {
                    uid: "100000001".into(),
                    nickname: Some("望月旅人".into()),
                    region_name: Some("天空岛".into()),
                    adventure_rank: Some(60),
                })
            })
        }

        fn fetch_account_profile(&self, _request: GameRecordRequest) -> GameRecordOperation {
            let calls = Rc::clone(&self.record_calls);
            Box::pin(async move {
                calls.set(calls.get() + 1);
                Err(genshin_go_core::miyoushe::game_record::GameRecordFailure::Verification)
            })
        }
    }

    #[test]
    fn commit_authorization_with_role_populates_nickname_cache_before_profile_update()
    -> Result<(), String> {
        let dir = Rc::new(DirGuard::new("role-cache")?);
        let (cipher, fail_protect) = ToggleFailingCipher::new();
        let db = LocalDb::open_with_cipher(AppDataDir::new(&dir.0)?, Arc::new(cipher))?;
        let observed: Rc<RefCell<Vec<Option<String>>>> = Rc::new(RefCell::new(Vec::new()));
        let observed_ref = Rc::clone(&observed);
        let db_for_view = db.clone();
        let fail_for_view = Arc::clone(&fail_protect);
        let dir_guard = Rc::clone(&dir);
        let step_result: Rc<RefCell<Option<Result<(), String>>>> = Rc::new(RefCell::new(None));
        let step_probe = Rc::clone(&step_result);

        let mut harness =
            crate::launcher::page_harness::PageHarness::open(400.0, 200.0, move || {
                let _keep_dir = dir_guard;
                let profile = signal(Profile::default());
                let message = signal(None::<Notice>);
                let observed_db = db_for_view.clone();
                let observed_list = Rc::clone(&observed_ref);
                effect(move || {
                    if let Some(account) = profile.get().account {
                        let cached = observed_db
                            .load_account_profile_cache(&account.uid)
                            .ok()
                            .flatten()
                            .and_then(|entry| entry.nickname);
                        observed_list.borrow_mut().push(cached);
                    }
                });

                let run = (|| -> Result<(), String> {
                    let auth = Authorization {
                        account_id: "10001".into(),
                        cookie_header: "account_id=10001; cookie_token=token".into(),
                        community_cookie: None,
                    };
                    let role = VerifiedRoleInfo {
                        uid: "100000001".into(),
                        nickname: Some("望月旅人".into()),
                        region_name: Some("天空岛".into()),
                        adventure_rank: Some(60),
                    };

                    fail_for_view.store(true, Ordering::Release);
                    let failed = commit_authorization_with_role(
                        Ok(&db_for_view),
                        auth.clone(),
                        role.clone(),
                        None,
                        profile,
                        message,
                    );
                    if failed {
                        return Err("failed authorization write unexpectedly returned true".into());
                    }
                    if db_for_view
                        .load_account_profile_cache("100000001")?
                        .is_some()
                    {
                        return Err("failed authorization write populated profile cache".into());
                    }

                    fail_for_view.store(false, Ordering::Release);
                    if !commit_authorization_with_role(
                        Ok(&db_for_view),
                        auth,
                        role,
                        None,
                        profile,
                        message,
                    ) {
                        return Err("expected commit_authorization_with_role to succeed".into());
                    }
                    Ok(())
                })();
                *step_probe.borrow_mut() = Some(run);
                view()
            });
        harness.run_tasks();

        step_result
            .borrow_mut()
            .take()
            .ok_or_else(|| "probe did not execute".to_owned())??;
        assert_eq!(observed.borrow().as_slice(), &[Some("望月旅人".to_owned())]);
        Ok(())
    }

    #[test]
    fn account_overview_syncs_in_game_nickname_on_startup_and_falls_back_on_verification_error()
    -> Result<(), String> {
        let dir = Rc::new(DirGuard::new("startup-nickname")?);
        let db = LocalDb::open(AppDataDir::new(&dir.0)?)?;
        let initial_profile = db.save_authorization(
            Authorization {
                account_id: "10001".into(),
                cookie_header: "account_id=10001; cookie_token=ok".into(),
                community_cookie: None,
            },
            "100000001",
            None,
        )?;
        assert!(db.load_account_profile_cache("100000001")?.is_none());

        let verify_calls = Rc::new(Cell::new(0));
        let record_calls = Rc::new(Cell::new(0));
        let miyoushe: Rc<dyn MiyoushePort> = Rc::new(StartupNicknamePort {
            verify_calls: Rc::clone(&verify_calls),
            record_calls: Rc::clone(&record_calls),
        });
        let db_for_view = db.clone();
        let dir_guard = Rc::clone(&dir);

        let mut harness =
            crate::launcher::page_harness::PageHarness::open(800.0, 600.0, move || {
                let _keep_dir = dir_guard;
                let profile = signal(initial_profile);
                let overview = AccountOverviewSession::new(
                    Ok(db_for_view.clone()),
                    Rc::clone(&miyoushe),
                    profile,
                    RoleDataRevisions::new(),
                    None,
                );
                let community = crate::community_sign_in::CommunitySignIn::new(
                    Ok(db_for_view.clone()),
                    &miyoushe,
                    profile,
                );
                let game = crate::game_sign_in::GameSignIn::new(
                    Ok(db_for_view.clone()),
                    &miyoushe,
                    profile,
                );
                let sidebar = overview.sidebar_state(&community, &game);
                let sidebar_subtitle = Rc::clone(&sidebar.subtitle);
                let sidebar_tooltip = Rc::clone(&sidebar.subtitle_tooltip);
                let switch_db = db_for_view;
                view()
                    .child(
                        view()
                            .test_id("probe-sidebar-title")
                            .child(control_text(move || SharedString::from((sidebar.title)()))),
                    )
                    .child(view().test_id("probe-sidebar-subtitle").child(control_text(
                        move || SharedString::from((sidebar_subtitle)()),
                    )))
                    .child(
                        view()
                            .test_id("probe-sidebar-tooltip")
                            .child(control_text(
                                move || SharedString::from((sidebar_tooltip)()),
                            )),
                    )
                    .child(
                        overview
                            .overview_section(Rc::new(|| None), Rc::new(|| view().into_element())),
                    )
                    .child(
                        button("切换本地空间", move || {
                            if let Ok(next) = switch_db.select_uid("987654321", true) {
                                profile.set(next);
                            }
                        })
                        .test_id("probe-switch-local"),
                    )
            });
        harness.run_tasks();

        assert_eq!(verify_calls.get(), 1);
        assert_eq!(record_calls.get(), 1);
        assert_eq!(harness.text("probe-sidebar-title"), "望月旅人");
        assert_eq!(harness.text("probe-sidebar-subtitle"), "UID 100000001");
        assert_eq!(harness.text("probe-sidebar-tooltip"), "UID 100000001");
        let hero_text = harness.text("account-hero-card");
        assert!(hero_text.contains("望月旅人"));
        assert!(hero_text.contains("天空岛"));
        assert!(hero_text.contains("已关联米哈游账号"));
        assert_eq!(harness.text("account-stat-adventure-rank"), "60");
        assert_eq!(
            db.load_account_profile_cache("100000001")?
                .and_then(|cache| cache.nickname),
            Some("望月旅人".into())
        );

        harness.press("probe-switch-local");
        harness.run_tasks();
        assert_eq!(harness.text("probe-sidebar-title"), "本地游戏空间");
        assert_eq!(harness.text("probe-sidebar-subtitle"), "UID 987654321");
        assert_eq!(harness.text("probe-sidebar-tooltip"), "UID 987654321");
        let local_hero = harness.text("account-hero-card");
        assert!(local_hero.contains("本地游戏空间"));
        assert!(local_hero.contains("当前为本地游戏数据空间（未绑定当前米哈游账号）"));
        Ok(())
    }

    struct BlockedSignInPort;

    impl MiyoushePort for BlockedSignInPort {
        fn sign_in_clock(&self) -> Option<crate::sign_in::Clock> {
            Some(crate::sign_in::Clock {
                day: 20_500,
                suspended: std::time::Duration::ZERO,
            })
        }

        fn community_sign_in(
            &self,
            _request: crate::community_sign_in::SignInRequest,
        ) -> crate::community_sign_in::Operation {
            Box::pin(async { Err(crate::sign_in::Failure::Authorization) })
        }

        fn game_sign_in(
            &self,
            _request: crate::game_sign_in::GameSignInRequest,
        ) -> crate::game_sign_in::Operation {
            Box::pin(async { Err(crate::sign_in::Failure::Authorization) })
        }

        fn verify_role(
            &self,
            _authorization: Authorization,
            _device_id: String,
        ) -> AccountOperation<VerifiedRoleInfo> {
            Box::pin(async {
                Ok(VerifiedRoleInfo {
                    uid: "123450541".into(),
                    nickname: Some("望月旅人".into()),
                    region_name: Some("天空岛".into()),
                    adventure_rank: Some(60),
                })
            })
        }

        fn check_authorization(
            &self,
            _authorization: Authorization,
            _device_id: String,
        ) -> AccountOperation<bool> {
            Box::pin(async { Ok(false) })
        }

        fn fetch_account_profile(&self, request: GameRecordRequest) -> GameRecordOperation {
            Box::pin(async move {
                Ok(AccountProfileCache {
                    uid: request.account.uid,
                    nickname: Some("望月旅人".into()),
                    region_name: Some("天空岛".into()),
                    avatar_url: None,
                    adventure_rank: Some(60),
                    active_days: Some(986),
                    achievement_number: Some(1380),
                    avatar_number: Some(70),
                    full_fetter_avatar_num: Some(26),
                    spiral_abyss: Some("12-3".into()),
                    role_combat_round: Some(10),
                    updated_at: 1_700_000_000,
                })
            })
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "builds the fake port and renders the blocked account page in one isolation test"
    )]
    fn blocked_authorization_keeps_one_renewal_entry_and_pauses_game_switch() -> Result<(), String>
    {
        let dir = Rc::new(DirGuard::new("blocked-ui")?);
        let db = LocalDb::open(AppDataDir::new(&dir.0)?)?;
        let initial_profile = db.save_authorization(
            Authorization {
                account_id: "200000001".into(),
                cookie_header: "account_id_v2=fixture; ltoken=fixture".into(),
                community_cookie: Some("ltoken_v2=fixture".into()),
            },
            "123450541",
            None,
        )?;
        let miyoushe: Rc<dyn MiyoushePort> = Rc::new(BlockedSignInPort);
        let db_for_view = db.clone();
        let dir_guard = Rc::clone(&dir);
        let mut harness =
            crate::launcher::page_harness::PageHarness::open(1040.0, 900.0, move || {
                let _keep_dir = dir_guard;
                let profile = signal(initial_profile);
                let page = signal(Page::Account);
                let revisions = RoleDataRevisions::new();
                let controls = AccountControls::new(profile);
                let overview = AccountOverviewSession::new(
                    Ok(db_for_view.clone()),
                    Rc::clone(&miyoushe),
                    profile,
                    revisions,
                    None,
                );
                let community = crate::community_sign_in::CommunitySignIn::new(
                    Ok(db_for_view.clone()),
                    &miyoushe,
                    profile,
                );
                let game = crate::game_sign_in::GameSignIn::new(
                    Ok(db_for_view.clone()),
                    &miyoushe,
                    profile,
                );
                view()
                    .gap_4()
                    .child(account_header_actions(
                        controls,
                        Ok(db_for_view.clone()),
                        Rc::clone(&miyoushe),
                        overview.clone(),
                        &community,
                        &game,
                    ))
                    .child(account_page(
                        controls,
                        Ok(db_for_view.clone()),
                        miyoushe,
                        page,
                        revisions,
                        overview,
                        &community,
                        &game,
                    ))
            });
        harness.run_tasks();

        assert_eq!(
            harness.primary_action_nodes(),
            vec!["account-primary-cta".to_owned()]
        );
        let header = harness.text("account-header-actions");
        assert!(header.contains("切换 UID · 123450541"), "{header}");
        assert!(header.contains("重新扫码续期"), "{header}");
        let renewal_actions = harness
            .visible_texts()
            .into_iter()
            .filter(|text| text == "重新扫码续期")
            .count();
        assert_eq!(renewal_actions, 1, "续期主操作只能保留页头一处");
        assert!(
            !harness
                .visible_texts()
                .iter()
                .any(|text| text.contains("重新扫码：")),
            "授权失效时签到卡与授权卡不得重复续期按钮"
        );

        assert_eq!(
            harness.text("community-sign-in-status"),
            "社区签到：失败，签到授权不可用"
        );
        let community = harness.text("community-sign-in-today");
        assert!(community.contains("米游社社区 · 米游币奖励"), "{community}");
        assert!(community.contains("未领取"), "{community}");
        assert!(community.contains("重新扫码续期"), "{community}");

        assert_eq!(harness.text("game-sign-in-status"), "授权不可用");
        let visible = harness.visible_texts();
        assert!(visible.iter().any(|text| text == "已暂停"));
        assert!(!visible.iter().any(|text| text == "已开启"));
        let game = harness.text("game-sign-in-section");
        assert!(game.contains("原神 · 天空岛（国服官服）"), "{game}");
        assert!(game.contains("重新扫码续期"), "{game}");

        let auth = harness.text("account-authorization-card");
        assert!(auth.contains("米哈游账号：200000001"), "{auth}");
        assert!(auth.contains("需续期"), "{auth}");
        assert!(auth.contains("已验证游戏 UID：123450541"), "{auth}");
        let overview = harness.text("account-data-overview");
        assert!(overview.contains("数据概览"), "{overview}");
        assert!(overview.contains("米游社资料 + 本地记录"), "{overview}");
        assert!(!overview.contains("米游社战绩"), "{overview}");
        Ok(())
    }
}
