//! `MiYouShe` Genshin real-time daily note protocol.
//!
//! Fetches resin, daily commissions, expeditions, realm currency, weekly boss
//! discounts, the parametric transformer cooldown, and optional version
//! activity progress using the shared `MiYouShe` transport, DS2 signing, and
//! risk-classification rules.

use super::Transport;
use super::record_client::{RecordClient, RecordCopy, RecordFailure, RecordRequest};
use crate::local_db::CommunityGrant;
use crate::model::{
    DailyNoteExpedition, DailyNoteLixing, DailyNoteProgress, DailyNoteSnapshot,
    DailyNoteTransformer, VerifiedAccount,
};
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;

const DAILY_NOTE_PATH: &str = "/game_record/app/genshin/api/dailyNote";
const COPY: RecordCopy = RecordCopy {
    label: "米游社实时便签",
    connect: "米游社实时便签服务",
    timeout: "连接米游社实时便签",
};

/// Request passed across the daily note port with loaded credentials.
#[derive(Clone)]
pub struct DailyNoteRequest {
    /// Verified account whose game daily note is requested.
    pub account: VerifiedAccount,
    /// Decrypted web credentials and device identifier loaded from local storage.
    pub grant: CommunityGrant,
}

impl std::fmt::Debug for DailyNoteRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DailyNoteRequest")
            .field("account", &self.account)
            .field("grant", &self.grant)
            .finish()
    }
}

/// Classifies a failed daily note fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DailyNoteFailure {
    /// The saved authorization is no longer accepted.
    Authorization,
    /// The service requires manual risk-control verification.
    Verification,
    /// The request timed out and can be retried.
    Timeout,
    /// Any other player-readable failure description.
    Other(String),
}

impl DailyNoteFailure {
    /// Returns a player-facing Chinese explanation for the failure.
    #[must_use]
    pub fn player_message(&self) -> String {
        match self {
            Self::Authorization => "米游社授权已失效，请重新扫码续期".to_owned(),
            Self::Verification => {
                "米游社账号触发风控或需要安全验证，请在米游社 App 打开实时便签完成验证或重新绑定设备后重试".to_owned()
            }
            Self::Timeout => "连接米游社实时便签超时，请稍后重试".to_owned(),
            Self::Other(message) => message.clone(),
        }
    }
}

/// Asynchronous result of one daily note fetch.
pub type DailyNoteOperation =
    Pin<Box<dyn Future<Output = Result<DailyNoteSnapshot, DailyNoteFailure>>>>;

/// Fetches and parses the real-time daily note for `request.account.uid`.
pub async fn fetch_daily_note(
    client: &RecordClient,
    transport: &dyn Transport,
    request: DailyNoteRequest,
) -> Result<DailyNoteSnapshot, DailyNoteFailure> {
    let fetched_at =
        super::unix_seconds().ok_or_else(|| map_record_failure(RecordFailure::Clock))?;
    let reply = client
        .fetch(
            transport,
            RecordRequest {
                path: DAILY_NOTE_PATH,
                uid: request.account.uid.as_str(),
                cookie: request.grant.web_cookie.as_str(),
                device_id: request.grant.device_id.as_str(),
            },
        )
        .await
        .map_err(map_record_failure)?;
    parse_daily_note(&request.account.uid, fetched_at, &reply)
}

fn map_record_failure(failure: RecordFailure) -> DailyNoteFailure {
    match failure {
        RecordFailure::Authorization => DailyNoteFailure::Authorization,
        RecordFailure::Verification(code) => {
            log::warn!("米游社实时便签触发风控验证（服务代码 {code}）");
            DailyNoteFailure::Verification
        }
        RecordFailure::Timeout => DailyNoteFailure::Timeout,
        RecordFailure::Rejected(10102) => {
            DailyNoteFailure::Other("米游社实时便签未公开，请在米游社开启实时便签后重试".to_owned())
        }
        RecordFailure::Rejected(10101) => {
            DailyNoteFailure::Other("米游社实时便签今日查询次数已达上限，请稍后重试".to_owned())
        }
        RecordFailure::Rejected(-110 | 1028) => {
            DailyNoteFailure::Other("米游社请求过于频繁，请稍后重试".to_owned())
        }
        RecordFailure::Rejected(code) => {
            log::warn!("米游社实时便签返回业务拒绝（服务代码 {code}）");
            DailyNoteFailure::Other(failure.translate(&COPY))
        }
        other => DailyNoteFailure::Other(other.translate(&COPY)),
    }
}

