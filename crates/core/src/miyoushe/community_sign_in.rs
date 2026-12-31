//! Community sign-in protocol for the locally authorized account.
//!
//! 奖励与日期来源（核实方式：公开接口实测响应、[T13 验证记录] 与 UIGF 协议定义）：
//! - 奖励数量来自公开任务接口 `GET /apihub/wapi/getMissions?point_sn=myb` 的任务
//!   `58`（`continuous_sign`，「打卡」）字段 `points`，单位是 `point_sn=myb`
//!   对应的米游币；接口不返回独立的奖励名称。
//! - 领取确认来自 `GET /apihub/wapi/getUserMissionsState?point_sn=myb` 同一任务的
//!   `is_get_award=true`；只有该字段为真才显示「已领取」，`happened_times>0`
//!   只表示当天已签到，奖励仍需等待服务端确认。
//! - 任务状态响应不包含任务日期。日历日期取本机北京日（UTC+08:00）并冻结在单次
//!   签到请求内，返回时若已跨日则丢弃结果；「今日」徽标与状态行使用同一个日号。
//! - 社区签到不支持补签：漏签日期无法事后补领，因此未观测或未确认的日期一律显示
//!   明确状态（`未知` / `不可用`），不以任务定义的数量回填，也不显示 0。
//!
//! 所有社区签到请求都经由共享 [`RecordClient`] 发送：统一指纹请求头、实例级
//! `device_fp` 缓存、DS2 签名由共享客户端维护，本模块只保留路径、盐、正文与解析。
//!
//! [T13 验证记录]: ../../../../docs/validation/t13.md

use crate::local_db::CommunityGrant;
use crate::model::VerifiedAccount;
use serde_json::Value;

use super::record_client::{CommunityRequest, RecordClient, RecordFailure};
use super::sign_in::{
    ReplyText, Submission, detail_from_reply, reply_code_with_secrets, submission_with_secrets,
};
use super::{BINDING_SALT, SIGN_IN_SALT, Transport};
use crate::sign_in::{AuthGuard, Completion, Failure, FailureDetail};

const STATE_PATH: &str = "/apihub/wapi/getUserMissionsState";
const REWARD_PATH: &str = "/apihub/wapi/getMissions";
const SIGN_PATH: &str = "/apihub/app/api/signIn";
const POINT_QUERY: &str = "point_sn=myb";
const SIGN_BODY: &str = r#"{"gids":2}"#;
const SIGN_MISSION_ID: u64 = 58;
const SIGN_MISSION_KEY: &str = "continuous_sign";
/// The `point_sn=myb` currency that the community sign-in mission awards.
const REWARD_NAME: &str = "米游币";
/// Community sign-in reports a duplicate daily check-in with this business code.
const ALREADY_SIGNED_CODE: i64 = 1008;
const REPLY_TEXT: ReplyText = ReplyText {
    too_large: "签到响应过大",
    malformed: "米游社签到响应格式异常",
};

/// Request passed across the sign-in port with loaded credentials and revision guard.
pub struct SignInRequest {
    /// Verified account whose daily sign-in is being checked or submitted.
    pub account: VerifiedAccount,
    /// Decrypted credentials and device identifier loaded from local storage.
    pub grant: CommunityGrant,
    /// Expected Beijing calendar day as days since the Unix epoch.
    pub day: u64,
    /// Whether submitting sign-in is permitted when today is not yet signed.
    pub allow_submission: bool,
    /// Revision check run before HTTP submission.
    pub auth_guard: AuthGuard,
}

impl std::fmt::Debug for SignInRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignInRequest")
            .field("account", &self.account)
            .field("grant", &self.grant)
            .field("day", &self.day)
            .field("allow_submission", &self.allow_submission)
            .field("auth_guard", &"[guard]")
            .finish()
    }
}

/// Describes the reward associated with one community sign-in day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reward {
    /// Contains the point currency name reported by the mission definition.
    pub name: String,
    /// Contains the confirmed point amount from the mission definition.
    pub count: u64,
}

impl Reward {
    /// Returns the amount followed by the currency name, for example `30 米游币`.
    #[must_use]
    pub fn label(&self) -> String {
        format!("{} {}", self.count, self.name)
    }
}

