//! `MiYouShe` Genshin game sign-in protocol.
//!
//! The legacy `luna` activity endpoints expose the current month's reward table
//! and today's sign-in state for the verified `cn_gf01` character. This module
//! parses those replies, submits with the same cookie and revision guard as
//! community sign-in, and never downloads reward icons.
use crate::{
    community_sign_in::{AuthGuard, Completion, Failure},
    game_sign_in::{GameSignInRequest, GameSignInResult},
    miyoushe,
};
use reqwest::header;
use serde_json::{Value, json};
use std::time::Duration;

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
    Failure::Other("米游社游戏签到响应格式异常".into())
}

fn remote_failure(failure: &miyoushe::Failure) -> Failure {
    match failure {
        miyoushe::Failure::Timeout => Failure::Timeout,
        miyoushe::Failure::Authorization | miyoushe::Failure::Cookie => Failure::Authorization,
        miyoushe::Failure::Verification(_) => Failure::Verification,
        miyoushe::Failure::Network => Failure::Other("无法连接米游社".into()),
        miyoushe::Failure::Http(status) if miyoushe::is_timeout_status(*status) => Failure::Timeout,
        miyoushe::Failure::Http(status) => {
            Failure::Other(format!("米游社请求失败（HTTP {status}）"))
        }
        miyoushe::Failure::TooLarge => Failure::Other("游戏签到响应过大".into()),
        miyoushe::Failure::Format | miyoushe::Failure::MissingCode => invalid_reply(),
        miyoushe::Failure::Client | miyoushe::Failure::Signing => {
            Failure::Other("无法连接米游社".into())
        }
    }
}

fn has_risk_marker(reply: &Value) -> bool {
    let data = &reply["data"];
    let marked = |value: &Value| {
        value.as_i64().is_some_and(|code| code != 0)
            || value
                .as_str()
                .is_some_and(|text| !text.is_empty() && text != "0")
            || value.as_bool() == Some(true)
    };
    marked(&data["risk_code"])
        || marked(&reply["risk_code"])
        || marked(&data["is_risk"])
        || marked(&data["captcha"])
        || marked(&reply["captcha"])
}

fn reply_code(reply: &Value) -> Result<i64, Failure> {
    if has_risk_marker(reply) {
        return Err(Failure::Verification);
    }
    match miyoushe::classify(reply).map_err(|failure| remote_failure(&failure))? {
        miyoushe::Outcome::Success => Ok(0),
        miyoushe::Outcome::Rejected(code) => Ok(code),
    }
}

fn rejected(code: i64) -> Failure {
    Failure::Other(format!("米游社拒绝游戏签到请求（服务代码 {code}）"))
}