fn parse_daily_note(
    uid: &str,
    fetched_at: u64,
    reply: &Value,
) -> Result<DailyNoteSnapshot, DailyNoteFailure> {
    let data = reply["data"]
        .as_object()
        .ok_or_else(|| DailyNoteFailure::Other("米游社实时便签响应格式异常".into()))?;
    let expeditions = data
        .get("expeditions")
        .and_then(Value::as_array)
        .map_or_default(|items| items.iter().filter_map(parse_expedition).collect());
    Ok(DailyNoteSnapshot {
        uid: uid.to_owned(),
        current_resin: opt_u32(data.get("current_resin")),
        max_resin: opt_u32(data.get("max_resin")),
        resin_recovery_time: opt_u64(data.get("resin_recovery_time")),
        finished_task_num: opt_u32(data.get("finished_task_num")),
        total_task_num: opt_u32(data.get("total_task_num")),
        is_extra_task_reward_received: opt_bool(data.get("is_extra_task_reward_received")),
        remain_resin_discount_num: opt_u32(data.get("remain_resin_discount_num")),
        resin_discount_num_limit: opt_u32(data.get("resin_discount_num_limit")),
        current_expedition_num: opt_u32(data.get("current_expedition_num")),
        max_expedition_num: opt_u32(data.get("max_expedition_num")),
        expeditions,
        current_home_coin: opt_u32(data.get("current_home_coin")),
        max_home_coin: opt_u32(data.get("max_home_coin")),
        home_coin_recovery_time: opt_u64(data.get("home_coin_recovery_time")),
        transformer: data.get("transformer").and_then(parse_transformer),
        lixing: parse_lixing(data),
        fetched_at,
    })
}

fn parse_expedition(value: &Value) -> Option<DailyNoteExpedition> {
    let object = value.as_object()?;
    let avatar_side_icon = object
        .get("avatar_side_icon")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| url.starts_with("https://"))
        .map(str::to_owned);
    let name = ["name", "character_name", "nickname"]
        .iter()
        .find_map(|key| {
            object
                .get(*key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        });
    let finished = object
        .get("status")
        .and_then(Value::as_str)
        .is_some_and(|status| status.eq_ignore_ascii_case("finished"));
    let remained_seconds = opt_u64(object.get("remained_time"));
    Some(DailyNoteExpedition {
        avatar_side_icon,
        name,
        finished,
        remained_seconds,
    })
}

fn parse_transformer(value: &Value) -> Option<DailyNoteTransformer> {
    let object = value.as_object()?;
    let obtained = opt_bool(object.get("obtained"))?;
    let recovery = object.get("recovery_time").and_then(Value::as_object);
    let reached = recovery
        .and_then(|time| opt_bool(time.get("reached")))
        .unwrap_or(false);
    let remaining_seconds = recovery.map_or(0, |time| {
        let day = opt_u64(time.get("Day")).unwrap_or(0);
        let hour = opt_u64(time.get("Hour")).unwrap_or(0);
        let minute = opt_u64(time.get("Minute")).unwrap_or(0);
        let second = opt_u64(time.get("Second")).unwrap_or(0);
        day.saturating_mul(86_400)
            .saturating_add(hour.saturating_mul(3_600))
            .saturating_add(minute.saturating_mul(60))
            .saturating_add(second)
    });
    Some(DailyNoteTransformer {
        obtained,
        reached: reached || remaining_seconds == 0,
        remaining_seconds,
    })
}

/// Parses optional version-activity `砺行修远` progress without defaulting
/// missing fields to zero.
fn parse_lixing(data: &serde_json::Map<String, Value>) -> Option<DailyNoteLixing> {
    for key in [
        "lixing",
        "lixing_renyuan",
        "lixing_renyuan_progress",
        "lixing_progress",
    ] {
        let Some(value) = data.get(key) else {
            continue;
        };
        let Some(object) = value.as_object() else {
            continue;
        };
        let period = ["period_progress", "period", "this_period"]
            .iter()
            .find_map(|key| object.get(*key).and_then(parse_progress))
            .or_else(|| parse_progress_pair(object, "period"));
        let week = ["week_progress", "week", "this_week"]
            .iter()
            .find_map(|key| object.get(*key).and_then(parse_progress))
            .or_else(|| parse_progress_pair(object, "week"));
        if period.is_some() || week.is_some() {
            return Some(DailyNoteLixing { period, week });
        }
    }
    let period = [
        "lixing_period_progress",
        "lixing_period",
        "lixing_this_period",
    ]
    .iter()
    .find_map(|key| data.get(*key).and_then(parse_progress));
    let week = ["lixing_week_progress", "lixing_week", "lixing_this_week"]
        .iter()
        .find_map(|key| data.get(*key).and_then(parse_progress));
    (period.is_some() || week.is_some()).then_some(DailyNoteLixing { period, week })
}