/// Describes the confirmed sign-in and its reward status for the checked day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignInResult {
    /// Indicates how sign-in completed.
    pub completion: Completion,
    /// Indicates whether the service confirmed that the award was received.
    pub reward_claimed: bool,
    /// Contains the reward when both the task state and definition are available.
    pub reward: Option<Reward>,
}

/// Represents a community sign-in check at the application boundary.
pub type Operation = crate::sign_in::Operation<SignInResult>;

fn invalid_reply() -> Failure {
    Failure::Other(REPLY_TEXT.malformed.into())
}

fn grant_secrets(grant: &CommunityGrant) -> Vec<&str> {
    let mut secrets = vec![grant.web_cookie.as_str(), grant.device_id.as_str()];
    if let Some(cookie) = grant.community_cookie.as_deref() {
        secrets.push(cookie);
    }
    secrets
}

fn rejected(reply: &Value, code: i64, secrets: &[&str]) -> Failure {
    let detail = detail_from_reply(reply, Some(code), secrets);
    Failure::Other(format!("米游社拒绝签到请求（{}）", detail.summary()))
}

fn log_failure(stage: &str, failure: Failure) -> Failure {
    match &failure {
        Failure::Timeout => log::warn!("社区签到失败（{stage}）：网络超时"),
        Failure::Authorization(detail) | Failure::Verification(detail) => {
            log::warn!("社区签到失败（{stage}）：{}", detail.summary());
        }
        Failure::Other(message) => log::warn!("社区签到失败（{stage}）：{message}"),
    }
    failure
}

fn record_failure(failure: &RecordFailure, text: ReplyText) -> Failure {
    match failure {
        RecordFailure::Timeout => Failure::Timeout,
        RecordFailure::Authorization => Failure::Authorization(FailureDetail {
            occurred_at: super::unix_seconds(),
            ..FailureDetail::default()
        }),
        RecordFailure::Verification(code) => Failure::Verification(FailureDetail {
            retcode: Some(*code),
            occurred_at: super::unix_seconds(),
            ..FailureDetail::default()
        }),
        RecordFailure::Rejected(code) => Failure::Other(format!(
            "米游社拒绝签到请求（{}）",
            FailureDetail {
                retcode: Some(*code),
                occurred_at: super::unix_seconds(),
                ..FailureDetail::default()
            }
            .summary()
        )),
        RecordFailure::Network => Failure::Other("无法连接米游社".into()),
        RecordFailure::Http(status) if super::is_timeout_status(*status) => Failure::Timeout,
        RecordFailure::Http(status) => Failure::Other(format!("米游社请求失败（HTTP {status}）")),
        RecordFailure::TooLarge => Failure::Other(text.too_large.into()),
        RecordFailure::Format => Failure::Other(text.malformed.into()),
        RecordFailure::Clock => Failure::Other("系统时间异常".into()),
    }
}

#[derive(Debug, Default)]
struct MissionState {
    signed: bool,
    claimed: bool,
}

fn mission_state(reply: &Value, secrets: &[&str]) -> Result<MissionState, Failure> {
    let code = reply_code_with_secrets(reply, REPLY_TEXT, secrets)?;
    if code != 0 {
        return Err(rejected(reply, code, secrets));
    }
    let states = reply["data"]["states"]
        .as_array()
        .ok_or_else(invalid_reply)?;
    let Some(mission) = states.iter().find(|mission| {
        mission["mission_id"].as_u64() == Some(SIGN_MISSION_ID)
            || mission["mission_key"].as_str() == Some(SIGN_MISSION_KEY)
    }) else {
        return Ok(MissionState::default());
    };
    let claimed = mission["is_get_award"].as_bool() == Some(true);
    let signed = claimed
        || mission["happened_times"]
            .as_u64()
            .is_some_and(|count| count > 0);
    Ok(MissionState { signed, claimed })
}

