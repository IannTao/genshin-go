//! `MiYouShe` Genshin real-time daily note protocol.
//!
//! Fetches resin, daily commissions, expeditions, realm currency, weekly boss
//! discounts, the parametric transformer cooldown, and optional version
//! activity progress using the shared `MiYouShe` transport, DS2 signing, and
//! risk-classification rules.

use super::{Failure as TransportFailure, Method, Outcome, Request, Transport};
use crate::local_db::CommunityGrant;
use crate::model::{
    DailyNoteExpedition, DailyNoteLixing, DailyNoteProgress, DailyNoteSnapshot,
    DailyNoteTransformer, VerifiedAccount,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const HOST: &str = "https://api-takumi-record.mihoyo.com";
const DEVICE_FP_URL: &str = "https://public-data-api.mihoyo.com/device-fp/api/getFp";
const SERVER_OFFICIAL: &str = "cn_gf01";
const APP_VERSION: &str = "2.102.1";
const TOOL_VERSION: &str = "v5.0.1-ys";
const DEVICE_MODEL: &str = "M2101K9C";
const DEVICE_NAME: &str = "Xiaomi M2101K9C";
const DEVICE_PLATFORM: &str = "android";
const DEVICE_SYS_VERSION: &str = "13";
const DEVICE_CHANNEL: &str = "miyousheluodi";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const FP_REQUEST_TIMEOUT: Duration = Duration::from_secs(6);
const MAX_REPLY_BYTES: usize = 512 * 1024;
const MAX_FP_REPLY_BYTES: usize = 64 * 1024;
const MAX_FP_CACHE_ENTRIES: usize = 64;
const USER_AGENT: &str = "Mozilla/5.0 (Linux; Android 13; M2101K9C Build/TKQ1.220829.002; wv) \
AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/108.0.5359.128 Mobile Safari/537.36 miHoYoBBS/2.102.1";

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

fn daily_note_headers<'a>(
    device_id: &'a str,
    device_fp: Option<&'a str>,
    ds: &'a str,
) -> Vec<(&'a str, &'a str)> {
    let mut headers = vec![
        ("accept", "application/json, text/plain, */*"),
        ("origin", "https://webstatic.mihoyo.com"),
        ("referer", "https://webstatic.mihoyo.com/"),
        ("x-rpc-client_type", "5"),
        ("x-rpc-app_version", APP_VERSION),
        ("x-rpc-device_id", device_id),
        ("x-rpc-tool_verison", TOOL_VERSION),
        ("x-rpc-device_name", DEVICE_NAME),
        ("x-rpc-device_model", DEVICE_MODEL),
        ("x-rpc-platform", DEVICE_PLATFORM),
        ("x-rpc-sys_version", DEVICE_SYS_VERSION),
        ("x-rpc-channel", DEVICE_CHANNEL),
        ("x-rpc-lang", "zh-cn"),
        ("x-requested-with", "com.mihoyo.hyperion"),
        ("user-agent", USER_AGENT),
        ("DS", ds),
    ];
    if let Some(fp) = device_fp {
        headers.push(("x-rpc-device_fp", fp));
    }
    headers
}

fn fingerprint_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cached_device_fp(device_id: &str) -> Option<String> {
    fingerprint_cache().lock().ok()?.get(device_id).cloned()
}

fn store_device_fp(device_id: &str, device_fp: &str) {
    if let Ok(mut cache) = fingerprint_cache().lock() {
        if cache.len() >= MAX_FP_CACHE_ENTRIES && !cache.contains_key(device_id) {
            cache.clear();
        }
        cache.insert(device_id.to_owned(), device_fp.to_owned());
    }
}

fn random_hex(length: usize) -> String {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let digest = format!("{:x}", md5::compute(format!("{nanos}:{sequence}")));
    digest.chars().cycle().take(length).collect()
}

