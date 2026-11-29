use crate::{
    community_sign_in::{AuthGuard, Clock, Completion, Failure, SignInRequest, SignInResult},
    local_db::CommunityGrant,
    miyoushe::{self, APP_ID, SIGN_IN_SALT},
};
use reqwest::header;
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Win32::System::WindowsProgramming::{
    QueryInterruptTimePrecise, QueryUnbiasedInterruptTimePrecise,
};

const HOST: &str = "https://bbs-api.miyoushe.com";
const SIGN_BODY: &str = r#"{"gids":2}"#;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REPLY_BYTES: usize = 64 * 1024;
const SIGN_MISSION_ID: u64 = 58;
const SIGN_MISSION_KEY: &str = "continuous_sign";

fn unix_seconds() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|elapsed| elapsed.as_secs())
}

fn service_day(seconds: u64) -> u64 {
    (seconds + 8 * 3600) / 86_400
}

#[expect(
    unsafe_code,
    reason = "Windows clock queries take no arguments and return counts by value"
)]
pub(crate) fn clock() -> Option<Clock> {
    let day = service_day(unix_seconds()?);
    // These clocks share the same epoch and tick size. Only the first includes sleep.
    let ticks =
        unsafe { QueryInterruptTimePrecise().saturating_sub(QueryUnbiasedInterruptTimePrecise()) };
    Some(Clock {
        day,
        suspended: Duration::from_nanos(ticks.saturating_mul(100)),
    })
}

fn invalid_reply() -> Failure {
    Failure::Other("米游社签到响应格式异常".into())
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
        miyoushe::Failure::TooLarge => Failure::Other("签到响应过大".into()),
        miyoushe::Failure::Format | miyoushe::Failure::MissingCode => invalid_reply(),
        miyoushe::Failure::Client | miyoushe::Failure::Signing => {
            Failure::Other("无法连接米游社".into())
        }
    }
}