async fn fetch_mission_state(
    client: &RecordClient,
    transport: &dyn Transport,
    web_cookie: &str,
    device_id: &str,
    secrets: &[&str],
) -> Result<MissionState, Failure> {
    let reply = client
        .fetch_community(
            transport,
            CommunityRequest {
                method: super::Method::Get,
                path: STATE_PATH,
                query: POINT_QUERY,
                salt: BINDING_SALT,
                body: None,
                cookie: Some(web_cookie),
                device_id,
                app_json: false,
            },
        )
        .await
        .map_err(|failure| log_failure("查询任务状态", record_failure(&failure, REPLY_TEXT)))?;
    mission_state(&reply, secrets).map_err(|failure| log_failure("解析任务状态", failure))
}

/// Reads the reward from the public task definition.
///
/// The signed-in state response has no reward amount or task date. The public
/// definition's `points` is only used after [`mission_state`] confirms
/// `is_get_award=true`; a missing mission or `points` field stays unknown.
fn mission_reward(reply: &Value) -> Result<Option<Reward>, Failure> {
    let code = reply_code_with_secrets(reply, REPLY_TEXT, &[])?;
    if code != 0 {
        return Err(rejected(reply, code, &[]));
    }
    let Some(mission) = reply["data"]["missions"].as_array().and_then(|missions| {
        missions.iter().find(|mission| {
            mission["id"].as_u64() == Some(SIGN_MISSION_ID)
                && mission["mission_key"].as_str() == Some(SIGN_MISSION_KEY)
        })
    }) else {
        return Ok(None);
    };
    Ok(mission["points"].as_u64().map(|count| Reward {
        name: REWARD_NAME.into(),
        count,
    }))
}

async fn fetch_reward(
    client: &RecordClient,
    transport: &dyn Transport,
    device_id: &str,
) -> Option<Reward> {
    let reply = client
        .fetch_community(
            transport,
            CommunityRequest {
                method: super::Method::Get,
                path: REWARD_PATH,
                query: POINT_QUERY,
                salt: BINDING_SALT,
                body: None,
                cookie: None,
                device_id,
                app_json: false,
            },
        )
        .await
        .ok()?;
    mission_reward(&reply).ok().flatten()
}

/// Checks and, when permitted, submits today's community sign-in.
pub async fn sign_in(
    client: &RecordClient,
    transport: &dyn Transport,
    request: SignInRequest,
) -> Result<SignInResult, Failure> {
    let SignInRequest {
        grant,
        day,
        allow_submission,
        auth_guard,
        ..
    } = request;
    let secrets = grant_secrets(&grant);
    let state = fetch_mission_state(
        client,
        transport,
        &grant.web_cookie,
        &grant.device_id,
        &secrets,
    )
    .await?;
    let (completion, claimed) = if state.signed {
        (Completion::AlreadySigned, state.claimed)
    } else if allow_submission {
        let completion = submit(client, transport, day, &grant, &auth_guard).await?;
        // The submit result confirms sign-in. The task state confirms award delivery.
        let claimed = fetch_mission_state(
            client,
            transport,
            &grant.web_cookie,
            &grant.device_id,
            &secrets,
        )
        .await
        .is_ok_and(|state| state.claimed);
        (completion, claimed)
    } else {
        return Err(Failure::Other("米游社尚未确认签到结果".into()));
    };
    let reward = if claimed {
        fetch_reward(client, transport, &grant.device_id).await
    } else {
        None
    };
    Ok(SignInResult {
        completion,
        reward_claimed: claimed,
        reward,
    })
}

