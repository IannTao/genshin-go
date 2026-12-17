//! Account authorization UI; external effects use the application's environment.
use crate::error_text::{Notice, danger, local_db, notice_banner, status_notice};
use crate::launcher::MiyoushePort;
use crate::local_db::{GrantScope, LocalDb};
use crate::profile::{Profile, VerifiedAccount};
use genshin_go_ui::components::{
    ConfirmDialogProps, action_row, button, card_surface, confirm_dialog, focusable_button,
    primary_focusable_button, tone_badge,
};
use genshin_go_ui::keyboard::FocusHandle;
use genshin_go_ui::tokens::INK;
use genshin_go_ui::tokens::Tone;
use genshin_go_ui::typography::{body_text, card_heading, control_text, muted_text};
use nsh_core::prelude::*;
use std::{future::Future, pin::Pin, rc::Rc};

/// Represents an asynchronous account operation at the application boundary.
pub type AccountOperation<T> = Pin<Box<dyn Future<Output = Result<T, String>>>>;

pub use genshin_go_core::model::{Authorization, QrSession, QrStatus};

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum AuthorizationEntry {
    Account,
    SignIn,
}

#[derive(Clone, Copy)]
struct AccountControls {
    page_owner: Owner,
    profile: Signal<Profile>,
    message: Signal<Option<Notice>>,
    scan: Signal<Scan>,
    target: Signal<Option<VerifiedAccount>>,
    entry: Signal<AuthorizationEntry>,
    generation: Signal<u64>,
    checking: Signal<bool>,
    managing: Signal<bool>,
    focus_add_button: Signal<bool>,
    removal: Signal<Option<VerifiedAccount>>,
    removal_handle: Signal<Option<FocusHandle>>,
    removing: Signal<bool>,
}

