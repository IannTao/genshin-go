//! `MiYouShe` Genshin game sign-in protocol.
//!
//! The legacy `luna` activity endpoints expose the current month's reward table
//! and today's sign-in state for the verified `cn_gf01` character. This module
//! parses those replies, submits with the same cookie and revision guard as
//! community sign-in, and never downloads reward icons.

use crate::local_db::CommunityGrant;
use crate::model::VerifiedAccount;
use serde_json::{Value, json};
use std::time::Duration;

use super::Transport;
use super::sign_in::{ReplyText, Submission};
use crate::sign_in::{AuthGuard, Completion, Failure};

const HOST: &str = "https://api-takumi.mihoyo.com";
const ACT_ID: &str = "e202311201442471";
const REGION: &str = "cn_gf01";
const GAME_SIGN_SALT: &str = "G1ktdwFL4IyGkHuuWSmz0wUe9Db9scyK";
const APP_VERSION: &str = "2.106.2";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REPLY_BYTES: usize = 256 * 1024;
const USER_AGENT: &str = "Mozilla/5.0 (Linux; Android 12; Unspecified Device) \
AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/103.0.5060.129 \
Mobile Safari/537.36 miHoYoBBS/2.106.2";
const REPLY_TEXT: ReplyText = ReplyText {
    too_large: "游戏签到响应过大",
    malformed: "米游社游戏签到响应格式异常",
};

/// Request passed across the game sign-in port with loaded credentials and revision guard.
pub struct GameSignInRequest {
    /// Verified account whose game character is being checked or signed in.
    pub account: VerifiedAccount,
    /// Decrypted web credentials and device identifier loaded from local storage.
    pub grant: CommunityGrant,
    /// Expected Beijing calendar day as days since the Unix epoch.
    pub day: u64,
    /// Revision check run before HTTP submission.
    pub auth_guard: AuthGuard,
}

impl std::fmt::Debug for GameSignInRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameSignInRequest")
            .field("account", &self.account)
            .field("grant", &self.grant)
            .field("day", &self.day)
            .field("auth_guard", &"[guard]")
            .finish()
    }
}

/// Describes the confirmed game sign-in and the day's reward.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameSignInResult {
    /// Indicates how the day's game sign-in completed.
    pub completion: Completion,
    /// Contains the reward name parsed from the activity definition.
    pub reward_name: Option<String>,
    /// Contains the reward amount parsed from the activity definition.
    pub reward_count: Option<u64>,
    /// Contains the number of days already signed in the current month.
    pub month_signed_days: Option<u32>,
}

/// Represents a game sign-in check at the application boundary.
pub type Operation = crate::sign_in::Operation<GameSignInResult>;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Reward {
    name: String,
    count: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SignState {
    total_sign_day: u64,
    is_sign: bool,
}

fn invalid_reply() -> Failure {
    Failure::Other(REPLY_TEXT.malformed.into())
}

fn rejected(code: i64) -> Failure {
    Failure::Other(format!("米游社拒绝游戏签到请求（服务代码 {code}）"))
}

fn rewards(reply: &Value) -> Result<Vec<Reward>, Failure> {
    let code = super::sign_in::reply_code(reply, REPLY_TEXT)?;
    if code != 0 {
        return Err(rejected(code));
    }
    let awards = reply["data"]["awards"]
        .as_array()
        .ok_or_else(invalid_reply)?;
    Ok(awards
        .iter()
        .filter_map(|award| {
            Some(Reward {
                name: award["name"].as_str()?.to_owned(),
                count: award["cnt"].as_u64()?,
            })
        })
        .collect())
}

fn sign_state(reply: &Value) -> Result<SignState, Failure> {
    let code = super::sign_in::reply_code(reply, REPLY_TEXT)?;
    if code != 0 {
        return Err(rejected(code));
    }
    let total_sign_day = reply["data"]["total_sign_day"]
        .as_u64()
        .ok_or_else(invalid_reply)?;
    let is_sign = reply["data"]["is_sign"]
        .as_bool()
        .ok_or_else(invalid_reply)?;
    Ok(SignState {
        total_sign_day,
        is_sign,
    })
}

fn reward_at(rewards: &[Reward], index: u64) -> Option<&Reward> {
    rewards.get(usize::try_from(index).ok()?)
}

fn signed_reward(rewards: &[Reward], total_sign_day: u64) -> Option<&Reward> {
    reward_at(rewards, total_sign_day.checked_sub(1)?)
}

fn pending_reward(rewards: &[Reward], total_sign_day: u64) -> Option<&Reward> {
    reward_at(rewards, total_sign_day)
}

fn result(
    completion: Completion,
    reward: Option<&Reward>,
    month_signed_days: Option<u64>,
) -> GameSignInResult {
    GameSignInResult {
        completion,
        reward_name: reward.map(|reward| reward.name.clone()),
        reward_count: reward.map(|reward| reward.count),
        month_signed_days: month_signed_days.and_then(|days| u32::try_from(days).ok()),
    }
}

fn sign_body(uid: &str) -> Result<String, Failure> {
    serde_json::to_string(&json!({
        "act_id": ACT_ID,
        "region": REGION,
        "uid": uid,
    }))
    .map_err(|_| invalid_reply())
}

fn game_headers<'a>(ds: &'a str, device_id: &'a str) -> [(&'a str, &'a str); 12] {
    [
        ("accept", "application/json, text/plain, */*"),
        ("origin", "https://act.mihoyo.com"),
        ("referer", "https://act.mihoyo.com/"),
        ("user-agent", USER_AGENT),
        ("accept-language", "zh-CN,en-US;q=0.8"),
        ("DS", ds),
        ("X-Requested-With", "com.mihoyo.hyperion"),
        ("x-rpc-channel", "miyousheluodi"),
        ("x-rpc-app_version", APP_VERSION),
        ("x-rpc-client_type", "5"),
        ("x-rpc-signgame", "hk4e"),
        ("x-rpc-device_id", device_id),
    ]
}

