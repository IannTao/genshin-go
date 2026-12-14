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
//! [T13 验证记录]: ../../../../docs/validation/t13.md

use crate::local_db::CommunityGrant;
use crate::model::VerifiedAccount;
use serde_json::Value;
use std::time::Duration;

use super::sign_in::{AuthGuard, ReplyText, Submission};
use super::{APP_ID, SIGN_IN_SALT, Transport};

pub use super::sign_in::{Completion, Failure};

const HOST: &str = "https://bbs-api.miyoushe.com";
const SIGN_BODY: &str = r#"{"gids":2}"#;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REPLY_BYTES: usize = 64 * 1024;
const SIGN_MISSION_ID: u64 = 58;
const SIGN_MISSION_KEY: &str = "continuous_sign";
/// The `point_sn=myb` currency that the community sign-in mission awards.
const REWARD_NAME: &str = "米游币";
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
    pub completion: super::sign_in::Completion,
    /// Indicates whether the service confirmed that the award was received.
    pub reward_claimed: bool,
    /// Contains the reward when both the task state and definition are available.
    pub reward: Option<Reward>,
}

/// Represents a community sign-in check at the application boundary.
pub type Operation = super::sign_in::Operation<SignInResult>;

fn invalid_reply() -> Failure {
    Failure::Other(REPLY_TEXT.malformed.into())
}

fn rejected(code: i64) -> Failure {
    Failure::Other(format!("米游社拒绝签到请求（服务代码 {code}）"))
}

#[derive(Default)]
struct MissionState {
    signed: bool,
    claimed: bool,
}