fn rewards(reply: &Value) -> Result<Vec<Reward>, Failure> {
    let code = reply_code(reply)?;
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
    let code = reply_code(reply)?;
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

fn sign_completion(reply: &Value) -> Result<Completion, Failure> {
    let code = reply_code(reply)?;
    if code == 0 {
        return Ok(Completion::Signed);
    }
    if code == -5003
        || reply["message"].as_str().is_some_and(|message| {
            ["已签到", "已经签到", "请勿重复签到"]
                .iter()
                .any(|phrase| message.contains(phrase))
        })
    {
        return Ok(Completion::AlreadySigned);
    }
    Err(rejected(code))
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

fn game_headers(
    request: reqwest::RequestBuilder,
    ds: &str,
    device_id: &str,
) -> reqwest::RequestBuilder {
    request
        .header(header::ACCEPT, "application/json, text/plain, */*")
        .header(header::ORIGIN, "https://act.mihoyo.com")
        .header(header::REFERER, "https://act.mihoyo.com/")
        .header(header::USER_AGENT, USER_AGENT)
        .header(header::ACCEPT_LANGUAGE, "zh-CN,en-US;q=0.8")
        .header("DS", ds)
        .header("X-Requested-With", "com.mihoyo.hyperion")
        .header("x-rpc-channel", "miyousheluodi")
        .header("x-rpc-app_version", APP_VERSION)
        .header("x-rpc-client_type", "5")
        .header("x-rpc-signgame", "hk4e")
        .header("x-rpc-device_id", device_id)
}

fn request_ds() -> Result<(u64, String), Failure> {
    let timestamp =
        miyoushe::unix_seconds().ok_or_else(|| Failure::Other("系统时间异常".into()))?;
    let ds =
        miyoushe::ds1(GAME_SIGN_SALT, timestamp).map_err(|failure| remote_failure(&failure))?;
    Ok((timestamp, ds))
}

async fn fetch_rewards(
    client: &miyoushe::Client,
    cookie: &str,
    device_id: &str,
) -> Result<Vec<Reward>, Failure> {
    let (_, ds) = request_ds()?;
    let reply = client
        .send_json(
            game_headers(
                client.get(&format!(
                    "{HOST}/event/luna/home?act_id={ACT_ID}&lang=zh-cn"
                )),
                &ds,
                device_id,
            ),
            Some(cookie),
            MAX_REPLY_BYTES,
        )
        .await
        .map_err(|failure| remote_failure(&failure))?;
    rewards(&reply)
}

async fn fetch_state(
    client: &miyoushe::Client,
    uid: &str,
    cookie: &str,
    device_id: &str,
) -> Result<SignState, Failure> {
    let (_, ds) = request_ds()?;
    let reply = client
        .send_json(
            game_headers(
                client.get(&format!(
                    "{HOST}/event/luna/info?act_id={ACT_ID}&region={REGION}&uid={uid}&lang=zh-cn"
                )),
                &ds,
                device_id,
            ),
            Some(cookie),
            MAX_REPLY_BYTES,
        )
        .await
        .map_err(|failure| remote_failure(&failure))?;
    sign_state(&reply)
}

pub(crate) async fn sign_in(request: GameSignInRequest) -> Result<GameSignInResult, Failure> {
    let GameSignInRequest {
        account,
        grant,
        day,
        auth_guard,
    } = request;
    let client = miyoushe::Client::new(REQUEST_TIMEOUT)
        .map_err(|_| Failure::Other("无法初始化米游社游戏签到".into()))?;
    let rewards = fetch_rewards(&client, &grant.web_cookie, &grant.device_id).await?;
    let state = fetch_state(&client, &account.uid, &grant.web_cookie, &grant.device_id).await?;
    if state.is_sign {
        return Ok(result(
            Completion::AlreadySigned,
            signed_reward(&rewards, state.total_sign_day),
            Some(state.total_sign_day),
        ));
    }
    let completion = submit(
        &client,
        &account.uid,
        day,
        &grant.web_cookie,
        &grant.device_id,
        &auth_guard,
    )
    .await?;
    let (reward, month_signed_days) =
        match fetch_state(&client, &account.uid, &grant.web_cookie, &grant.device_id).await {
            Ok(after) if after.is_sign => (
                signed_reward(&rewards, after.total_sign_day),
                Some(after.total_sign_day),
            ),
            _ => (pending_reward(&rewards, state.total_sign_day), None),
        };
    Ok(result(completion, reward, month_signed_days))
}

async fn submit(
    client: &miyoushe::Client,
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
        return Err(Failure::Authorization);
    }
    let (timestamp, ds) = request_ds()?;
    if miyoushe::beijing_day(timestamp) != day {
        return Err(Failure::Other("签到日期已变更".into()));
    }
    let body = sign_body(uid)?;
    let reply = client
        .send_json(
            game_headers(
                client
                    .post(&format!("{HOST}/event/luna/sign"))
                    .header(header::CONTENT_TYPE, "application/json; charset=UTF-8")
                    .body(body),
                &ds,
                device_id,
            ),
            Some(cookie),
            MAX_REPLY_BYTES,
        )
        .await
        .map_err(|failure| remote_failure(&failure))?;
    sign_completion(&reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reward(name: &str, count: u64) -> Reward {
        Reward {
            name: name.into(),
            count,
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
        assert_eq!(
            sign_completion(&json!({"retcode":0})),
            Ok(Completion::Signed)
        );
        assert_eq!(
            sign_completion(&json!({"retcode":-5003,"message":"今天已经签到过了"})),
            Ok(Completion::AlreadySigned)
        );
        assert_eq!(
            sign_completion(&json!({"retcode":-5003})),
            Ok(Completion::AlreadySigned)
        );
        assert_eq!(
            sign_completion(&json!({"retcode":-100})),
            Err(Failure::Authorization)
        );
        assert_eq!(
            sign_completion(&json!({"retcode":1034})),
            Err(Failure::Verification)
        );
        assert!(matches!(
            sign_completion(&json!({"retcode":-1,"message":"活动未开始"})),
            Err(Failure::Other(_))
        ));
    }

    #[test]
    fn treats_risk_markers_and_captcha_prompts_as_verification() {
        assert_eq!(
            sign_completion(&json!({"retcode":0,"data":{"risk_code":1034}})),
            Err(Failure::Verification)
        );
        assert_eq!(
            sign_completion(&json!({"retcode":0,"data":{"is_risk":true}})),
            Err(Failure::Verification)
        );
        assert_eq!(
            sign_completion(&json!({"retcode":0,"data":{"captcha":"请完成验证码"}})),
            Err(Failure::Verification)
        );
        assert_eq!(
            sign_completion(&json!({"retcode":0,"data":{"risk_code":0}})),
            Ok(Completion::Signed)
        );
    }

    #[test]
    fn maps_shared_failures_and_beijing_day() {
        assert!(matches!(
            remote_failure(&miyoushe::Failure::Http(504)),
            Failure::Timeout
        ));
        assert!(matches!(
            remote_failure(&miyoushe::Failure::Network),
            Failure::Other(message) if message == "无法连接米游社"
        ));
        assert!(matches!(
            remote_failure(&miyoushe::Failure::Verification(1034)),
            Failure::Verification
        ));
        assert_eq!(miyoushe::beijing_day(57_599), 0);
        assert_eq!(miyoushe::beijing_day(57_600), 1);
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
}