fn request_ds() -> Result<(u64, String), Failure> {
    let timestamp = super::unix_seconds().ok_or_else(|| Failure::Other("系统时间异常".into()))?;
    let ds = super::ds1(GAME_SIGN_SALT, timestamp)
        .map_err(|failure| super::sign_in::remote_failure(&failure, REPLY_TEXT))?;
    Ok((timestamp, ds))
}

async fn fetch_rewards(
    transport: &dyn Transport,
    cookie: &str,
    device_id: &str,
) -> Result<Vec<Reward>, Failure> {
    let (_, ds) = request_ds()?;
    let url = format!("{HOST}/event/luna/home?act_id={ACT_ID}&lang=zh-cn");
    let reply = transport
        .send(super::Request {
            method: super::Method::Get,
            url: &url,
            headers: &game_headers(&ds, device_id),
            body: None,
            cookie: Some(cookie),
            timeout: REQUEST_TIMEOUT,
            limit: MAX_REPLY_BYTES,
        })
        .await
        .map_err(|failure| super::sign_in::remote_failure(&failure, REPLY_TEXT))?;
    rewards(&reply)
}

async fn fetch_state(
    transport: &dyn Transport,
    uid: &str,
    cookie: &str,
    device_id: &str,
) -> Result<SignState, Failure> {
    let (_, ds) = request_ds()?;
    let url =
        format!("{HOST}/event/luna/info?act_id={ACT_ID}&region={REGION}&uid={uid}&lang=zh-cn");
    let reply = transport
        .send(super::Request {
            method: super::Method::Get,
            url: &url,
            headers: &game_headers(&ds, device_id),
            body: None,
            cookie: Some(cookie),
            timeout: REQUEST_TIMEOUT,
            limit: MAX_REPLY_BYTES,
        })
        .await
        .map_err(|failure| super::sign_in::remote_failure(&failure, REPLY_TEXT))?;
    sign_state(&reply)
}

/// Checks and, when today is not signed, submits today's game sign-in.
pub async fn sign_in(
    transport: &dyn Transport,
    request: GameSignInRequest,
) -> Result<GameSignInResult, Failure> {
    let GameSignInRequest {
        account,
        grant,
        day,
        auth_guard,
    } = request;
    let rewards = fetch_rewards(transport, &grant.web_cookie, &grant.device_id).await?;
    let state = fetch_state(transport, &account.uid, &grant.web_cookie, &grant.device_id).await?;
    if state.is_sign {
        return Ok(result(
            Completion::AlreadySigned,
            signed_reward(&rewards, state.total_sign_day),
            Some(state.total_sign_day),
        ));
    }
    let completion = submit(
        transport,
        &account.uid,
        day,
        &grant.web_cookie,
        &grant.device_id,
        &auth_guard,
    )
    .await?;
    let (reward, month_signed_days) =
        match fetch_state(transport, &account.uid, &grant.web_cookie, &grant.device_id).await {
            Ok(after) if after.is_sign => (
                signed_reward(&rewards, after.total_sign_day),
                Some(after.total_sign_day),
            ),
            _ => (pending_reward(&rewards, state.total_sign_day), None),
        };
    Ok(result(completion, reward, month_signed_days))
}