fn random_uuid() -> String {
    let hex = random_hex(32);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn device_fp_request_body(device_id: &str) -> Option<String> {
    let seed_time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis()
        .to_string();
    let ext_fields = json!({
        "oaid": random_hex(16),
        "board": DEVICE_MODEL,
    })
    .to_string();
    serde_json::to_string(&json!({
        "device_id": device_id,
        "device_fp": random_hex(13),
        "seed_id": random_uuid(),
        "seed_time": seed_time,
        "platform": "2",
        "app_name": "bbs_cn",
        "ext_fields": ext_fields,
        "bbs_device_id": random_uuid(),
    }))
    .ok()
}

fn parse_device_fp(reply: &Value) -> Option<String> {
    if reply["retcode"].as_i64() != Some(0) {
        return None;
    }
    let data = &reply["data"];
    if data["code"].as_i64().is_some_and(|code| code != 200) {
        return None;
    }
    let device_fp = data["device_fp"].as_str()?.trim();
    if device_fp.is_empty() || device_fp.len() > 128 {
        return None;
    }
    device_fp
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        .then(|| device_fp.to_owned())
}

async fn fetch_device_fp(transport: &dyn Transport, device_id: &str) -> Option<String> {
    let Some(body) = device_fp_request_body(device_id) else {
        log::warn!("无法构造米游社设备指纹请求，跳过指纹头继续请求实时便签");
        return None;
    };
    let headers = [
        ("accept", "application/json, text/plain, */*"),
        ("content-type", "application/json"),
        ("user-agent", USER_AGENT),
    ];
    let Ok(reply) = transport
        .send(Request {
            method: Method::Post,
            url: DEVICE_FP_URL,
            headers: &headers,
            body: Some(body.as_str()),
            cookie: None,
            timeout: FP_REQUEST_TIMEOUT,
            limit: MAX_FP_REPLY_BYTES,
        })
        .await
    else {
        log::warn!("获取米游社设备指纹失败，跳过指纹头继续请求实时便签");
        return None;
    };
    let Some(device_fp) = parse_device_fp(&reply) else {
        log::warn!("米游社设备指纹响应无效，跳过指纹头继续请求实时便签");
        return None;
    };
    Some(device_fp)
}

async fn resolve_device_fp(transport: &dyn Transport, device_id: &str) -> Option<String> {
    if device_id.is_empty() {
        return None;
    }
    if let Some(device_fp) = cached_device_fp(device_id) {
        return Some(device_fp);
    }
    let device_fp = fetch_device_fp(transport, device_id).await?;
    store_device_fp(device_id, &device_fp);
    Some(device_fp)
}

/// Fetches and parses the real-time daily note for `request.account.uid`.
pub async fn fetch_daily_note(
    transport: &dyn Transport,
    request: DailyNoteRequest,
) -> Result<DailyNoteSnapshot, DailyNoteFailure> {
    let device_fp = resolve_device_fp(transport, request.grant.device_id.as_str()).await;
    let timestamp =
        super::unix_seconds().ok_or_else(|| DailyNoteFailure::Other("系统时间异常".into()))?;
    let query = format!("role_id={}&server={SERVER_OFFICIAL}", request.account.uid);
    let ds = super::ds2(super::BINDING_SALT, timestamp, "", &query)
        .map_err(|failure| map_transport_failure(&failure))?;
    let url = format!("{HOST}/game_record/app/genshin/api/dailyNote?{query}");
    let headers = daily_note_headers(
        request.grant.device_id.as_str(),
        device_fp.as_deref(),
        ds.as_str(),
    );
    let reply = transport
        .send(Request {
            method: Method::Get,
            url: &url,
            headers: &headers,
            body: None,
            cookie: Some(request.grant.web_cookie.as_str()),
            timeout: REQUEST_TIMEOUT,
            limit: MAX_REPLY_BYTES,
        })
        .await
        .map_err(|failure| map_transport_failure(&failure))?;
    parse_daily_note(&request.account.uid, timestamp, &reply)
}

fn map_transport_failure(failure: &TransportFailure) -> DailyNoteFailure {
    match failure {
        TransportFailure::Timeout => DailyNoteFailure::Timeout,
        TransportFailure::Authorization | TransportFailure::Cookie => {
            DailyNoteFailure::Authorization
        }
        TransportFailure::Verification(code) => {
            log::warn!("米游社实时便签触发风控验证（服务代码 {code}）");
            DailyNoteFailure::Verification
        }
        TransportFailure::Network | TransportFailure::Client | TransportFailure::Signing => {
            DailyNoteFailure::Other("无法连接米游社实时便签服务，请重试".into())
        }
        TransportFailure::Http(status) if super::is_timeout_status(*status) => {
            DailyNoteFailure::Timeout
        }
        TransportFailure::Http(status) => {
            DailyNoteFailure::Other(format!("米游社实时便签请求失败（HTTP {status}）"))
        }
        TransportFailure::TooLarge => DailyNoteFailure::Other("米游社实时便签响应过大".into()),
        TransportFailure::Format | TransportFailure::MissingCode => {
            DailyNoteFailure::Other("米游社实时便签响应格式异常".into())
        }
    }
}

fn parse_daily_note(
    uid: &str,
    fetched_at: u64,
    reply: &Value,
) -> Result<DailyNoteSnapshot, DailyNoteFailure> {
    match super::classify(reply).map_err(|failure| map_transport_failure(&failure))? {
        Outcome::Success => {}
        Outcome::Rejected(code) => {
            log::warn!("米游社实时便签返回业务拒绝（服务代码 {code}）");
            let message = match code {
                10102 => "米游社实时便签未公开，请在米游社开启实时便签后重试".to_owned(),
                10101 => "米游社实时便签今日查询次数已达上限，请稍后重试".to_owned(),
                -110 | 1028 => "米游社请求过于频繁，请稍后重试".to_owned(),
                code => format!("米游社实时便签获取失败（服务代码 {code}）"),
            };
            return Err(DailyNoteFailure::Other(message));
        }
    }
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
    use crate::miyoushe::test_transport::{MemoryTransport, Recorded};
    use serde_json::json;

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

    fn scripted(device_fp: &str, replies: Vec<Result<Value, TransportFailure>>) -> MemoryTransport {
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

        let snapshot = fetch_daily_note(&transport, sample_request("device-full"))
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
        assert_eq!(header(daily, "x-rpc-app_version"), Some("2.102.1"));
        assert_eq!(header(daily, "x-rpc-tool_verison"), Some("v5.0.1-ys"));
        assert_eq!(header(daily, "x-rpc-client_type"), Some("5"));
        assert_eq!(header(daily, "x-rpc-device_id"), Some("device-full"));
        assert_eq!(header(daily, "x-rpc-device_fp"), Some("fpfull123456"));
        assert_eq!(header(daily, "x-rpc-device_name"), Some("Xiaomi M2101K9C"));
        assert_eq!(header(daily, "x-rpc-device_model"), Some("M2101K9C"));
        assert_eq!(header(daily, "x-rpc-platform"), Some("android"));
        assert_eq!(header(daily, "x-rpc-sys_version"), Some("13"));
        assert_eq!(header(daily, "x-rpc-channel"), Some("miyousheluodi"));
        assert_eq!(header(daily, "x-rpc-lang"), Some("zh-cn"));
        assert_eq!(
            header(daily, "x-requested-with"),
            Some("com.mihoyo.hyperion")
        );
        let user_agent = header(daily, "user-agent").unwrap_or_default();
        assert!(user_agent.contains("miHoYoBBS/2.102.1"));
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
        let ds = header(daily, "DS").unwrap_or_else(|| panic!("missing DS header"));
        let parts: Vec<&str> = ds.split(',').collect();
        assert_eq!(parts.len(), 3);
        let expected = format!(
            "{:x}",
            md5::compute(format!(
                "salt={}&t={}&r={}&b=&q=role_id=123456789&server=cn_gf01",
                crate::miyoushe::BINDING_SALT,
                parts[0],
                parts[1]
            ))
        );
        assert_eq!(parts[2], expected);
    }

    #[tokio::test]
    async fn reuses_cached_device_fingerprint_for_same_device() {
        let transport = MemoryTransport::new(vec![
            Ok(fp_reply("fpcache123")),
            Ok(minimal_note()),
            Ok(minimal_note()),
        ]);
        let first = fetch_daily_note(&transport, sample_request("device-cache"))
            .await
            .unwrap_or_else(|error| panic!("unexpected first failure: {error:?}"));
        let second = fetch_daily_note(&transport, sample_request("device-cache"))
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

    #[test]
    fn parses_device_fingerprint_reply_and_builds_signed_body() {
        assert_eq!(
            parse_device_fp(&fp_reply("ui33vcedffou")),
            Some("ui33vcedffou".to_owned())
        );
        assert_eq!(
            parse_device_fp(&json!({"retcode": -502, "message": "invalid", "data": null})),
            None
        );
        assert_eq!(
            parse_device_fp(&json!({"retcode": 0, "data": {"code": 500, "device_fp": "x"}})),
            None
        );
        assert_eq!(
            parse_device_fp(&json!({"retcode": 0, "data": {"code": 200, "device_fp": ""}})),
            None
        );
        assert_eq!(
            parse_device_fp(&json!({"retcode": 0, "data": {"code": 200, "device_fp": "bad fp"}})),
            None
        );
        let body = device_fp_request_body("device-body")
            .unwrap_or_else(|| panic!("missing fingerprint request body"));
        let parsed: Value = serde_json::from_str(&body)
            .unwrap_or_else(|error| panic!("invalid fingerprint body: {error}"));
        assert_eq!(parsed["device_id"], "device-body");
        assert_eq!(parsed["platform"], "2");
        assert_eq!(parsed["app_name"], "bbs_cn");
        assert_eq!(parsed["device_fp"].as_str().map(str::len), Some(13));
        assert_eq!(parsed["seed_id"].as_str().map(str::len), Some(36));
        assert!(
            parsed["seed_time"]
                .as_str()
                .is_some_and(|value| value.parse::<u64>().is_ok())
        );
        assert!(parsed["ext_fields"].is_string());
        assert_eq!(parsed["bbs_device_id"].as_str().map(str::len), Some(36));
    }

    #[tokio::test]
    async fn degrades_when_device_fingerprint_fails_and_recovers() {
        let transport = MemoryTransport::new(vec![
            Err(TransportFailure::Timeout),
            Ok(minimal_note()),
            Ok(fp_reply("fprecovered")),
            Ok(minimal_note()),
        ]);
        let first = fetch_daily_note(&transport, sample_request("device-degrade"))
            .await
            .unwrap_or_else(|error| panic!("unexpected degraded failure: {error:?}"));
        assert_eq!(first.current_resin, Some(18));
        let second = fetch_daily_note(&transport, sample_request("device-degrade"))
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
        let snapshot = fetch_daily_note(&transport, sample_request("device-invalid-fp"))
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
        let snapshot = fetch_daily_note(&transport, sample_request("device-lixing"))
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
            let result = fetch_daily_note(&transport, sample_request(&device_id)).await;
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
                fetch_daily_note(&transport, sample_request(&device_id)).await,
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
            let result = fetch_daily_note(&transport, sample_request(&device_id)).await;
            match result {
                Err(DailyNoteFailure::Other(message)) => {
                    assert!(message.contains(needle), "code {code}: {message}");
                }
                other => panic!("code {code}: unexpected {other:?}"),
            }
        }
        let timeout = scripted("fp-timeout123", vec![Err(TransportFailure::Timeout)]);
        assert_eq!(
            fetch_daily_note(&timeout, sample_request("device-timeout")).await,
            Err(DailyNoteFailure::Timeout)
        );
        let malformed = scripted(
            "fp-malformed1",
            vec![Ok(json!({"retcode": 0, "data": null}))],
        );
        assert!(matches!(
            fetch_daily_note(&malformed, sample_request("device-malformed")).await,
            Err(DailyNoteFailure::Other(_))
        ));
        let rejected = scripted(
            "fp-rejected12",
            vec![Ok(json!({"retcode": -1, "message": "当前人数过多"}))],
        );
        assert!(matches!(
            fetch_daily_note(&rejected, sample_request("device-rejected")).await,
            Err(DailyNoteFailure::Other(message)) if message.contains("服务代码 -1")
        ));
    }
}