fn reply_code(reply: &Value) -> Result<i64, Failure> {
    match miyoushe::classify(reply).map_err(|failure| remote_failure(&failure))? {
        miyoushe::Outcome::Success => Ok(0),
        miyoushe::Outcome::Rejected(code) => Ok(code),
    }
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
    let code = reply_code(reply)?;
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

async fn fetch_mission_state(
    client: &miyoushe::Client,
    web_cookie: &str,
) -> Result<MissionState, Failure> {
    let reply = client
        .send_json(
            client
                .get(&format!(
                    "{HOST}/apihub/wapi/getUserMissionsState?point_sn=myb"
                ))
                .header(header::ORIGIN, "https://webstatic.mihoyo.com")
                .header(header::REFERER, "https://webstatic.mihoyo.com/"),
            Some(web_cookie),
            MAX_REPLY_BYTES,
        )
        .await
        .map_err(|failure| remote_failure(&failure))?;
    mission_state(&reply)
}

async fn fetch_reward_points(client: &miyoushe::Client) -> Option<u64> {
    let reply = client
        .send_json(
            client.get(&format!("{HOST}/apihub/wapi/getMissions?point_sn=myb")),
            None,
            MAX_REPLY_BYTES,
        )
        .await
        .ok()?;
    if reply_code(&reply).ok()? != 0 {
        return None;
    }
    let mission = reply["data"]["missions"]
        .as_array()?
        .iter()
        .find(|mission| {
            mission["id"].as_u64() == Some(SIGN_MISSION_ID)
                && mission["mission_key"].as_str() == Some(SIGN_MISSION_KEY)
        })?;
    mission["points"].as_u64()
}

fn completion(reply: &Value) -> Result<Completion, Failure> {
    let code = reply_code(reply)?;
    if code == 0 {
        return Ok(Completion::Signed);
    }
    if reply["message"].as_str().is_some_and(|message| {
        ["已签到", "已经签到", "请勿重复签到"]
            .iter()
            .any(|phrase| message.contains(phrase))
    }) {
        return Ok(Completion::AlreadySigned);
    }
    Err(rejected(code))
}

pub(crate) async fn sign_in(request: SignInRequest) -> Result<SignInResult, Failure> {
    let SignInRequest {
        grant,
        day,
        allow_submission,
        auth_guard,
        ..
    } = request;
    let client = miyoushe::Client::new(REQUEST_TIMEOUT)
        .map_err(|_| Failure::Other("无法初始化米游社签到".into()))?;
    let state = fetch_mission_state(&client, &grant.web_cookie).await?;
    let (completion, claimed) = if state.signed {
        (Completion::AlreadySigned, state.claimed)
    } else if allow_submission {
        let completion = submit(&client, day, &grant, &auth_guard).await?;
        // The submit result confirms sign-in. The task state confirms award delivery.
        let claimed = fetch_mission_state(&client, &grant.web_cookie)
            .await
            .is_ok_and(|state| state.claimed);
        (completion, claimed)
    } else {
        return Err(Failure::Other("米游社尚未确认签到结果".into()));
    };
    let reward_points = if claimed {
        fetch_reward_points(&client).await
    } else {
        None
    };
    Ok(SignInResult {
        completion,
        reward_claimed: claimed,
        reward_points,
    })
}

async fn submit(
    client: &miyoushe::Client,
    day: u64,
    grant: &CommunityGrant,
    auth_guard: &AuthGuard,
) -> Result<Completion, Failure> {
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
    let timestamp = unix_seconds().ok_or_else(|| Failure::Other("系统时间异常".into()))?;
    if service_day(timestamp) != day {
        return Err(Failure::Other("签到日期已变更".into()));
    }
    let ds = miyoushe::ds2(SIGN_IN_SALT, timestamp, SIGN_BODY, "")
        .map_err(|failure| remote_failure(&failure))?;
    let result = client
        .send_json(
            client
                .post(&format!("{HOST}/apihub/app/api/signIn"))
                .header(header::CONTENT_TYPE, "application/json; charset=UTF-8")
                .header(header::REFERER, "https://app.mihoyo.com")
                .header(header::USER_AGENT, "okhttp/4.9.3")
                .header("x-rpc-client_type", "2")
                .header("x-rpc-app_version", "2.106.2")
                .header("x-rpc-channel", "miyousheluodi")
                .header("x-rpc-verify_key", APP_ID)
                .header("x-rpc-device_id", &grant.device_id)
                .header("DS", ds)
                .body(SIGN_BODY),
            Some(cookie),
            MAX_REPLY_BYTES,
        )
        .await
        .map_err(|failure| remote_failure(&failure))?;
    completion(&result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn beijing_day_changes_at_1600_utc() {
        assert_eq!(service_day(57_599), 0);
        assert_eq!(service_day(57_600), 1);
        assert_eq!(service_day(143_999), 1);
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
    fn maps_shared_failures_to_sign_in_messages() {
        assert!(matches!(
            remote_failure(&miyoushe::Failure::Http(408)),
            Failure::Timeout
        ));
        assert!(matches!(
            remote_failure(&miyoushe::Failure::Http(500)),
            Failure::Other(message) if message == "米游社请求失败（HTTP 500）"
        ));
        assert!(matches!(
            remote_failure(&miyoushe::Failure::Network),
            Failure::Other(message) if message == "无法连接米游社"
        ));
        assert!(matches!(
            remote_failure(&miyoushe::Failure::Verification(1034)),
            Failure::Verification
        ));
        assert!(matches!(
            remote_failure(&miyoushe::Failure::Authorization),
            Failure::Authorization
        ));
    }

    #[test]
    fn reports_only_explicit_completions_and_blocks_on_authorization_or_verification() {
        assert!(matches!(
            completion(&json!({"retcode":0})),
            Ok(Completion::Signed)
        ));
        assert!(matches!(
            completion(&json!({"retcode":-1,"message":"今日已签到"})),
            Ok(Completion::AlreadySigned)
        ));
        assert!(matches!(
            completion(&json!({"retcode":-100})),
            Err(Failure::Authorization)
        ));
        assert!(matches!(
            completion(&json!({"retcode":1034})),
            Err(Failure::Verification)
        ));
        assert!(matches!(
            completion(&json!({"retcode":-10001})),
            Err(Failure::Other(_))
        ));
    }
}