async fn submit(
    client: &RecordClient,
    transport: &dyn Transport,
    day: u64,
    grant: &CommunityGrant,
    auth_guard: &AuthGuard,
) -> Result<Completion, Failure> {
    let cookie = grant
        .community_cookie
        .as_deref()
        .ok_or_else(Failure::authorization)?;
    if !auth_guard
        .is_current_async()
        .await
        .map_err(Failure::Other)?
    {
        return Err(Failure::authorization());
    }
    let timestamp = super::unix_seconds().ok_or_else(|| Failure::Other("系统时间异常".into()))?;
    if super::beijing_day(timestamp) != day {
        return Err(Failure::Other("签到日期已变更".into()));
    }
    let reply = client
        .fetch_community(
            transport,
            CommunityRequest {
                method: super::Method::Post,
                path: SIGN_PATH,
                query: "",
                salt: SIGN_IN_SALT,
                body: Some(SIGN_BODY),
                cookie: Some(cookie),
                device_id: &grant.device_id,
                app_json: true,
            },
        )
        .await
        .map_err(|failure| log_failure("提交签到", record_failure(&failure, REPLY_TEXT)))?;
    let secrets = grant_secrets(grant);
    match submission_with_secrets(&reply, Some(ALREADY_SIGNED_CODE), REPLY_TEXT, &secrets)
        .map_err(|failure| log_failure("解析签到结果", failure))?
    {
        Submission::Signed => Ok(Completion::Signed),
        Submission::AlreadySigned => Ok(Completion::AlreadySigned),
        Submission::Rejected(code) => {
            let failure = rejected(&reply, code, &secrets);
            Err(log_failure("提交签到被拒绝", failure))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::miyoushe::Method;
    use crate::miyoushe::test_transport::MemoryTransport;
    use serde_json::json;

    const WEB_COOKIE: &str = "account_id=1; cookie_token=web-secret";
    const COMMUNITY_COOKIE: &str = "stuid=1; stoken=community-secret";

    fn fp_reply(device_fp: &str) -> Value {
        json!({
            "retcode": 0,
            "message": "OK",
            "data": {"code": 200, "device_fp": device_fp, "msg": "ok"}
        })
    }

    fn grant(day_cookie: Option<&str>) -> CommunityGrant {
        CommunityGrant {
            web_cookie: WEB_COOKIE.into(),
            community_cookie: day_cookie.map(str::to_owned),
            device_id: "device-shared".into(),
        }
    }

    fn request(allow_submission: bool, current: bool) -> SignInRequest {
        SignInRequest {
            account: VerifiedAccount {
                account_id: "10001".into(),
                uid: "123456789".into(),
                revision: "revision-1".into(),
            },
            grant: grant(Some(COMMUNITY_COOKIE)),
            day: super::super::beijing_day(super::super::unix_seconds().unwrap_or_default()),
            allow_submission,
            auth_guard: AuthGuard::new(move || Ok(current)),
        }
    }

    #[test]
    fn beijing_day_changes_at_1600_utc() {
        assert_eq!(super::super::beijing_day(57_599), 0);
        assert_eq!(super::super::beijing_day(57_600), 1);
        assert_eq!(super::super::beijing_day(143_999), 1);
    }

    #[test]
    fn only_the_community_sign_in_mission_marks_the_day_complete() {
        let reading = json!({"mission_id": 59, "is_get_award": true, "happened_times": 3});
        assert!(matches!(
            mission_state(&json!({"retcode":0,"data":{"states":[reading]}}), &[]),
            Ok(MissionState {
                signed: false,
                claimed: false
            })
        ));
        let sign_in = json!({"mission_key":"continuous_sign","happened_times":1});
        assert!(matches!(
            mission_state(&json!({"retcode":0,"data":{"states":[sign_in]}}), &[]),
            Ok(MissionState {
                signed: true,
                claimed: false
            })
        ));
        let claimed = json!({"mission_id":58,"is_get_award":true,"happened_times":1});
        assert!(matches!(
            mission_state(&json!({"retcode":0,"data":{"states":[claimed]}}), &[]),
            Ok(MissionState {
                signed: true,
                claimed: true
            })
        ));
        assert!(mission_state(&json!({"retcode":0,"data":null}), &[]).is_err());
    }

    #[test]
    fn reads_the_reward_from_the_public_sign_in_mission_definition() {
        let reply = json!({
            "retcode": 0,
            "message": "OK",
            "data": {
                "missions": [
                    {"id": 59, "mission_key": "view_post_0", "points": 20},
                    {
                        "id": 58,
                        "name": "打卡",
                        "threshold": 1,
                        "limit": 1,
                        "points": 30,
                        "is_auto_send_award": true,
                        "mission_key": "continuous_sign"
                    }
                ],
                "more_missions": []
            }
        });
        assert_eq!(
            mission_reward(&reply),
            Ok(Some(Reward {
                name: "米游币".into(),
                count: 30
            }))
        );
    }

    #[test]
    fn leaves_the_reward_unknown_when_the_mission_or_points_are_missing() {
        assert_eq!(
            mission_reward(&json!({"retcode": 0, "data": {"missions": []}})),
            Ok(None)
        );
        assert_eq!(
            mission_reward(&json!({
                "retcode": 0,
                "data": {"missions": [{"id": 58, "mission_key": "continuous_sign"}]}
            })),
            Ok(None)
        );
        assert_eq!(
            mission_reward(&json!({
                "retcode": 0,
                "data": {"missions": [{"id": 58, "mission_key": "view_post_0", "points": 30}]}
            })),
            Ok(None)
        );
        assert!(mission_reward(&json!({"retcode": -1, "data": {}})).is_err());
    }

    #[test]
    fn maps_shared_failures_to_sign_in_messages() {
        assert!(matches!(
            super::super::sign_in::remote_failure(&super::super::Failure::Http(408), REPLY_TEXT),
            Failure::Timeout
        ));
        assert!(matches!(
            super::super::sign_in::remote_failure(&super::super::Failure::Http(500), REPLY_TEXT),
            Failure::Other(message) if message == "米游社请求失败（HTTP 500）"
        ));
        assert!(matches!(
            super::super::sign_in::remote_failure(&super::super::Failure::Network, REPLY_TEXT),
            Failure::Other(message) if message == "无法连接米游社"
        ));
        assert!(matches!(
            super::super::sign_in::remote_failure(
                &super::super::Failure::Verification(1034),
                REPLY_TEXT
            ),
            Failure::Verification(FailureDetail {
                retcode: Some(1034),
                ..
            })
        ));
        assert!(matches!(
            super::super::sign_in::remote_failure(
                &super::super::Failure::Authorization,
                REPLY_TEXT
            ),
            Failure::Authorization(FailureDetail { retcode: None, .. })
        ));
    }

    #[test]
    fn maps_record_client_failures_for_community_requests() {
        assert_eq!(
            record_failure(&RecordFailure::Timeout, REPLY_TEXT),
            Failure::Timeout
        );
        assert_eq!(
            record_failure(&RecordFailure::Http(504), REPLY_TEXT),
            Failure::Timeout
        );
        assert_eq!(
            record_failure(&RecordFailure::Http(500), REPLY_TEXT),
            Failure::Other("米游社请求失败（HTTP 500）".into())
        );
        assert_eq!(
            record_failure(&RecordFailure::Network, REPLY_TEXT),
            Failure::Other("无法连接米游社".into())
        );
        assert_eq!(
            record_failure(&RecordFailure::TooLarge, REPLY_TEXT),
            Failure::Other("签到响应过大".into())
        );
        assert_eq!(
            record_failure(&RecordFailure::Format, REPLY_TEXT),
            Failure::Other("米游社签到响应格式异常".into())
        );
        assert!(matches!(
            record_failure(&RecordFailure::Authorization, REPLY_TEXT),
            Failure::Authorization(_)
        ));
    }

    #[test]
    fn reports_only_explicit_completions_and_blocks_on_authorization_or_verification() {
        assert!(matches!(
            super::super::sign_in::submission(&json!({"retcode":0}), None, REPLY_TEXT),
            Ok(Submission::Signed)
        ));
        assert!(matches!(
            super::super::sign_in::submission(
                &json!({"retcode":-1,"message":"今日已签到"}),
                None,
                REPLY_TEXT
            ),
            Ok(Submission::AlreadySigned)
        ));
        assert!(matches!(
            super::super::sign_in::submission(
                &json!({"retcode":1008,"message":"打卡失败或重复打卡"}),
                Some(1008),
                REPLY_TEXT
            ),
            Ok(Submission::AlreadySigned)
        ));
        assert!(matches!(
            super::super::sign_in::submission(
                &json!({"retcode":-5003,"message":"今天已经签到过了"}),
                Some(1008),
                REPLY_TEXT
            ),
            Ok(Submission::AlreadySigned)
        ));
        assert!(matches!(
            super::super::sign_in::submission(&json!({"retcode":-100}), None, REPLY_TEXT),
            Err(Failure::Authorization(_))
        ));
        assert!(matches!(
            super::super::sign_in::submission(&json!({"retcode":-464}), None, REPLY_TEXT),
            Err(Failure::Authorization(FailureDetail {
                retcode: Some(-464),
                ..
            }))
        ));
        assert!(matches!(
            super::super::sign_in::submission(&json!({"retcode":1034}), None, REPLY_TEXT),
            Err(Failure::Verification(FailureDetail {
                retcode: Some(1034),
                ..
            }))
        ));
        assert!(matches!(
            super::super::sign_in::submission(&json!({"retcode":-10001}), None, REPLY_TEXT),
            Ok(Submission::Rejected(-10001))
        ));
    }

    #[test]
    fn classifies_the_community_error_code_matrix() {
        for (reply, expected_code) in [
            (json!({"retcode": 5003, "message": "请完成验证码"}), 5003),
            (json!({"retcode": 1034, "message": "需要验证码"}), 1034),
            (
                json!({"retcode": 10035, "message": "请完成安全验证"}),
                10035,
            ),
            (json!({"retcode": 10041, "message": "账号存在风控"}), 10041),
            (json!({"retcode": 0, "data": {"risk_code": 1034}}), 1034),
            (
                json!({"retcode": 0, "data": {"gt_result": {"captcha": "captcha"}}}),
                1034,
            ),
            (json!({"retcode": -1, "message": "请完成验证后重试"}), -1),
        ] {
            let Some(failure) = mission_state(&reply, &[]).err() else {
                panic!("expected verification failure for {reply}");
            };
            assert!(
                matches!(
                    failure,
                    Failure::Verification(FailureDetail {
                        retcode: Some(code),
                        ..
                    }) if code == expected_code
                ),
                "expected verification {expected_code} for {reply}: {failure:?}"
            );
        }
        for code in [-100, 10001, -464] {
            let Some(failure) =
                mission_state(&json!({"retcode": code, "message": "请先登录"}), &[]).err()
            else {
                panic!("expected authorization failure for {code}");
            };
            assert!(
                matches!(
                    failure,
                    Failure::Authorization(FailureDetail {
                        retcode: Some(actual),
                        ..
                    }) if actual == code
                ),
                "expected authorization {code}: {failure:?}"
            );
        }
        let Some(rejected) =
            mission_state(&json!({"retcode": -1, "message": "活动未开始"}), &[]).err()
        else {
            panic!("expected rejection");
        };
        let Failure::Other(message) = rejected else {
            panic!("expected rejection: {rejected:?}");
        };
        assert!(message.contains("服务代码 -1"), "{message}");
        assert!(message.contains("活动未开始"), "{message}");
    }

    #[tokio::test]
    async fn submits_official_community_sign_in_and_reads_the_confirmed_reward() {
        let transport = MemoryTransport::new(vec![
            Ok(fp_reply("fpshared1234")),
            Ok(json!({"retcode":0,"data":{"states":[{"mission_id":58,"happened_times":0}]}})),
            Ok(json!({"retcode":0,"message":"OK"})),
            Ok(json!({"retcode":0,"data":{"states":[{"mission_id":58,"is_get_award":true}]}})),
            Ok(
                json!({"retcode":0,"data":{"missions":[{"id":58,"mission_key":"continuous_sign","points":30}]}}),
            ),
        ]);
        let client = RecordClient::new();
        let result = sign_in(&client, &transport, request(true, true)).await;

        assert_eq!(
            result,
            Ok(SignInResult {
                completion: Completion::Signed,
                reward_claimed: true,
                reward: Some(Reward {
                    name: "米游币".into(),
                    count: 30
                }),
            })
        );
        let sent = transport.requests();
        assert_eq!(sent.len(), 5);
        assert!(sent[0].url.ends_with("/device-fp/api/getFp"));
        assert_eq!(sent[2].method, Method::Post);
        assert!(sent[2].url.ends_with("/apihub/app/api/signIn"));
        assert_eq!(sent[2].body.as_deref(), Some(SIGN_BODY));
    }

    #[tokio::test]
    async fn redacts_cookie_and_fingerprint_values_from_failure_details() {
        let transport = MemoryTransport::new(vec![
            Ok(fp_reply("fpshared1234")),
            Ok(json!({
                "retcode": 5003,
                "message": "请求失败 cookie_token=web-secret device_fp=fpshared1234 device-shared",
                "data": null
            })),
        ]);
        let client = RecordClient::new();
        let Err(failure) = sign_in(&client, &transport, request(true, true)).await else {
            panic!("expected verification failure");
        };
        let Failure::Verification(detail) = failure else {
            panic!("expected verification failure");
        };
        assert_eq!(detail.retcode, Some(5003));
        let summary = detail.summary();
        for secret in [
            "web-secret",
            "fpshared1234",
            "device-shared",
            "community-secret",
        ] {
            assert!(!summary.contains(secret), "leaked {secret}: {summary}");
        }
        assert!(summary.contains("服务代码 5003"), "{summary}");
    }

    #[tokio::test]
    async fn reports_an_already_signed_day_without_submitting() {
        let transport = MemoryTransport::new(vec![
            Ok(fp_reply("fpshared1234")),
            Ok(
                json!({"retcode":0,"data":{"states":[{"mission_id":58,"happened_times":1,"is_get_award":false}]}}),
            ),
        ]);
        let client = RecordClient::new();
        let result = sign_in(&client, &transport, request(true, true)).await;

        assert_eq!(
            result,
            Ok(SignInResult {
                completion: Completion::AlreadySigned,
                reward_claimed: false,
                reward: None,
            })
        );
        assert_eq!(transport.requests().len(), 2);
    }

    #[tokio::test]
    async fn treats_duplicate_community_check_in_code_as_already_signed() {
        let transport = MemoryTransport::new(vec![
            Ok(fp_reply("fpshared1234")),
            Ok(json!({"retcode":0,"data":{"states":[{"mission_id":58,"happened_times":0}]}})),
            Ok(json!({"retcode":1008,"message":"打卡失败或重复打卡"})),
            Ok(
                json!({"retcode":0,"data":{"states":[{"mission_id":58,"happened_times":1,"is_get_award":false}]}}),
            ),
        ]);
        let client = RecordClient::new();
        let result = sign_in(&client, &transport, request(true, true)).await;

        assert_eq!(
            result,
            Ok(SignInResult {
                completion: Completion::AlreadySigned,
                reward_claimed: false,
                reward: None,
            })
        );
        assert_eq!(transport.requests().len(), 4);
    }

    #[tokio::test]
    async fn stops_at_the_first_risk_control_marker() {
        let transport = MemoryTransport::new(vec![
            Ok(fp_reply("fpshared1234")),
            Ok(json!({"retcode":0,"data":{"risk_code":1034}})),
        ]);
        let client = RecordClient::new();
        let result = sign_in(&client, &transport, request(true, true)).await;

        assert!(matches!(
            result,
            Err(Failure::Verification(FailureDetail {
                retcode: Some(1034),
                ..
            }))
        ));
        assert_eq!(transport.requests().len(), 2);
    }

    #[tokio::test]
    async fn falls_back_to_authorization_renewal_when_the_submission_is_rejected() {
        let transport = MemoryTransport::new(vec![
            Ok(fp_reply("fpshared1234")),
            Ok(json!({"retcode":0,"data":{"states":[{"mission_id":58,"happened_times":0}]}})),
            Ok(json!({"retcode":-100,"message":"请先登录"})),
        ]);
        let client = RecordClient::new();
        let result = sign_in(&client, &transport, request(true, true)).await;

        assert!(matches!(
            result,
            Err(Failure::Authorization(FailureDetail {
                retcode: Some(-100),
                ..
            }))
        ));
        assert_eq!(transport.requests().len(), 3);
    }

    #[tokio::test]
    async fn refuses_to_submit_when_the_local_revision_is_stale() {
        let transport = MemoryTransport::new(vec![
            Ok(fp_reply("fpshared1234")),
            Ok(json!({"retcode":0,"data":{"states":[{"mission_id":58,"happened_times":0}]}})),
        ]);
        let client = RecordClient::new();
        let result = sign_in(&client, &transport, request(true, false)).await;

        assert!(matches!(result, Err(Failure::Authorization(_))));
        assert_eq!(transport.requests().len(), 2);
    }
}