fn parse_progress_pair(
    object: &serde_json::Map<String, Value>,
    prefix: &str,
) -> Option<DailyNoteProgress> {
    let current = opt_u32(object.get(&format!("{prefix}_current")))
        .or_else(|| opt_u32(object.get(&format!("{prefix}_finished"))))
        .or_else(|| opt_u32(object.get(&format!("{prefix}_progress"))));
    let total = opt_u32(object.get(&format!("{prefix}_total")))
        .or_else(|| opt_u32(object.get(&format!("{prefix}_max"))));
    Some(DailyNoteProgress {
        current: current?,
        total: total?,
    })
}

fn parse_progress(value: &Value) -> Option<DailyNoteProgress> {
    if let Some(text) = value.as_str() {
        let (current, total) = text.trim().split_once('/')?;
        return Some(DailyNoteProgress {
            current: current.trim().parse().ok()?,
            total: total.trim().parse().ok()?,
        });
    }
    let object = value.as_object()?;
    if let Some(text) = object.get("text").and_then(Value::as_str)
        && let Some(progress) = parse_progress(&Value::String(text.to_owned()))
    {
        return Some(progress);
    }
    let current = opt_u32(object.get("current"))
        .or_else(|| opt_u32(object.get("finished")))
        .or_else(|| opt_u32(object.get("cur")))
        .or_else(|| opt_u32(object.get("progress")));
    let total = opt_u32(object.get("total"))
        .or_else(|| opt_u32(object.get("max")))
        .or_else(|| opt_u32(object.get("limit")));
    Some(DailyNoteProgress {
        current: current?,
        total: total?,
    })
}

fn opt_bool(value: Option<&Value>) -> Option<bool> {
    value.and_then(Value::as_bool)
}

fn opt_u32(value: Option<&Value>) -> Option<u32> {
    value
        .and_then(Value::as_u64)
        .and_then(|number| u32::try_from(number).ok())
}