async fn submit(
    transport: &dyn Transport,
    uid: &str,
    day: u64,
    cookie: &str,
    device_id: &str,
    auth_guard: &AuthGuard,
) -> Result<Completion, Failure> {
    if !auth_guard
        .is_current_async()
        .await
        .map_err(Failure::Other)?
    {
        return Err(Failure::authorization());
    }
    let (timestamp, ds) = request_ds()?;
    if super::beijing_day(timestamp) != day {
        return Err(Failure::Other("签到日期已变更".into()));
    }
    let body = sign_body(uid)?;
    let url = format!("{HOST}/event/luna/sign");
    let mut headers = game_headers(&ds, device_id).to_vec();
    headers.push(("content-type", "application/json; charset=UTF-8"));
    let reply = transport
        .send(super::Request {
            method: super::Method::Post,
            url: &url,
            headers: &headers,
            body: Some(&body),
            cookie: Some(cookie),
            timeout: REQUEST_TIMEOUT,
            limit: MAX_REPLY_BYTES,
        })
        .await
        .map_err(|failure| super::sign_in::remote_failure(&failure, REPLY_TEXT))?;
    match super::sign_in::submission(&reply, Some(-5003), REPLY_TEXT)? {
        Submission::Signed => Ok(Completion::Signed),
        Submission::AlreadySigned => Ok(Completion::AlreadySigned),
        Submission::Rejected(code) => Err(rejected(code)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::miyoushe::test_transport::MemoryTransport;
    use crate::miyoushe::{Method, beijing_day, unix_seconds};

    fn reward(name: &str, count: u64) -> Reward {
        Reward {
            name: name.into(),
            count,
        }
    }

    fn request(uid: &str, current: bool) -> GameSignInRequest {
        GameSignInRequest {
            account: VerifiedAccount {
                account_id: "10001".into(),
                uid: uid.into(),
                revision: "revision-1".into(),
            },
            grant: CommunityGrant {
                web_cookie: "account_id=1; cookie_token=web".into(),
                community_cookie: None,
                device_id: "device-1".into(),
            },
            day: beijing_day(unix_seconds().unwrap_or_default()),
            auth_guard: AuthGuard::new(move || Ok(current)),
        }
    }

    #[test]
    fn parses_reward_table_without_icons() {
        let reply = json!({
            "retcode": 0,
            "data": {"awards": [
                {"icon": "https://example.invalid/a.png", "name": "原石", "cnt": 20},
                {"name": "摩拉", "cnt": 5000}
            ]}
        });
        assert_eq!(
            rewards(&reply),
            Ok(vec![reward("原石", 20), reward("摩拉", 5000)])
        );
        assert_eq!(
            rewards(&json!({"retcode": 0, "data": {}})),
            Err(invalid_reply())
        );
    }

    #[test]
    fn parses_signed_and_unsigned_state() {
        assert_eq!(
            sign_state(&json!({"retcode":0,"data":{"total_sign_day":12,"is_sign":true}})),
            Ok(SignState {
                total_sign_day: 12,
                is_sign: true
            })
        );
        assert_eq!(
            sign_state(&json!({"retcode":0,"data":{"total_sign_day":0,"is_sign":false}})),
            Ok(SignState {
                total_sign_day: 0,
                is_sign: false
            })
        );
        assert_eq!(
            sign_state(&json!({"retcode":0,"data":{"total_sign_day":1}})),
            Err(invalid_reply())
        );
    }

    #[test]
    fn picks_the_signed_or_next_reward_by_month_total() {
        let rewards = [reward("原石", 20), reward("摩拉", 5000), reward("经验", 2)];
        assert_eq!(signed_reward(&rewards, 2), Some(&rewards[1]));
        assert_eq!(pending_reward(&rewards, 2), Some(&rewards[2]));
        assert_eq!(signed_reward(&rewards, 0), None);
        assert_eq!(pending_reward(&rewards, 3), None);
    }

    #[test]
    fn classifies_success_already_signed_verification_and_authorization() {
        let text = REPLY_TEXT;
        assert_eq!(
            super::super::sign_in::submission(&json!({"retcode":0}), Some(-5003), text),
            Ok(Submission::Signed)
        );
        assert_eq!(
            super::super::sign_in::submission(
                &json!({"retcode":-5003,"message":"今天已经签到过了"}),
                Some(-5003),
                text
            ),
            Ok(Submission::AlreadySigned)
        );
        assert_eq!(
            super::super::sign_in::submission(&json!({"retcode":-5003}), Some(-5003), text),
            Ok(Submission::AlreadySigned)
        );
        assert!(matches!(
            super::super::sign_in::submission(&json!({"retcode":-100}), Some(-5003), text),
            Err(Failure::Authorization(_))
        ));
        assert!(matches!(
            super::super::sign_in::submission(&json!({"retcode":1034}), Some(-5003), text),
            Err(Failure::Verification(_))
        ));
        assert!(matches!(
            super::super::sign_in::submission(
                &json!({"retcode":-1,"message":"活动未开始"}),
                Some(-5003),
                text
            ),
            Ok(Submission::Rejected(-1))
        ));
    }

    #[test]
    fn treats_risk_markers_and_captcha_prompts_as_verification() {
        let text = REPLY_TEXT;
        for reply in [
            json!({"retcode":0,"data":{"risk_code":1034}}),
            json!({"retcode":0,"data":{"is_risk":true}}),
            json!({"retcode":0,"data":{"captcha":"请完成验证码"}}),
        ] {
            assert!(matches!(
                super::super::sign_in::submission(&reply, Some(-5003), text),
                Err(Failure::Verification(_))
            ));
        }
        assert_eq!(
            super::super::sign_in::submission(
                &json!({"retcode":0,"data":{"risk_code":0}}),
                Some(-5003),
                text
            ),
            Ok(Submission::Signed)
        );
    }

    #[test]
    fn serializes_the_sign_body_for_the_verified_uid() {
        let Ok(body) = sign_body("123456789") else {
            panic!("body serialization failed");
        };
        let value: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        assert_eq!(value["act_id"], ACT_ID);
        assert_eq!(value["region"], REGION);
        assert_eq!(value["uid"], "123456789");
    }

    #[tokio::test]
    async fn completes_the_multi_step_sign_in_with_the_day_reward() {
        let transport = MemoryTransport::new(vec![
            Ok(
                json!({"retcode":0,"data":{"awards":[{"name":"原石","cnt":20},{"name":"摩拉","cnt":5000}]}}),
            ),
            Ok(json!({"retcode":0,"data":{"total_sign_day":0,"is_sign":false}})),
            Ok(json!({"retcode":0,"message":"OK"})),
            Ok(json!({"retcode":0,"data":{"total_sign_day":1,"is_sign":true}})),
        ]);
        let result = sign_in(&transport, request("123456789", true)).await;

        assert_eq!(
            result,
            Ok(GameSignInResult {
                completion: Completion::Signed,
                reward_name: Some("原石".into()),
                reward_count: Some(20),
                month_signed_days: Some(1),
            })
        );
        let sent = transport.requests();
        assert_eq!(sent.len(), 4);
        assert_eq!(sent[2].method, Method::Post);
        assert!(sent[2].url.ends_with("/event/luna/sign"));
        assert!(
            sent[2]
                .body
                .as_deref()
                .is_some_and(|body| body.contains("123456789"))
        );
    }

    #[tokio::test]
    async fn reports_a_day_that_was_already_signed_without_submitting() {
        let transport = MemoryTransport::new(vec![
            Ok(json!({"retcode":0,"data":{"awards":[{"name":"原石","cnt":20}]}})),
            Ok(json!({"retcode":0,"data":{"total_sign_day":1,"is_sign":true}})),
        ]);
        let result = sign_in(&transport, request("123456789", true)).await;

        assert_eq!(
            result,
            Ok(GameSignInResult {
                completion: Completion::AlreadySigned,
                reward_name: Some("原石".into()),
                reward_count: Some(20),
                month_signed_days: Some(1),
            })
        );
        assert_eq!(transport.requests().len(), 2);
    }

    #[tokio::test]
    async fn stops_at_the_first_risk_control_marker() {
        let transport =
            MemoryTransport::new(vec![Ok(json!({"retcode":0,"data":{"risk_code":1034}}))]);
        let result = sign_in(&transport, request("123456789", true)).await;

        assert!(matches!(result, Err(Failure::Verification(_))));
        assert_eq!(transport.requests().len(), 1);
    }

    #[tokio::test]
    async fn falls_back_to_authorization_renewal_when_the_submission_is_rejected() {
        let transport = MemoryTransport::new(vec![
            Ok(json!({"retcode":0,"data":{"awards":[{"name":"原石","cnt":20}]}})),
            Ok(json!({"retcode":0,"data":{"total_sign_day":0,"is_sign":false}})),
            Ok(json!({"retcode":-100,"message":"请先登录"})),
        ]);
        let result = sign_in(&transport, request("123456789", true)).await;

        assert!(matches!(result, Err(Failure::Authorization(_))));
        assert_eq!(transport.requests().len(), 3);
    }

    #[tokio::test]
    async fn treats_the_legacy_already_signed_code_as_completion() {
        let transport = MemoryTransport::new(vec![
            Ok(json!({"retcode":0,"data":{"awards":[{"name":"原石","cnt":20}]}})),
            Ok(json!({"retcode":0,"data":{"total_sign_day":0,"is_sign":false}})),
            Ok(json!({"retcode":-5003,"message":"今天已经签到过了"})),
            Ok(json!({"retcode":0,"data":{"total_sign_day":1,"is_sign":true}})),
        ]);
        let result = sign_in(&transport, request("123456789", true)).await;

        assert_eq!(
            result,
            Ok(GameSignInResult {
                completion: Completion::AlreadySigned,
                reward_name: Some("原石".into()),
                reward_count: Some(20),
                month_signed_days: Some(1),
            })
        );
    }
}