pub(crate) fn community_page(
    db: Result<LocalDb, String>,
    miyoushe: Rc<dyn MiyoushePort>,
    profile: Signal<Profile>,
    community_sign_in: &crate::community_sign_in::CommunitySignIn,
    game_sign_in: &crate::game_sign_in::GameSignIn,
) -> impl IntoElement {
    let controls = AccountControls {
        page_owner: Owner::current(),
        profile,
        message: signal(None),
        scan: signal(Scan::Idle),
        target: signal(None),
        entry: signal(AuthorizationEntry::Account),
        generation: signal(0),
        checking: signal(false),
        managing: signal(false),
        focus_add_button: signal(false),
        removal: signal(None),
        removal_handle: signal(None),
        removing: signal(false),
    };
    let scan = controls.scan;
    let entry = controls.entry;
    let managing = controls.managing;
    let focus_add_button = controls.focus_add_button;
    let renew_button = {
        let renew_db = db.clone();
        let renew_miyoushe = miyoushe.clone();
        move |id: &str| {
            let db = renew_db.clone();
            let miyoushe = renew_miyoushe.clone();
            button(format!("重新扫码：{id}"), move || {
                if scan.get_untracked() == Scan::Idle {
                    entry.set(AuthorizationEntry::SignIn);
                    controls.start(db.clone(), miyoushe.clone());
                }
            })
            .into_element()
        }
    };
    let (today, history) = community_sign_in.controls(renew_button.clone());
    let game_card_sign_in = game_sign_in.clone();
    let game_renew_button = renew_button;
    let game_visible = {
        let game_sign_in = game_sign_in.clone();
        computed(move || game_sign_in.visible())
    };
    let community_needs_renewal = community_sign_in.needs_renewal();
    let game_needs_renewal = game_sign_in.needs_renewal();
    let needs_renewal = computed(move || community_needs_renewal.get() || game_needs_renewal.get());
    let refresh_db = db.clone();
    let refresh_miyoushe = miyoushe.clone();
    let feedback = move || controls.feedback(refresh_db.clone(), refresh_miyoushe.clone());
    view()
        .gap_3()
        .child(
            card_heading(move || {
                profile.with(|profile| {
                    profile.account.as_ref().map_or_else(
                        || "米哈游账号".into(),
                        |account| format!("米哈游账号：{}", account.account_id),
                    )
                })
            })
            .tabular_nums(),
        )
        .child(today)
        .child(when(
            move || entry.get() == AuthorizationEntry::SignIn,
            feedback.clone(),
        ))
        .child(history)
        .child(when(
            move || game_visible.get(),
            move || {
                card_surface()
                    .test_id("game-sign-in-card")
                    .child(game_card_sign_in.section(game_renew_button.clone()))
            },
        ))
        .child(saved_account_view(
            controls,
            db,
            miyoushe,
            profile,
            scan,
            entry,
            managing,
            focus_add_button,
            needs_renewal,
        ))
        .child(when(
            move || entry.get() == AuthorizationEntry::Account,
            feedback,
        ))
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
    entry: Signal<AuthorizationEntry>,
    managing: Signal<bool>,
    focus_add_button: Signal<bool>,
    needs_renewal: Memo<bool>,
) -> impl IntoElement {
    dynamic(move || {
        let idle = scan.get() == Scan::Idle;
        let start_db = db.clone();
        let start_miyoushe = miyoushe.clone();
        let Some(account) = profile.get().account else {
            return card_surface()
                .test_id("account-authorization-card")
                .child(card_heading("米游社授权"))
                .child(control_text("尚未保存米哈游账号"))
                .child(muted_text(
                    "扫码添加米哈游账号后，社区签到与游戏签到会自动检查并保存到本机。",
                ))
                .child(idle.then(|| {
                    let (add_button, handle) =
                        primary_focusable_button("扫码添加米哈游账号", move |_| {
                            entry.set(AuthorizationEntry::Account);
                            controls.start(start_db.clone(), start_miyoushe.clone());
                        });
                    if focus_add_button.get_untracked() {
                        focus_add_button.set(false);
                        genshin_go_ui::keyboard::restore_focus(handle);
                    }
                    action_row().child(add_button)
                }))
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
                move || {
                    entry.set(AuthorizationEntry::Account);
                    controls.start(db.clone(), miyoushe.clone());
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
            .child(
                card_surface()
                    .child(
                        view()
                            .w_full()
                            .min_w(px(0.0))
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(card_heading("米游社授权"))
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
                        body_text(format!("已验证游戏 UID：{}", account.uid)).tabular_nums()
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
                    )),
            )
            .into_element()
    })
}

impl AccountControls {
    fn feedback(
        self,
        db: Result<LocalDb, String>,
        miyoushe: Rc<dyn MiyoushePort>,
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
                    button("刷新二维码", move || {
                        self.start(db.clone(), miyoushe.clone());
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

    fn start(self, db: Result<LocalDb, String>, miyoushe: Rc<dyn MiyoushePort>) {
        if self.scan.get_untracked() == Scan::Idle {
            self.target.set(self.profile.get_untracked().account);
        }
        self.generation.update(|g| *g += 1);
        let current = self.generation.get_untracked();
        self.scan.set(Scan::Creating);
        self.message.set(Some(Notice::info("正在获取二维码…")));
        self.spawn_on_page(self.authorize(db, miyoushe, current, self.target.get_untracked()));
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
        self.entry.set(AuthorizationEntry::Account);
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
                    body: "移除后，该账号的自动签到将暂停，需重新授权。各游戏 UID 数据空间和本地角色资料会保留。".into(),
                    cancel_label: "取消".into(),
                    accept_label: "确认移除".into(),
                    destructive: true,
                    restore_to: self.removal_handle.get_untracked(),
                },
                move || self.cancel_removal(),
                move || self.cancel_removal(),
            );
        };
        let cancel_controls = self;
        let accept_db = db;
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
                    "移除后，米哈游账号 {} 的自动签到将暂停，需重新授权。各游戏 UID 数据空间和本地角色资料会保留。",
                    account.account_id
                )
                .into(),
                cancel_label: "取消".into(),
                accept_label: format!("确认移除账号：{}", account.account_id).into(),
                destructive: true,
                restore_to: self.removal_handle.get_untracked(),
            },
            move || cancel_controls.cancel_removal(),
            move || accept_controls.perform_removal(&accept_db, &accept_account),
        )
    }

    fn perform_removal(self, db: &Result<LocalDb, String>, account: &VerifiedAccount) {
        self.removal.set(None);
        if self.removing.get_untracked() {
            return;
        }
        self.removing.set(true);
        self.entry.set(AuthorizationEntry::Account);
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
                genshin_go_ui::keyboard::restore_focus(self.removal_handle.get_untracked());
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
                            let uid = match result {
                                Ok(uid) => uid,
                                Err(error) => {
                                    message.set(Some(danger(error)));
                                    break;
                                }
                            };
                            commit_authorization(
                                db.as_ref(),
                                authorization,
                                &uid,
                                expected_account.as_ref(),
                                profile,
                                message,
                            );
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

fn commit_authorization(
    db: Result<&LocalDb, &String>,
    authorization: Authorization,
    uid: &str,
    expected_account: Option<&VerifiedAccount>,
    profile: Signal<Profile>,
    message: Signal<Option<Notice>>,
) {
    let db = db.map_err(Clone::clone);
    match db
        .clone()
        .and_then(|db| db.save_authorization(authorization, uid, expected_account))
    {
        Ok(state) => {
            profile.set(state);
            let status = if expected_account.is_some() {
                "米游社授权已续期"
            } else {
                "米游社授权已保存"
            };
            message.set(Some(Notice::success(status)));
        }
        Err(error) => {
            let mut status = format!("保存米游社授权失败：{}", local_db(&error));
            match db.and_then(LocalDb::load_profile) {
                Ok(state) => profile.set(state),
                Err(_) => status.push_str("。请重新打开启动器"),
            }
            message.set(Some(danger(status)));
        }
    }
}

async fn verify_authorization(
    miyoushe: &dyn MiyoushePort,
    authorization: &Authorization,
    device_id: &str,
    expected: Option<&VerifiedAccount>,
) -> Result<String, String> {
    if expected.is_some_and(|account| account.account_id != authorization.account_id) {
        return Err("扫码账号与待更新账号不一致，请使用原账号重新扫码".into());
    }
    let uid = miyoushe
        .verify_uid(authorization.clone(), device_id.to_owned())
        .await?;
    crate::profile::validate_uid(&uid).map_err(|_| "米游社返回的游戏 UID 无效")?;
    if expected.is_some_and(|account| account.uid != uid) {
        return Err("验证所得游戏 UID 与原授权不一致，已保留原授权".into());
    }
    Ok(uid)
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
}

#[cfg(all(test, target_os = "windows"))]
mod windows_tests {
    use super::*;
    use crate::local_db::{AppDataDir, ToggleFailingCipher};
    use nsh_core::{ApproxTextEngine, Core, element::Root};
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
}
