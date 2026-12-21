//! TSX shell host for isolated account-page interaction tests.
//!
//! It builds the same mocked `MiYouShe` environment and fixture controls as the
//! Rust fixture root, installs the runtime for the embedded TSX `Workbench` and
//! renders the TSX `AppShell` passed as its children.

use genshin_go_workbench::accounts::{
    AccountOperation, AccountProfileCache, Authorization, GameRecordOperation, GameRecordRequest,
    QrSession, QrStatus, VerifiedRoleInfo,
};
use genshin_go_workbench::community_sign_in::{Operation, Reward, SignInRequest, SignInResult};
use genshin_go_workbench::game_proxy::NoopGameProxyPort;
use genshin_go_workbench::game_sign_in::{
    GameSignInRequest, GameSignInResult, Operation as GameSignInOperation,
};
use genshin_go_workbench::launcher::{MiyoushePort, WorkbenchRuntime};
use genshin_go_workbench::local_db::{AppDataDir, LocalDb};
use genshin_go_workbench::settings::Settings;
use genshin_go_workbench::sign_in::{Clock, Completion, Failure};
use nsh_core::prelude::*;
use std::{
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

const CONFIRMED_WITH_NEW_COOKIE: u32 = 7;
const RENEWED_COOKIE: &str = "fixture-renewed-cookie";

fn claimed(completion: Completion) -> SignInResult {
    SignInResult {
        completion,
        reward_claimed: true,
        reward: Some(Reward {
            name: "米游币".into(),
            count: 30,
        }),
    }
}

struct AccountEnvironment {
    sign_in_day: Signal<u64>,
    suspended_seconds: Signal<u64>,
    sign_in_reply: Signal<Result<SignInResult, Failure>>,
    sign_in_attempts: Signal<u32>,
    game_sign_in_reply: Signal<Result<GameSignInResult, Failure>>,
    game_sign_in_attempts: Signal<u32>,
    uid_lookup: Signal<u32>,
    qr_status: Signal<u32>,
    next_account: Signal<u32>,
}

impl MiyoushePort for AccountEnvironment {
    fn sign_in_clock(&self) -> Option<Clock> {
        Some(Clock {
            day: self.sign_in_day.get_untracked(),
            suspended: Duration::from_secs(self.suspended_seconds.get_untracked()),
        })
    }

    fn community_sign_in(&self, request: SignInRequest) -> Operation {
        let day = request.day;
        let allow_submission = request.allow_submission;
        let current_day = self.sign_in_day.get_untracked();
        let result = self.sign_in_reply.get_untracked();
        self.sign_in_attempts.update(|count| *count += 1);
        Box::pin(async move {
            nsh_core::element::timer(Duration::from_secs(1)).await;
            assert_eq!(day, current_day);
            match result {
                Ok(result) if result.completion == Completion::Signed && !allow_submission => {
                    Err(Failure::Other("米游社尚未确认签到结果".into()))
                }
                result => result,
            }
        })
    }

    fn game_sign_in(&self, request: GameSignInRequest) -> GameSignInOperation {
        let account_id = request.account.account_id;
        let reply = self.game_sign_in_reply.get_untracked();
        self.game_sign_in_attempts.update(|count| *count += 1);
        Box::pin(async move {
            nsh_core::element::timer(Duration::from_millis(200)).await;
            reply.map(|mut result| {
                if account_id == "10002" {
                    result.reward_name = Some("摩拉".into());
                    result.reward_count = Some(5000);
                    result.month_signed_days = Some(3);
                }
                result
            })
        })
    }

    fn check_authorization(
        &self,
        authorization: Authorization,
        _device_id: String,
    ) -> AccountOperation<bool> {
        let valid = authorization.cookie_header == RENEWED_COOKIE;
        Box::pin(async move { Ok(valid) })
    }

    fn verify_uid(
        &self,
        authorization: Authorization,
        _device_id: String,
    ) -> AccountOperation<String> {
        let lookup = self.uid_lookup.get_untracked();
        Box::pin(async move {
            match lookup {
                1 => Err("未查到该米哈游账号的游戏 UID".into()),
                2 => Ok("987654321".into()),
                _ if authorization.account_id == "10002" => Ok("987654321".into()),
                _ => Ok("123456789".into()),
            }
        })
    }

    fn verify_role(
        &self,
        authorization: Authorization,
        device_id: String,
    ) -> AccountOperation<VerifiedRoleInfo> {
        let operation = self.verify_uid(authorization, device_id);
        Box::pin(async move {
            operation.await.map(|uid| VerifiedRoleInfo {
                uid,
                nickname: Some("望月旅人".into()),
                region_name: Some("天空岛".into()),
                adventure_rank: Some(60),
            })
        })
    }

    fn poll_qr(&self, _qr: QrSession) -> AccountOperation<QrStatus> {
        let status = self.qr_status.get_untracked();
        let account = self.next_account.get_untracked();
        Box::pin(async move {
            match status {
                1 => Ok(QrStatus::Scanned),
                2 | CONFIRMED_WITH_NEW_COOKIE => Ok(QrStatus::Confirmed(Authorization {
                    account_id: format!("1000{account}"),
                    cookie_header: if status == CONFIRMED_WITH_NEW_COOKIE {
                        RENEWED_COOKIE
                    } else {
                        "fixture-original-cookie"
                    }
                    .into(),
                    community_cookie: None,
                })),
                3 => Ok(QrStatus::Expired),
                4 => Ok(QrStatus::Cancelled),
                5 => Err("网络失败：无法连接米哈游服务，请重试".into()),
                6 => Err("扫码服务拒绝请求：设备或网络环境存在风险（-3503）".into()),
                _ => Ok(QrStatus::Waiting),
            }
        })
    }

    fn create_qr(&self, _device_id: String) -> AccountOperation<QrSession> {
        self.qr_status.set(0);
        Box::pin(async move {
            Ok(QrSession {
                url: "https://user.mihoyo.com/fixture".into(),
                ticket: "fixture".into(),
                device: "fixture".into(),
            })
        })
    }

    fn fetch_account_profile(&self, request: GameRecordRequest) -> GameRecordOperation {
        Box::pin(async move {
            Ok(AccountProfileCache {
                uid: request.account.uid,
                nickname: Some("望月旅人".into()),
                region_name: Some("天空岛".into()),
                avatar_url: None,
                adventure_rank: Some(60),
                active_days: Some(820),
                achievement_number: Some(1280),
                avatar_number: Some(68),
                full_fetter_avatar_num: Some(26),
                spiral_abyss: Some("12-3".into()),
                role_combat_round: Some(10),
                updated_at: 1_700_000_000,
            })
        })
    }
}

/// Props of the isolated TSX account fixture host.
#[derive(Clone, PartialEq, Props)]
pub struct FixtureHostProps {
    /// The TSX application shell rendered over the fixture runtime.
    pub children: Prop<Children>,
}

fn fixture_root() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("genshin-go-account-fixture-{}-{seq}", std::process::id());
    if let Some(base) = std::env::var_os("GENSHIN_GO_DATA_DIR") {
        let base = PathBuf::from(base);
        if base.is_absolute() {
            return base.join(name);
        }
    }
    std::env::temp_dir().join(name)
}