fn mission_state(reply: &Value) -> Result<MissionState, Failure> {
    let code = super::sign_in::reply_code(reply, REPLY_TEXT)?;
    if code != 0 {
        return Err(rejected(code));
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

const STATE_HEADERS: &[(&str, &str)] = &[
    ("origin", "https://webstatic.mihoyo.com"),
    ("referer", "https://webstatic.mihoyo.com/"),
];

async fn fetch_mission_state(
    transport: &dyn Transport,
    web_cookie: &str,
) -> Result<MissionState, Failure> {
    let url = format!("{HOST}/apihub/wapi/getUserMissionsState?point_sn=myb");
    let reply = transport
        .send(super::Request {
            method: super::Method::Get,
            url: &url,
            headers: STATE_HEADERS,
            body: None,
            cookie: Some(web_cookie),
            timeout: REQUEST_TIMEOUT,
            limit: MAX_REPLY_BYTES,
        })
        .await
        .map_err(|failure| super::sign_in::remote_failure(&failure, REPLY_TEXT))?;
    mission_state(&reply)
}

/// Reads the reward from the public task definition.
///
/// The signed-in state response has no reward amount or task date. The public
/// definition's `points` is only used after [`mission_state`] confirms
/// `is_get_award=true`; a missing mission or `points` field stays unknown.
fn mission_reward(reply: &Value) -> Result<Option<Reward>, Failure> {
    let code = super::sign_in::reply_code(reply, REPLY_TEXT)?;
    if code != 0 {
        return Err(rejected(code));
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

async fn fetch_reward(transport: &dyn Transport) -> Option<Reward> {
    let url = format!("{HOST}/apihub/wapi/getMissions?point_sn=myb");
    let reply = transport
        .send(super::Request {
            method: super::Method::Get,
            url: &url,
            headers: &[],
            body: None,
            cookie: None,
            timeout: REQUEST_TIMEOUT,
            limit: MAX_REPLY_BYTES,
        })
        .await
        .ok()?;
    mission_reward(&reply).ok().flatten()
}

/// Checks and, when permitted, submits today's community sign-in.
pub async fn sign_in(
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
    let state = fetch_mission_state(transport, &grant.web_cookie).await?;
    let (completion, claimed) = if state.signed {
        (super::sign_in::Completion::AlreadySigned, state.claimed)
    } else if allow_submission {
        let completion = submit(transport, day, &grant, &auth_guard).await?;
        // The submit result confirms sign-in. The task state confirms award delivery.
        let claimed = fetch_mission_state(transport, &grant.web_cookie)
            .await
            .is_ok_and(|state| state.claimed);
        (completion, claimed)
    } else {
        return Err(Failure::Other("米游社尚未确认签到结果".into()));
    };
    let reward = if claimed {
        fetch_reward(transport).await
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
    transport: &dyn Transport,
    day: u64,
    grant: &CommunityGrant,
    auth_guard: &AuthGuard,
) -> Result<super::sign_in::Completion, Failure> {
    let cookie = grant
        .community_cookie
        .as_deref()
        .ok_or(Failure::Authorization)?;
    if !auth_guard
        .is_current_async()
        .await
        .map_err(Failure::Other)?
    {
        return Err(Failure::Authorization);
    }
    let timestamp = super::unix_seconds().ok_or_else(|| Failure::Other("系统时间异常".into()))?;
    if super::beijing_day(timestamp) != day {
        return Err(Failure::Other("签到日期已变更".into()));
    }
    let ds = super::ds2(SIGN_IN_SALT, timestamp, SIGN_BODY, "")
        .map_err(|failure| super::sign_in::remote_failure(&failure, REPLY_TEXT))?;
    let url = format!("{HOST}/apihub/app/api/signIn");
    let headers = [
        ("content-type", "application/json; charset=UTF-8"),
        ("referer", "https://app.mihoyo.com"),
        ("user-agent", "okhttp/4.9.3"),
        ("x-rpc-client_type", "2"),
        ("x-rpc-app_version", "2.106.2"),
        ("x-rpc-channel", "miyousheluodi"),
        ("x-rpc-verify_key", APP_ID),
        ("x-rpc-device_id", grant.device_id.as_str()),
        ("DS", ds.as_str()),
    ];
    let reply = transport
        .send(super::Request {
            method: super::Method::Post,
            url: &url,
            headers: &headers,
            body: Some(SIGN_BODY),
            cookie: Some(cookie),
            timeout: REQUEST_TIMEOUT,
            limit: MAX_REPLY_BYTES,
        })
        .await
        .map_err(|failure| super::sign_in::remote_failure(&failure, REPLY_TEXT))?;
    match super::sign_in::submission(&reply, None, REPLY_TEXT)? {
        Submission::Signed => Ok(super::sign_in::Completion::Signed),
        Submission::AlreadySigned => Ok(super::sign_in::Completion::AlreadySigned),
        Submission::Rejected(code) => Err(rejected(code)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::miyoushe::Method;
    use crate::miyoushe::test_transport::MemoryTransport;
    use serde_json::json;

    fn grant(day_cookie: Option<&str>) -> CommunityGrant {
        CommunityGrant {
            web_cookie: "account_id=1; cookie_token=web".into(),
            community_cookie: day_cookie.map(str::to_owned),
            device_id: "device-1".into(),
        }
    }

    fn request(allow_submission: bool, current: bool) -> SignInRequest {
        SignInRequest {
            account: VerifiedAccount {
                account_id: "10001".into(),
                uid: "123456789".into(),
                revision: "revision-1".into(),
            },
            grant: grant(Some("stuid=1; stoken=community")),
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
            mission_state(&json!({"retcode":0,"data":{"states":[reading]}})),
            Ok(MissionState {
                signed: false,
                claimed: false
            })
        ));
        let sign_in = json!({"mission_key":"continuous_sign","happened_times":1});
        assert!(matches!(
            mission_state(&json!({"retcode":0,"data":{"states":[sign_in]}})),
            Ok(MissionState {
                signed: true,
                claimed: false
            })
        ));
        let claimed = json!({"mission_id":58,"is_get_award":true,"happened_times":1});
        assert!(matches!(
            mission_state(&json!({"retcode":0,"data":{"states":[claimed]}})),
            Ok(MissionState {
                signed: true,
                claimed: true
            })
        ));
        assert!(mission_state(&json!({"retcode":0,"data":null})).is_err());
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
            Failure::Verification
        ));
        assert!(matches!(
            super::super::sign_in::remote_failure(
                &super::super::Failure::Authorization,
                REPLY_TEXT
            ),
            Failure::Authorization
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
            super::super::sign_in::submission(&json!({"retcode":-100}), None, REPLY_TEXT),
            Err(Failure::Authorization)
        ));
        assert!(matches!(
            super::super::sign_in::submission(&json!({"retcode":1034}), None, REPLY_TEXT),
            Err(Failure::Verification)
        ));
        assert!(matches!(
            super::super::sign_in::submission(&json!({"retcode":-10001}), None, REPLY_TEXT),
            Ok(Submission::Rejected(-10001))
        ));
    }

    #[tokio::test]
    async fn submits_official_community_sign_in_and_reads_the_confirmed_reward() {
        let transport = MemoryTransport::new(vec![
            Ok(json!({"retcode":0,"data":{"states":[{"mission_id":58,"happened_times":0}]}})),
            Ok(json!({"retcode":0,"message":"OK"})),
            Ok(json!({"retcode":0,"data":{"states":[{"mission_id":58,"is_get_award":true}]}})),
            Ok(
                json!({"retcode":0,"data":{"missions":[{"id":58,"mission_key":"continuous_sign","points":30}]}}),
            ),
        ]);
        let result = sign_in(&transport, request(true, true)).await;

        assert_eq!(
            result,
            Ok(SignInResult {
                completion: super::super::sign_in::Completion::Signed,
                reward_claimed: true,
                reward: Some(Reward {
                    name: "米游币".into(),
                    count: 30
                }),
            })
        );
        let sent = transport.requests();
        assert_eq!(sent.len(), 4);
        assert_eq!(sent[1].method, Method::Post);
        assert!(sent[1].url.ends_with("/apihub/app/api/signIn"));
        assert_eq!(sent[1].body.as_deref(), Some(SIGN_BODY));
    }

    #[tokio::test]
    async fn reports_an_already_signed_day_without_submitting() {
        let transport = MemoryTransport::new(vec![Ok(
            json!({"retcode":0,"data":{"states":[{"mission_id":58,"happened_times":1,"is_get_award":false}]}}),
        )]);
        let result = sign_in(&transport, request(true, true)).await;

        assert_eq!(
            result,
            Ok(SignInResult {
                completion: super::super::sign_in::Completion::AlreadySigned,
                reward_claimed: false,
                reward: None,
            })
        );
        assert_eq!(transport.requests().len(), 1);
    }

    #[tokio::test]
    async fn stops_at_the_first_risk_control_marker() {
        let transport =
            MemoryTransport::new(vec![Ok(json!({"retcode":0,"data":{"risk_code":1034}}))]);
        let result = sign_in(&transport, request(true, true)).await;

        assert_eq!(result, Err(Failure::Verification));
        assert_eq!(transport.requests().len(), 1);
    }

    #[tokio::test]
    async fn falls_back_to_authorization_renewal_when_the_submission_is_rejected() {
        let transport = MemoryTransport::new(vec![
            Ok(json!({"retcode":0,"data":{"states":[{"mission_id":58,"happened_times":0}]}})),
            Ok(json!({"retcode":-100,"message":"请先登录"})),
        ]);
        let result = sign_in(&transport, request(true, true)).await;

        assert_eq!(result, Err(Failure::Authorization));
        assert_eq!(transport.requests().len(), 2);
    }

    #[tokio::test]
    async fn refuses_to_submit_when_the_local_revision_is_stale() {
        let transport = MemoryTransport::new(vec![Ok(
            json!({"retcode":0,"data":{"states":[{"mission_id":58,"happened_times":0}]}}),
        )]);
        let result = sign_in(&transport, request(true, false)).await;

        assert_eq!(result, Err(Failure::Authorization));
        assert_eq!(transport.requests().len(), 1);
    }
}
