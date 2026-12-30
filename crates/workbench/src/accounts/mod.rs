//! Account authorization, overview, and UID space management UI; external effects use the application's environment.

mod bridge;
pub(crate) mod overview;

pub use bridge::NativeAccount;
pub(crate) use bridge::{AccountBridge, mount_notifications};
pub(crate) use overview::AccountOverviewSession;

use crate::error_text::{Notice, danger, local_db};
use crate::launcher::MiyoushePort;
use crate::profile::{Profile, VerifiedAccount};
use genshin_go_core::local_db::{GrantScope, LocalDb};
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
    Scanned(String),
    Ready(String),
    Verifying,
    Retry(Option<String>),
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

/// Shared controller state for the account authorization and QR scan bridge.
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
            removing: signal(false),
        }
    }
}

impl AccountControls {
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

    fn perform_removal(self, db: &Result<LocalDb, String>, account: &VerifiedAccount) {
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
                self.managing.set(false);
                self.profile.set(state);
                self.message
                    .set(Some(Notice::success("已移除米游社授权，游戏记录已保留。")));
            }
            Err(error) => {
                self.message
                    .set(Some(danger(format!("移除账号失败：{}", local_db(&error)))));
            }
        }
        self.removing.set(false);
    }

    #[expect(
        clippy::too_many_lines,
        reason = "keeps one scan state machine for QR status updates and auth commit outcomes in one async flow"
    )]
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
                scan.set(Scan::Retry(None));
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
                            scan.set(Scan::Scanned(qr.url.clone()));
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
                            scan.set(Scan::Retry(Some(qr.url.clone())));
                            message.set(Some(Notice::warning("二维码已过期，请刷新二维码")));
                        }
                        Ok(QrStatus::Cancelled) => {
                            self.cancel_scan();
                            break;
                        }
                        Err(error) => {
                            scan.set(Scan::Retry(Some(qr.url.clone())));
                            message.set(Some(danger(error)));
                        }
                    }
                    break;
                }
            }
            Err(error) => {
                scan.set(Scan::Retry(None));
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
    use genshin_go_core::local_db::{AppDataDir, ToggleFailingCipher};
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