/// Isolated fixture host rendering the TSX application shell with mocked account services.
#[component]
pub fn FixtureHost(props: FixtureHostProps) -> impl IntoElement {
    let app_data = match AppDataDir::new(fixture_root()) {
        Ok(app_data) => app_data,
        Err(error) => return view().child(text(format!("无法初始化测试数据目录：{error}"))),
    };
    let db = LocalDb::open(app_data.clone());
    let settings = Settings::open(&app_data.settings_path());
    let environment = Rc::new(AccountEnvironment {
        sign_in_day: signal(1),
        suspended_seconds: signal(0),
        sign_in_reply: signal(Ok(claimed(Completion::AlreadySigned))),
        sign_in_attempts: signal(0),
        game_sign_in_reply: signal(Ok(GameSignInResult {
            completion: Completion::AlreadySigned,
            reward_name: Some("原石".into()),
            reward_count: Some(20),
            month_signed_days: Some(12),
        })),
        game_sign_in_attempts: signal(0),
        uid_lookup: signal(0),
        qr_status: signal(0),
        next_account: signal(1),
    });
    let runtime = WorkbenchRuntime {
        app_data: Ok(app_data),
        local_db: db,
        miyoushe: environment.clone(),
        desktop: None,
        game_proxy: Rc::new(NoopGameProxyPort),
        settings,
    };
    genshin_go_workbench::launcher::install_fixture_runtime(runtime);

    let sign_in_day = environment.sign_in_day;
    let suspended_seconds = environment.suspended_seconds;
    let sign_in_reply = environment.sign_in_reply;
    let sign_in_attempts = environment.sign_in_attempts;
    let game_sign_in_reply = environment.game_sign_in_reply;
    let game_sign_in_attempts = environment.game_sign_in_attempts;
    let uid_lookup = environment.uid_lookup;
    let qr_status = environment.qr_status;
    let next_account = environment.next_account;

    let control = |label: &'static str, action: Rc<dyn Fn()>| {
        view()
            .on_press(move || action())
            .child(text(label))
    };
    let controls = view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .flex_shrink(0.0)
        .child(control("模拟签到跨日", Rc::new(move || sign_in_day.update(|day| *day += 1))))
        .child(control(
            "模拟休眠恢复",
            Rc::new(move || suspended_seconds.update(|seconds| *seconds += 10)),
        ))
        .child(control(
            "模拟当天签到尚未完成",
            Rc::new(move || sign_in_reply.set(Ok(claimed(Completion::Signed)))),
        ))
        .child(control(
            "模拟签到已完成但奖励未确认",
            Rc::new(move || {
                sign_in_reply.set(Ok(SignInResult {
                    completion: Completion::AlreadySigned,
                    reward_claimed: false,
                    reward: None,
                }));
            }),
        ))
        .child(control(
            "模拟签到状态已确认领取",
            Rc::new(move || {
                sign_in_reply.set(Ok(claimed(Completion::AlreadySigned)));
            }),
        ))
        .child(control(
            "模拟签到奖励数量缺失",
            Rc::new(move || {
                sign_in_reply.set(Ok(SignInResult {
                    completion: Completion::AlreadySigned,
                    reward_claimed: true,
                    reward: None,
                }));
            }),
        ))
        .child(control(
            "模拟签到超时",
            Rc::new(move || sign_in_reply.set(Err(Failure::Timeout))),
        ))
        .child(control(
            "模拟签到需要人工验证",
            Rc::new(move || sign_in_reply.set(Err(Failure::Verification))),
        ))
        .child(control(
            "模拟签到授权失效",
            Rc::new(move || sign_in_reply.set(Err(Failure::Authorization))),
        ))
        .child(control(
            "模拟游戏签到已签到",
            Rc::new(move || {
                game_sign_in_reply.set(Ok(GameSignInResult {
                    completion: Completion::AlreadySigned,
                    reward_name: Some("原石".into()),
                    reward_count: Some(20),
                    month_signed_days: Some(12),
                }));
            }),
        ))
        .child(control(
            "模拟游戏签到网络失败",
            Rc::new(move || {
                game_sign_in_reply.set(Err(Failure::Other("无法连接米游社".into())));
            }),
        ))
        .child(control(
            "模拟游戏签到超时",
            Rc::new(move || game_sign_in_reply.set(Err(Failure::Timeout))),
        ))
        .child(control(
            "模拟游戏签到需要安全验证",
            Rc::new(move || game_sign_in_reply.set(Err(Failure::Verification))),
        ))
        .child(control(
            "模拟游戏签到授权失效",
            Rc::new(move || game_sign_in_reply.set(Err(Failure::Authorization))),
        ))
        .child(control(
            "模拟查不到游戏 UID",
            Rc::new(move || uid_lookup.set(1)),
        ))
        .child(control(
            "模拟查到唯一游戏 UID",
            Rc::new(move || uid_lookup.set(0)),
        ))
        .child(control(
            "模拟归属 UID 改变",
            Rc::new(move || uid_lookup.set(2)),
        ))
        .child(control(
            "模拟扫码确认",
            Rc::new(move || qr_status.set(2)),
        ))
        .child(control(
            "模拟扫码确认新凭据",
            Rc::new(move || qr_status.set(CONFIRMED_WITH_NEW_COOKIE)),
        ))
        .child(control("模拟已扫描", Rc::new(move || qr_status.set(1))))
        .child(control("模拟二维码过期", Rc::new(move || qr_status.set(3))))
        .child(control("模拟手机取消", Rc::new(move || qr_status.set(4))))
        .child(control(
            "模拟扫码网络失败",
            Rc::new(move || qr_status.set(5)),
        ))
        .child(control("模拟服务风控", Rc::new(move || qr_status.set(6))))
        .child(control(
            "模拟另一米哈游账号",
            Rc::new(move || next_account.set(2)),
        ))
        .child(text(move || format!("签到请求次数：{}", sign_in_attempts.get())))
        .child(text(move || {
            format!("游戏签到请求次数：{}", game_sign_in_attempts.get())
        }));

    view()
        .flex_1()
        .min_h(px(0.0))
        .gap_2()
        .child(controls)
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .child(props.children),
        )
}