fn opt_u64(value: Option<&Value>) -> Option<u64> {
    let value = value?;
    if let Some(number) = value.as_u64() {
        return Some(number);
    }
    value.as_str()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::miyoushe::Failure as TransportFailure;
    use crate::miyoushe::Method;
    use crate::miyoushe::record_client::DEVICE_FP_URL;
    use crate::miyoushe::test_transport::{MemoryTransport, Recorded};
    use serde_json::json;

    async fn fetch(
        transport: &MemoryTransport,
        request: DailyNoteRequest,
    ) -> Result<DailyNoteSnapshot, DailyNoteFailure> {
        fetch_daily_note(&RecordClient::new(), transport, request).await
    }

    fn sample_request(device_id: &str) -> DailyNoteRequest {
        DailyNoteRequest {
            account: VerifiedAccount {
                account_id: "10001".into(),
                uid: "123456789".into(),
                revision: "rev-1".into(),
            },
            grant: CommunityGrant {
                web_cookie: "account_id=10001; cookie_token=secret".into(),
                community_cookie: None,
                device_id: device_id.into(),
            },
        }
    }

    fn fp_reply(device_fp: &str) -> Value {
        json!({
            "retcode": 0,
            "message": "OK",
            "data": {
                "code": 200,
                "device_fp": device_fp,
                "msg": "ok"
            }
        })
    }

    fn scripted(
        device_fp: &str,
        replies: Vec<Result<Value, crate::miyoushe::Failure>>,
    ) -> MemoryTransport {
        let mut all = vec![Ok(fp_reply(device_fp))];
        all.extend(replies);
        MemoryTransport::new(all)
    }

    fn minimal_note() -> Value {
        json!({
            "retcode": 0,
            "message": "OK",
            "data": {
                "current_resin": 18,
                "max_resin": 200
            }
        })
    }

    fn header<'a>(recorded: &'a Recorded, name: &str) -> Option<&'a str> {
        recorded
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn debug_redacts_sensitive_grant() {
        let formatted = format!("{:?}", sample_request("device-debug"));
        assert!(formatted.contains("123456789"));
        assert!(!formatted.contains("secret"));
        assert!(formatted.contains("[REDACTED]"));
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one protocol fixture assertion set keeps request, parsed metrics, transformer, lixing and expedition mapping together"
    )]
    #[tokio::test]
    async fn fetches_and_parses_full_daily_note_snapshot() {
        let transport = scripted(
            "fpfull123456",
            vec![Ok(json!({
                "retcode": 0,
                "message": "OK",
                "data": {
                    "current_resin": 18,
                    "max_resin": 200,
                    "resin_recovery_time": "87360",
                    "finished_task_num": 4,
                    "total_task_num": 4,
                    "is_extra_task_reward_received": true,
                    "remain_resin_discount_num": 3,
                    "resin_discount_num_limit": 3,
                    "current_expedition_num": 5,
                    "max_expedition_num": 5,
                    "expeditions": [
                        {
                            "avatar_side_icon": "https://act-webstatic.mihoyo.com/avatar/1.png",
                            "name": "班尼特",
                            "status": "Finished",
                            "remained_time": "0"
                        },
                        {
                            "avatar_side_icon": "http://insecure.invalid/avatar.png",
                            "status": "Ongoing",
                            "remained_time": "44280"
                        }
                    ],
                    "current_home_coin": 780,
                    "max_home_coin": 2400,
                    "home_coin_recovery_time": "194400",
                    "transformer": {
                        "obtained": true,
                        "recovery_time": {
                            "Day": 4,
                            "Hour": 6,
                            "Minute": 12,
                            "Second": 0,
                            "reached": false
                        }
                    },
                    "lixing": {
                        "period_progress": "8/8",
                        "week_progress": "5/5"
                    }
                }
            }))],
        );

        let snapshot = fetch(&transport, sample_request("device-full"))
            .await
            .unwrap_or_else(|error| panic!("unexpected failure: {error:?}"));
        assert_eq!(snapshot.uid, "123456789");
        assert_eq!(snapshot.current_resin, Some(18));
        assert_eq!(snapshot.max_resin, Some(200));
        assert_eq!(snapshot.resin_recovery_time, Some(87_360));
        assert_eq!(snapshot.finished_task_num, Some(4));
        assert_eq!(snapshot.total_task_num, Some(4));
        assert_eq!(snapshot.is_extra_task_reward_received, Some(true));
        assert_eq!(snapshot.remain_resin_discount_num, Some(3));
        assert_eq!(snapshot.resin_discount_num_limit, Some(3));
        assert_eq!(snapshot.current_expedition_num, Some(5));
        assert_eq!(snapshot.max_expedition_num, Some(5));
        assert_eq!(snapshot.expeditions.len(), 2);
        assert_eq!(snapshot.expeditions[0].name.as_deref(), Some("班尼特"));
        assert!(snapshot.expeditions[0].finished);
        assert_eq!(
            snapshot.expeditions[0].avatar_side_icon.as_deref(),
            Some("https://act-webstatic.mihoyo.com/avatar/1.png")
        );
        assert!(!snapshot.expeditions[1].finished);
        assert_eq!(snapshot.expeditions[1].avatar_side_icon, None);
        assert_eq!(snapshot.expeditions[1].remained_seconds, Some(44_280));
        assert_eq!(snapshot.current_home_coin, Some(780));
        assert_eq!(snapshot.max_home_coin, Some(2400));
        assert_eq!(snapshot.home_coin_recovery_time, Some(194_400));
        let transformer = snapshot
            .transformer
            .as_ref()
            .unwrap_or_else(|| panic!("missing transformer"));
        assert!(transformer.obtained);
        assert!(!transformer.reached);
        assert_eq!(
            transformer.remaining_seconds,
            4 * 86_400 + 6 * 3_600 + 12 * 60
        );
        assert_eq!(
            snapshot.lixing,
            Some(DailyNoteLixing {
                period: Some(DailyNoteProgress {
                    current: 8,
                    total: 8
                }),
                week: Some(DailyNoteProgress {
                    current: 5,
                    total: 5
                }),
            })
        );
        assert!(snapshot.fetched_at > 0);

        let requests = transport.requests();
        assert_eq!(requests.len(), 2);
        let fingerprint = &requests[0];
        assert_eq!(fingerprint.method, Method::Post);
        assert_eq!(fingerprint.url, DEVICE_FP_URL);
        assert_eq!(
            header(fingerprint, "content-type"),
            Some("application/json")
        );
        assert!(fingerprint.cookie.is_none());
        let body_text = fingerprint
            .body
            .as_deref()
            .unwrap_or_else(|| panic!("missing fingerprint body"));
        let body: Value = serde_json::from_str(body_text)
            .unwrap_or_else(|error| panic!("invalid fingerprint body: {error}"));
        assert_eq!(body["device_id"], "device-full");
        assert_eq!(body["platform"], "2");
        assert_eq!(body["app_name"], "bbs_cn");
        assert_eq!(body["device_fp"].as_str().map(str::len), Some(13));
        assert!(
            body["seed_time"]
                .as_str()
                .is_some_and(|value| value.parse::<u64>().is_ok())
        );
        assert!(
            body["ext_fields"]
                .as_str()
                .is_some_and(|value| value.contains("oaid"))
        );
        assert!(!body_text.contains("secret"));

        let daily = &requests[1];
        assert_eq!(daily.method, Method::Get);
        assert!(daily.url.contains("role_id=123456789&server=cn_gf01"));
        assert!(
            daily
                .url
                .contains("/game_record/app/genshin/api/dailyNote?")
        );
        assert_eq!(
            daily.cookie.as_deref(),
            Some("account_id=10001; cookie_token=secret")
        );
        assert_eq!(header(daily, "x-rpc-device_id"), Some("device-full"));
        assert_eq!(header(daily, "x-rpc-device_fp"), Some("fpfull123456"));
        assert!(
            daily
                .headers
                .iter()
                .all(|(name, _)| !name.eq_ignore_ascii_case("cookie"))
        );
        assert!(
            daily
                .headers
                .iter()
                .all(|(_, value)| !value.contains("secret"))
        );
    }

    #[tokio::test]
    async fn reuses_cached_device_fingerprint_for_same_device() {
        let transport = MemoryTransport::new(vec![
            Ok(fp_reply("fpcache123")),
            Ok(minimal_note()),
            Ok(minimal_note()),
        ]);
        let client = RecordClient::new();
        let first = fetch_daily_note(&client, &transport, sample_request("device-cache"))
            .await
            .unwrap_or_else(|error| panic!("unexpected first failure: {error:?}"));
        let second = fetch_daily_note(&client, &transport, sample_request("device-cache"))
            .await
            .unwrap_or_else(|error| panic!("unexpected second failure: {error:?}"));
        assert_eq!(first.current_resin, Some(18));
        assert_eq!(second.current_resin, Some(18));
        let requests = transport.requests();
        assert_eq!(requests.len(), 3);
        assert_eq!(
            requests
                .iter()
                .filter(|request| request.url == DEVICE_FP_URL)
                .count(),
            1
        );
        assert_eq!(header(&requests[1], "x-rpc-device_fp"), Some("fpcache123"));
        assert_eq!(header(&requests[2], "x-rpc-device_fp"), Some("fpcache123"));
    }

    #[tokio::test]
    async fn degrades_when_device_fingerprint_fails_and_recovers() {
        let transport = MemoryTransport::new(vec![
            Err(TransportFailure::Timeout),
            Ok(minimal_note()),
            Ok(fp_reply("fprecovered")),
            Ok(minimal_note()),
        ]);
        let client = RecordClient::new();
        let first = fetch_daily_note(&client, &transport, sample_request("device-degrade"))
            .await
            .unwrap_or_else(|error| panic!("unexpected degraded failure: {error:?}"));
        assert_eq!(first.current_resin, Some(18));
        let second = fetch_daily_note(&client, &transport, sample_request("device-degrade"))
            .await
            .unwrap_or_else(|error| panic!("unexpected recovery failure: {error:?}"));
        assert_eq!(second.current_resin, Some(18));
        let requests = transport.requests();
        assert_eq!(requests.len(), 4);
        assert_eq!(requests[0].url, DEVICE_FP_URL);
        assert!(requests[1].url.contains("/dailyNote?"));
        assert_eq!(header(&requests[1], "x-rpc-device_fp"), None);
        assert_eq!(requests[2].url, DEVICE_FP_URL);
        assert_eq!(header(&requests[3], "x-rpc-device_fp"), Some("fprecovered"));
    }

    #[tokio::test]
    async fn degrades_when_device_fingerprint_reply_is_invalid() {
        let transport = MemoryTransport::new(vec![
            Ok(json!({"retcode": -502, "message": "invalid", "data": null})),
            Ok(minimal_note()),
        ]);
        let snapshot = fetch(&transport, sample_request("device-invalid-fp"))
            .await
            .unwrap_or_else(|error| panic!("unexpected invalid-fp failure: {error:?}"));
        assert_eq!(snapshot.current_resin, Some(18));
        let requests = transport.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].url, DEVICE_FP_URL);
        assert_eq!(header(&requests[1], "x-rpc-device_fp"), None);
    }

    #[tokio::test]
    async fn keeps_missing_lixing_fields_optional_instead_of_zero() {
        let transport = scripted(
            "fplixing12345",
            vec![Ok(json!({
                "retcode": 0,
                "data": {
                    "current_resin": 0,
                    "max_resin": 200,
                    "finished_task_num": 0,
                    "total_task_num": 4
                }
            }))],
        );
        let snapshot = fetch(&transport, sample_request("device-lixing"))
            .await
            .unwrap_or_else(|error| panic!("unexpected failure: {error:?}"));
        assert_eq!(snapshot.lixing, None);
        assert_eq!(snapshot.current_resin, Some(0));
        assert_eq!(snapshot.max_resin, Some(200));
        assert_eq!(snapshot.current_home_coin, None);
        assert_eq!(snapshot.home_coin_recovery_time, None);
        assert_eq!(snapshot.transformer, None);
        assert_eq!(snapshot.expeditions, Vec::new());
    }

    #[tokio::test]
    async fn classifies_risk_control_codes_from_real_reply_shapes() {
        let samples = [
            (5003, json!({"retcode": 5003, "message": "", "data": null})),
            (
                10035,
                json!({"retcode": 10035, "message": "", "data": null}),
            ),
            (
                10041,
                json!({"retcode": 10041, "message": "", "data": null}),
            ),
            (
                1034,
                json!({
                    "retcode": 1034,
                    "message": "验证码校验失败",
                    "data": {
                        "gt": "captcha-gt",
                        "challenge": "captcha-challenge",
                        "new_captcha": 1,
                        "risk_code": 1034
                    }
                }),
            ),
        ];
        for (code, reply) in samples {
            let device_id = format!("device-risk-{code}");
            let transport = scripted("fp-risk123456", vec![Ok(reply)]);
            let result = fetch(&transport, sample_request(&device_id)).await;
            assert_eq!(
                result,
                Err(DailyNoteFailure::Verification),
                "unexpected classification for code {code}"
            );
        }
    }

    #[tokio::test]
    async fn classifies_authorization_rejections_and_timeouts() {
        for code in [-100, 10001] {
            let device_id = format!("device-auth-{code}");
            let transport = scripted(
                "fp-auth123456",
                vec![Ok(json!({"retcode": code, "message": "Please login"}))],
            );
            assert_eq!(
                fetch(&transport, sample_request(&device_id)).await,
                Err(DailyNoteFailure::Authorization),
                "unexpected classification for code {code}"
            );
        }
        for (code, needle) in [
            (10102, "未公开"),
            (10101, "上限"),
            (-110, "频繁"),
            (1028, "频繁"),
        ] {
            let device_id = format!("device-reject-{code}");
            let transport = scripted(
                "fp-reject1234",
                vec![Ok(json!({"retcode": code, "message": "rejected"}))],
            );
            let result = fetch(&transport, sample_request(&device_id)).await;
            match result {
                Err(DailyNoteFailure::Other(message)) => {
                    assert!(message.contains(needle), "code {code}: {message}");
                }
                other => panic!("code {code}: unexpected {other:?}"),
            }
        }
        let timeout = scripted("fp-timeout123", vec![Err(TransportFailure::Timeout)]);
        assert_eq!(
            fetch(&timeout, sample_request("device-timeout")).await,
            Err(DailyNoteFailure::Timeout)
        );
        let malformed = scripted(
            "fp-malformed1",
            vec![Ok(json!({"retcode": 0, "data": null}))],
        );
        assert!(matches!(
            fetch(&malformed, sample_request("device-malformed")).await,
            Err(DailyNoteFailure::Other(_))
        ));
        let rejected = scripted(
            "fp-rejected12",
            vec![Ok(json!({"retcode": -1, "message": "当前人数过多"}))],
        );
        assert!(matches!(
            fetch(&rejected, sample_request("device-rejected")).await,
            Err(DailyNoteFailure::Other(message)) if message.contains("服务代码 -1")
        ));
    }
}
