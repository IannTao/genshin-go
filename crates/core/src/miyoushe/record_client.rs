//! Shared `MiYouShe` game-record client.
//!
//! Every `game_record` endpoint shares the CN client fingerprint headers,
//! DS2 query signing, device-fingerprint lookup, instance-scoped fingerprint
//! cache, and transport/risk-control failure classification. Endpoint modules
//! keep only their path, response parser, and player-facing text.

use super::{Failure as TransportFailure, Method, Outcome, Request, Transport};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const HOST: &str = "https://api-takumi-record.mihoyo.com";
const COMMUNITY_HOST: &str = "https://bbs-api.miyoushe.com";
pub(super) const DEVICE_FP_URL: &str = "https://public-data-api.mihoyo.com/device-fp/api/getFp";
const SERVER_OFFICIAL: &str = "cn_gf01";
const APP_VERSION: &str = "2.102.1";
const TOOL_VERSION: &str = "v5.0.1-ys";
const DEVICE_MODEL: &str = "M2101K9C";
const DEVICE_NAME: &str = "Xiaomi M2101K9C";
const DEVICE_PLATFORM: &str = "android";
const DEVICE_SYS_VERSION: &str = "13";
const DEVICE_CHANNEL: &str = "miyousheluodi";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const COMMUNITY_TIMEOUT: Duration = Duration::from_secs(10);
const FP_REQUEST_TIMEOUT: Duration = Duration::from_secs(6);
const MAX_REPLY_BYTES: usize = 512 * 1024;
const COMMUNITY_MAX_REPLY_BYTES: usize = 64 * 1024;
const MAX_FP_REPLY_BYTES: usize = 64 * 1024;
const MAX_FP_CACHE_ENTRIES: usize = 64;
const USER_AGENT: &str = "Mozilla/5.0 (Linux; Android 13; M2101K9C Build/TKQ1.220829.002; wv) \
AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/108.0.5359.128 Mobile Safari/537.36 miHoYoBBS/2.102.1";

/// One signed game-record request target.
#[derive(Clone, Copy, Debug)]
pub struct RecordRequest<'a> {
    /// Endpoint path below [`HOST`], beginning with `/game_record/`.
    pub path: &'a str,
    /// Verified game UID passed as `role_id`.
    pub uid: &'a str,
    /// Sensitive Cookie header value for the saved web authorization.
    pub cookie: &'a str,
    /// Stable local device identifier paired with the authorization.
    pub device_id: &'a str,
}

/// One signed request below the community `bbs-api.miyoushe.com` host.
///
/// The client supplies every shared fingerprint header, DS2 signing, and the
/// instance-scoped `device_fp`; endpoint modules only choose the path, query,
/// salt, body, cookie, and whether the app JSON/verify-key headers are needed.
#[derive(Clone, Copy, Debug)]
pub struct CommunityRequest<'a> {
    /// Selects the HTTP method.
    pub method: Method,
    /// Endpoint path beginning with `/`.
    pub path: &'a str,
    /// Query string without a leading `?`, included in DS2 signing.
    pub query: &'a str,
    /// DS2 salt for this community endpoint.
    pub salt: &'a str,
    /// Optional JSON body included in DS2 signing and sent on POST.
    pub body: Option<&'a str>,
    /// Optional sensitive Cookie header value.
    pub cookie: Option<&'a str>,
    /// Stable local device identifier paired with the authorization.
    pub device_id: &'a str,
    /// Whether to add the app JSON content type and `x-rpc-verify_key` header.
    pub app_json: bool,
}

/// Failure classification shared by every game-record endpoint.
///
/// Endpoint modules map these categories to their own public failure enums
/// and player-facing copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordFailure {
    /// The saved authorization is no longer accepted.
    Authorization,
    /// The service requires manual risk-control verification.
    Verification(i64),
    /// The request timed out and can be retried.
    Timeout,
    /// The service rejected the request with a non-zero retcode.
    Rejected(i64),
    /// The transport could not reach the remote service or sign the request.
    Network,
    /// The service returned a non-success HTTP status.
    Http(u16),
    /// The reply exceeded the configured size limit.
    TooLarge,
    /// The reply was not valid JSON or lacked a numeric retcode.
    Format,
    /// The system clock predates the Unix epoch.
    Clock,
}

/// Endpoint-specific labels used to translate shared failures into player text.
#[derive(Clone, Copy, Debug)]
pub struct RecordCopy {
    /// Subject label used in response and rejection sentences.
    pub label: &'static str,
    /// Service label used in connection failure sentences.
    pub connect: &'static str,
    /// Connection label used before the timeout suffix.
    pub timeout: &'static str,
}

impl RecordFailure {
    /// Classifies one transport failure into the shared record categories.
    #[must_use]
    pub fn from_transport(failure: &TransportFailure) -> Self {
        match failure {
            TransportFailure::Timeout => Self::Timeout,
            TransportFailure::Authorization | TransportFailure::Cookie => Self::Authorization,
            TransportFailure::Verification(code) => Self::Verification(*code),
            TransportFailure::Network | TransportFailure::Client | TransportFailure::Signing => {
                Self::Network
            }
            TransportFailure::Http(status) if super::is_timeout_status(*status) => Self::Timeout,
            TransportFailure::Http(status) => Self::Http(*status),
            TransportFailure::TooLarge => Self::TooLarge,
            TransportFailure::Format | TransportFailure::MissingCode => Self::Format,
        }
    }

    /// Translates this failure using the endpoint's player-facing labels.
    ///
    /// Sensitive request data such as cookies and device fingerprints is never
    /// part of this message.
    #[must_use]
    pub fn translate(&self, copy: &RecordCopy) -> String {
        match self {
            Self::Authorization => "米游社授权已失效，请重新扫码续期".to_owned(),
            Self::Verification(_) => "米游社要求安全验证，请前往米游社完成验证后重试".to_owned(),
            Self::Timeout => format!("{}超时，请稍后重试", copy.timeout),
            Self::Rejected(code) => format!("{}获取失败（服务代码 {code}）", copy.label),
            Self::Network => format!("无法连接{}，请重试", copy.connect),
            Self::Http(status) => format!("{}请求失败（HTTP {status}）", copy.label),
            Self::TooLarge => format!("{}响应过大", copy.label),
            Self::Format => format!("{}响应格式异常", copy.label),
            Self::Clock => "系统时间异常".to_owned(),
        }
    }
}

/// Shared game-record client with an instance-scoped device-fingerprint cache.
///
/// Production keeps one client for the lifetime of the native adapter; tests
/// create one per scripted transport so identical fake device IDs never leak
/// fingerprint state across cases.
#[derive(Clone, Default)]
pub struct RecordClient {
    fingerprints: Arc<Mutex<HashMap<String, String>>>,
}

impl RecordClient {
    /// Creates an isolated client with an empty fingerprint cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sends one signed game-record GET request and classifies the reply.
    ///
    /// Device fingerprint lookup is best-effort: failures degrade to a request
    /// without `x-rpc-device_fp` and are retried on the next call.
    pub async fn fetch(
        &self,
        transport: &dyn Transport,
        request: RecordRequest<'_>,
    ) -> Result<Value, RecordFailure> {
        let device_fp = self.resolve_device_fp(transport, request.device_id).await;
        self.send(transport, HOST, request, device_fp.as_deref())
            .await
    }

    /// Sends one signed community request with the shared fingerprint headers.
    ///
    /// Transport/HTTP/size/JSON failures are classified as [`RecordFailure`];
    /// a JSON reply with a non-zero business `retcode` is returned intact so
    /// the sign-in protocol can attach redacted server diagnostics.
    pub async fn fetch_community(
        &self,
        transport: &dyn Transport,
        request: CommunityRequest<'_>,
    ) -> Result<Value, RecordFailure> {
        let device_fp = self.resolve_device_fp(transport, request.device_id).await;
        self.send_community(transport, COMMUNITY_HOST, request, device_fp.as_deref())
            .await
    }

    async fn send_community(
        &self,
        transport: &dyn Transport,
        base_url: &str,
        request: CommunityRequest<'_>,
        device_fp: Option<&str>,
    ) -> Result<Value, RecordFailure> {
        let timestamp = super::unix_seconds().ok_or(RecordFailure::Clock)?;
        let body = request.body.unwrap_or_default();
        let ds = super::ds2(request.salt, timestamp, body, request.query)
            .map_err(|failure| RecordFailure::from_transport(&failure))?;
        let url = if request.query.is_empty() {
            format!("{base_url}{}", request.path)
        } else {
            format!("{base_url}{}?{}", request.path, request.query)
        };
        let headers =
            community_headers(request.device_id, device_fp, ds.as_str(), request.app_json);
        transport
            .send(Request {
                method: request.method,
                url: &url,
                headers: &headers,
                body: request.body,
                cookie: request.cookie,
                timeout: COMMUNITY_TIMEOUT,
                limit: COMMUNITY_MAX_REPLY_BYTES,
            })
            .await
            .map_err(|failure| RecordFailure::from_transport(&failure))
    }

    async fn send(
        &self,
        transport: &dyn Transport,
        base_url: &str,
        request: RecordRequest<'_>,
        device_fp: Option<&str>,
    ) -> Result<Value, RecordFailure> {
        let timestamp = super::unix_seconds().ok_or(RecordFailure::Clock)?;
        let query = format!("role_id={}&server={SERVER_OFFICIAL}", request.uid);
        let ds = super::ds2(super::BINDING_SALT, timestamp, "", &query)
            .map_err(|failure| RecordFailure::from_transport(&failure))?;
        let url = format!("{base_url}{}?{query}", request.path);
        let headers = record_headers(request.device_id, device_fp, ds.as_str());
        let reply = transport
            .send(Request {
                method: Method::Get,
                url: &url,
                headers: &headers,
                body: None,
                cookie: Some(request.cookie),
                timeout: REQUEST_TIMEOUT,
                limit: MAX_REPLY_BYTES,
            })
            .await
            .map_err(|failure| RecordFailure::from_transport(&failure))?;
        match super::classify(&reply).map_err(|failure| RecordFailure::from_transport(&failure))? {
            Outcome::Success => Ok(reply),
            Outcome::Rejected(code) => Err(RecordFailure::Rejected(code)),
        }
    }

    async fn resolve_device_fp(
        &self,
        transport: &dyn Transport,
        device_id: &str,
    ) -> Option<String> {
        if device_id.is_empty() {
            return None;
        }
        if let Some(device_fp) = self.cached_device_fp(device_id) {
            return Some(device_fp);
        }
        let device_fp = fetch_device_fp(transport, device_id).await?;
        self.store_device_fp(device_id, &device_fp);
        Some(device_fp)
    }

    fn cached_device_fp(&self, device_id: &str) -> Option<String> {
        self.fingerprints.lock().ok()?.get(device_id).cloned()
    }

    fn store_device_fp(&self, device_id: &str, device_fp: &str) {
        if let Ok(mut cache) = self.fingerprints.lock() {
            if cache.len() >= MAX_FP_CACHE_ENTRIES && !cache.contains_key(device_id) {
                cache.clear();
            }
            cache.insert(device_id.to_owned(), device_fp.to_owned());
        }
    }
}

fn record_headers<'a>(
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

fn community_headers<'a>(
    device_id: &'a str,
    device_fp: Option<&'a str>,
    ds: &'a str,
    app_json: bool,
) -> Vec<(&'a str, &'a str)> {
    let mut headers = record_headers(device_id, device_fp, ds);
    if app_json {
        headers.push(("content-type", "application/json; charset=UTF-8"));
        headers.push(("x-rpc-verify_key", super::APP_ID));
    }
    headers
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
        log::warn!("无法构造米游社设备指纹请求，跳过指纹头继续请求");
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
        log::warn!("获取米游社设备指纹失败，跳过指纹头继续请求");
        return None;
    };
    let Some(device_fp) = parse_device_fp(&reply) else {
        log::warn!("米游社设备指纹响应无效，跳过指纹头继续请求");
        return None;
    };
    Some(device_fp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_db::CommunityGrant;
    use crate::miyoushe::community_sign_in::{SignInRequest, sign_in};
    use crate::miyoushe::daily_note::{DailyNoteRequest, fetch_daily_note};
    use crate::miyoushe::game_record::{GameRecordRequest, fetch_overview};
    use crate::miyoushe::test_transport::{MemoryTransport, Recorded};
    use crate::model::VerifiedAccount;
    use crate::sign_in::AuthGuard;
    use std::io::Read as _;
    use std::net::TcpListener as StdTcpListener;
    use std::sync::{Arc, Mutex as StdMutex};

    fn fp_reply(device_fp: &str) -> Value {
        json!({
            "retcode": 0,
            "message": "OK",
            "data": {"code": 200, "device_fp": device_fp, "msg": "ok"}
        })
    }

    fn daily_request(device_id: &str) -> DailyNoteRequest {
        DailyNoteRequest {
            account: sample_account(),
            grant: CommunityGrant {
                web_cookie: "account_id=10001; cookie_token=secret".into(),
                community_cookie: None,
                device_id: device_id.into(),
            },
        }
    }

    fn overview_request(device_id: &str) -> GameRecordRequest {
        GameRecordRequest {
            account: sample_account(),
            grant: CommunityGrant {
                web_cookie: "account_id=10001; cookie_token=secret".into(),
                community_cookie: None,
                device_id: device_id.into(),
            },
        }
    }

    fn sample_account() -> VerifiedAccount {
        VerifiedAccount {
            account_id: "10001".into(),
            uid: "123456789".into(),
            revision: "rev-1".into(),
        }
    }

    fn minimal_daily_reply() -> Value {
        json!({"retcode": 0, "message": "OK", "data": {"current_resin": 18, "max_resin": 200}})
    }

    fn minimal_overview_reply() -> Value {
        json!({
            "retcode": 0,
            "message": "OK",
            "data": {
                "role": {"nickname": "望月旅人", "level": 60, "region": "cn_gf01"},
                "stats": {"active_day_number": 1}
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

    /// Redacted header snapshot shared by both game-record endpoints.
    fn sanitized_snapshot(recorded: &Recorded) -> Vec<(String, String)> {
        let mut snapshot: Vec<(String, String)> = recorded
            .headers
            .iter()
            .map(|(name, value)| {
                let shown = if name.eq_ignore_ascii_case("DS") {
                    "[DS]".to_owned()
                } else if name.eq_ignore_ascii_case("x-rpc-device_fp") {
                    "[device_fp]".to_owned()
                } else {
                    value.clone()
                };
                (name.clone(), shown)
            })
            .collect();
        snapshot.sort();
        snapshot
    }

    fn expected_snapshot() -> Vec<(String, String)> {
        let mut expected = vec![
            (
                "accept".to_owned(),
                "application/json, text/plain, */*".to_owned(),
            ),
            ("DS".to_owned(), "[DS]".to_owned()),
            (
                "origin".to_owned(),
                "https://webstatic.mihoyo.com".to_owned(),
            ),
            (
                "referer".to_owned(),
                "https://webstatic.mihoyo.com/".to_owned(),
            ),
            ("user-agent".to_owned(), USER_AGENT.to_owned()),
            (
                "x-requested-with".to_owned(),
                "com.mihoyo.hyperion".to_owned(),
            ),
            ("x-rpc-app_version".to_owned(), "2.102.1".to_owned()),
            ("x-rpc-channel".to_owned(), "miyousheluodi".to_owned()),
            ("x-rpc-client_type".to_owned(), "5".to_owned()),
            ("x-rpc-device_fp".to_owned(), "[device_fp]".to_owned()),
            ("x-rpc-device_id".to_owned(), "device-shared".to_owned()),
            ("x-rpc-device_model".to_owned(), "M2101K9C".to_owned()),
            ("x-rpc-device_name".to_owned(), "Xiaomi M2101K9C".to_owned()),
            ("x-rpc-lang".to_owned(), "zh-cn".to_owned()),
            ("x-rpc-platform".to_owned(), "android".to_owned()),
            ("x-rpc-sys_version".to_owned(), "13".to_owned()),
            ("x-rpc-tool_verison".to_owned(), "v5.0.1-ys".to_owned()),
        ];
        expected.sort();
        expected
    }

    async fn exercise_daily(transport: &MemoryTransport) -> Result<(), String> {
        let client = RecordClient::new();
        let snapshot = fetch_daily_note(&client, transport, daily_request("device-shared"))
            .await
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(snapshot.current_resin, Some(18));
        Ok(())
    }

    async fn exercise_overview(transport: &MemoryTransport) -> Result<(), String> {
        let client = RecordClient::new();
        let cache = fetch_overview(&client, transport, overview_request("device-shared"))
            .await
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(cache.nickname.as_deref(), Some("望月旅人"));
        Ok(())
    }

    fn community_request() -> SignInRequest {
        SignInRequest {
            account: sample_account(),
            grant: CommunityGrant {
                web_cookie: "account_id=10001; cookie_token=secret".into(),
                community_cookie: Some("stuid=10001; stoken=community-secret".into()),
                device_id: "device-shared".into(),
            },
            day: crate::miyoushe::beijing_day(crate::miyoushe::unix_seconds().unwrap_or_default()),
            allow_submission: true,
            auth_guard: AuthGuard::new(|| Ok(true)),
        }
    }

    #[tokio::test]
    #[expect(
        clippy::too_many_lines,
        reason = "one contract test asserts the shared header matrix, DS2, cache reuse and cookie separation for community sign-in"
    )]
    async fn community_sign_in_requests_share_record_client_headers_and_cache_device_fp() {
        let transport = MemoryTransport::new(vec![
            Ok(fp_reply("fpshared1234")),
            Ok(json!({"retcode":0,"data":{"states":[{"mission_id":58,"happened_times":0}]}})),
            Ok(json!({"retcode":0,"message":"OK"})),
            Ok(json!({"retcode":0,"data":{"states":[{"mission_id":58,"is_get_award":true}]}})),
            Ok(
                json!({"retcode":0,"data":{"missions":[{"id":58,"mission_key":"continuous_sign","points":30}]}}),
            ),
            Ok(
                json!({"retcode":0,"data":{"states":[{"mission_id":58,"happened_times":1,"is_get_award":false}]}}),
            ),
        ]);
        let client = RecordClient::new();
        let first = sign_in(&client, &transport, community_request())
            .await
            .unwrap_or_else(|error| panic!("first community sign-in failed: {error:?}"));
        assert_eq!(first.completion, crate::sign_in::Completion::Signed);
        let second = sign_in(
            &client,
            &transport,
            SignInRequest {
                allow_submission: false,
                ..community_request()
            },
        )
        .await
        .unwrap_or_else(|error| panic!("second community sign-in failed: {error:?}"));
        assert_eq!(second.completion, crate::sign_in::Completion::AlreadySigned);

        let requests = transport.requests();
        assert_eq!(requests.len(), 6);
        assert_eq!(
            requests
                .iter()
                .filter(|request| request.url == DEVICE_FP_URL)
                .count(),
            1,
            "device_fp must be cached by the injected RecordClient instance"
        );
        let state = &requests[1];
        assert_eq!(state.method, Method::Get);
        assert!(state.url.starts_with(
            "https://bbs-api.miyoushe.com/apihub/wapi/getUserMissionsState?point_sn=myb"
        ));
        assert_eq!(sanitized_snapshot(state), expected_snapshot());
        assert_eq!(
            state.cookie.as_deref(),
            Some("account_id=10001; cookie_token=secret")
        );
        assert!(
            state
                .headers
                .iter()
                .all(|(key, _)| !key.eq_ignore_ascii_case("cookie"))
        );
        assert!(
            state
                .headers
                .iter()
                .all(|(_, value)| !value.contains("secret"))
        );

        let sign = &requests[2];
        assert_eq!(sign.method, Method::Post);
        assert!(sign.url.ends_with("/apihub/app/api/signIn"));
        assert_eq!(sign.body.as_deref(), Some(r#"{"gids":2}"#));
        let mut sign_shared: Vec<(String, String)> = sanitized_snapshot(sign)
            .into_iter()
            .filter(|(name, _)| {
                !name.eq_ignore_ascii_case("content-type")
                    && !name.eq_ignore_ascii_case("x-rpc-verify_key")
            })
            .collect();
        sign_shared.sort();
        assert_eq!(sign_shared, expected_snapshot());
        assert_eq!(
            header(sign, "content-type"),
            Some("application/json; charset=UTF-8")
        );
        assert_eq!(
            header(sign, "x-rpc-verify_key"),
            Some(crate::miyoushe::APP_ID)
        );
        assert_eq!(
            sign.cookie.as_deref(),
            Some("stuid=10001; stoken=community-secret")
        );
        assert_eq!(header(sign, "x-rpc-device_fp"), Some("fpshared1234"));
        assert_eq!(header(sign, "x-rpc-app_version"), Some("2.102.1"));
        assert_eq!(header(sign, "x-rpc-tool_verison"), Some("v5.0.1-ys"));
        assert!(header(sign, "user-agent").is_some_and(|ua| ua.ends_with("miHoYoBBS/2.102.1")));
        let ds = header(sign, "DS").unwrap_or_default();
        let parts: Vec<&str> = ds.split(',').collect();
        assert_eq!(parts.len(), 3);
        let expected = format!(
            "{:x}",
            md5::compute(format!(
                "salt={}&t={}&r={}&b={{\"gids\":2}}&q=",
                crate::miyoushe::SIGN_IN_SALT,
                parts[0],
                parts[1]
            ))
        );
        assert_eq!(parts[2], expected);

        for request in &requests[3..] {
            assert_eq!(header(request, "x-rpc-device_fp"), Some("fpshared1234"));
            assert_eq!(header(request, "x-rpc-app_version"), Some("2.102.1"));
            assert_eq!(sanitized_snapshot(request), expected_snapshot());
        }
    }

    #[tokio::test]
    async fn all_game_record_endpoints_share_the_same_header_and_version_contract() {
        let cases = [
            (
                "dailyNote",
                "/game_record/app/genshin/api/dailyNote",
                minimal_daily_reply(),
            ),
            (
                "index",
                "/game_record/app/genshin/api/index",
                minimal_overview_reply(),
            ),
        ];
        for (name, path, reply) in cases {
            let transport = MemoryTransport::new(vec![Ok(fp_reply("fpshared1234")), Ok(reply)]);
            let outcome = match name {
                "dailyNote" => exercise_daily(&transport).await,
                "index" => exercise_overview(&transport).await,
                other => panic!("unexpected endpoint case {other}"),
            };
            outcome.unwrap_or_else(|error| panic!("{name}: {error}"));
            let requests = transport.requests();
            assert_eq!(requests.len(), 2, "{name}");
            assert_eq!(requests[0].url, DEVICE_FP_URL, "{name}");
            let record = &requests[1];
            assert_eq!(record.method, Method::Get, "{name}");
            assert!(
                record
                    .url
                    .starts_with(&format!("{HOST}{path}?role_id=123456789&server=cn_gf01")),
                "{name}: {}",
                record.url
            );
            assert_eq!(
                sanitized_snapshot(record),
                expected_snapshot(),
                "{name} header mismatch"
            );
            assert_eq!(header(record, "x-rpc-app_version"), Some("2.102.1"));
            assert_eq!(header(record, "x-rpc-tool_verison"), Some("v5.0.1-ys"));
            assert!(
                header(record, "user-agent").is_some_and(|ua| ua.ends_with("miHoYoBBS/2.102.1"))
            );
            assert!(
                record
                    .headers
                    .iter()
                    .all(|(key, _)| !key.eq_ignore_ascii_case("cookie")),
                "{name}: cookie must stay outside public headers"
            );
            assert!(
                record
                    .headers
                    .iter()
                    .all(|(_, value)| !value.contains("secret")),
                "{name}: cookie leaked into headers"
            );
            let ds = header(record, "DS").unwrap_or_default();
            let parts: Vec<&str> = ds.split(',').collect();
            assert_eq!(parts.len(), 3, "{name}");
            let expected = format!(
                "{:x}",
                md5::compute(format!(
                    "salt={}&t={}&r={}&b=&q=role_id=123456789&server=cn_gf01",
                    crate::miyoushe::BINDING_SALT,
                    parts[0],
                    parts[1]
                ))
            );
            assert_eq!(parts[2], expected, "{name}");
        }
    }

    #[tokio::test]
    async fn fingerprint_cache_is_scoped_to_one_record_client() {
        let first_transport = MemoryTransport::new(vec![
            Ok(fp_reply("fpfirst12345")),
            Ok(minimal_daily_reply()),
            Ok(minimal_daily_reply()),
        ]);
        let client = RecordClient::new();
        for _ in 0..2 {
            fetch_daily_note(&client, &first_transport, daily_request("device-shared"))
                .await
                .unwrap_or_else(|error| panic!("unexpected failure: {error:?}"));
        }
        let first_requests = first_transport.requests();
        assert_eq!(
            first_requests
                .iter()
                .filter(|request| request.url == DEVICE_FP_URL)
                .count(),
            1
        );
        assert_eq!(
            header(&first_requests[1], "x-rpc-device_fp"),
            Some("fpfirst12345")
        );
        assert_eq!(
            header(&first_requests[2], "x-rpc-device_fp"),
            Some("fpfirst12345")
        );

        // A separate client with the same device id must resolve its own fingerprint.
        let second_transport = MemoryTransport::new(vec![
            Ok(fp_reply("fpsecond1234")),
            Ok(minimal_overview_reply()),
        ]);
        let second_client = RecordClient::new();
        fetch_overview(
            &second_client,
            &second_transport,
            overview_request("device-shared"),
        )
        .await
        .unwrap_or_else(|error| panic!("unexpected failure: {error:?}"));
        let second_requests = second_transport.requests();
        assert_eq!(second_requests.len(), 2);
        assert_eq!(second_requests[0].url, DEVICE_FP_URL);
        assert_eq!(
            header(&second_requests[1], "x-rpc-device_fp"),
            Some("fpsecond1234")
        );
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
    async fn shared_failure_translation_never_exposes_cookie_or_fingerprint() {
        let copy = RecordCopy {
            label: "米游社实时便签",
            connect: "米游社实时便签服务",
            timeout: "连接米游社实时便签",
        };
        let message = RecordFailure::Network.translate(&copy);
        assert_eq!(message, "无法连接米游社实时便签服务，请重试");
        for failure in [
            RecordFailure::Authorization,
            RecordFailure::Verification(5003),
            RecordFailure::Timeout,
            RecordFailure::Rejected(10102),
            RecordFailure::Network,
            RecordFailure::Http(503),
            RecordFailure::TooLarge,
            RecordFailure::Format,
            RecordFailure::Clock,
        ] {
            let message = failure.translate(&copy);
            assert!(!message.contains("secret"), "{message}");
            assert!(!message.contains("fpshared"), "{message}");
            assert!(!message.contains("account_id"), "{message}");
        }
    }

    #[cfg(target_os = "windows")]
    #[tokio::test]
    async fn loopback_client_transports_shared_headers_for_both_record_paths() {
        use crate::miyoushe::Client;

        for (name, path) in [
            ("dailyNote", "/game_record/app/genshin/api/dailyNote"),
            ("index", "/game_record/app/genshin/api/index"),
        ] {
            let listener = StdTcpListener::bind(("127.0.0.1", 0))
                .unwrap_or_else(|error| panic!("{name}: bind failed: {error}"));
            let address = listener
                .local_addr()
                .unwrap_or_else(|error| panic!("{name}: addr failed: {error}"));
            let captured = Arc::new(StdMutex::new(String::new()));
            let writer = Arc::clone(&captured);
            let server = std::thread::spawn(move || {
                let Ok((mut socket, _)) = listener.accept() else {
                    return;
                };
                socket.set_read_timeout(Some(Duration::from_secs(5))).ok();
                let mut raw = Vec::new();
                let mut buffer = [0_u8; 1024];
                while !raw.windows(4).any(|window| window == b"\r\n\r\n") {
                    match socket.read(&mut buffer) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => raw.extend_from_slice(&buffer[..read]),
                    }
                }
                if let Ok(mut guard) = writer.lock() {
                    *guard = String::from_utf8_lossy(&raw).into_owned();
                }
                let body = br#"{"retcode":0,"message":"OK","data":{}}"#;
                let _ = std::io::Write::write_all(
                    &mut socket,
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                    .as_bytes(),
                );
                let _ = std::io::Write::write_all(&mut socket, body);
            });
            let client = RecordClient::new();
            let transport = Client::new().unwrap_or_else(|error| panic!("{name}: {error:?}"));
            let base = format!("http://{address}");
            let reply = client
                .send(
                    &transport,
                    &base,
                    RecordRequest {
                        path,
                        uid: "123456789",
                        cookie: "account_id=10001; cookie_token=secret",
                        device_id: "device-shared",
                    },
                    Some("fpshared1234"),
                )
                .await
                .unwrap_or_else(|error| panic!("{name}: unexpected failure: {error:?}"));
            assert_eq!(reply["retcode"], 0, "{name}");
            server
                .join()
                .unwrap_or_else(|_| panic!("{name}: loopback server panicked"));
            let raw = captured.lock().map_or_default(|guard| guard.clone());
            assert!(raw.starts_with(&format!("GET {path}?")), "{name}: {raw}");
            assert!(raw.contains("x-rpc-app_version: 2.102.1"), "{name}");
            assert!(raw.contains("x-rpc-tool_verison: v5.0.1-ys"), "{name}");
            assert!(raw.contains("x-rpc-device_fp: fpshared1234"), "{name}");
            assert!(raw.contains("x-rpc-device_id: device-shared"), "{name}");
            assert!(raw.contains("role_id=123456789&server=cn_gf01"), "{name}");
            assert!(raw.contains("miHoYoBBS/2.102.1"), "{name}");
            assert!(
                raw.contains("account_id=10001; cookie_token=secret"),
                "{name}"
            );
        }
    }

    #[cfg(target_os = "windows")]
    #[tokio::test]
    #[expect(
        clippy::too_many_lines,
        reason = "one loopback contract test checks both community GET and POST raw header matrices"
    )]
    async fn loopback_client_transports_shared_headers_for_community_requests() {
        use crate::miyoushe::Client;

        let cases = [
            (
                "state",
                Method::Get,
                "/apihub/wapi/getUserMissionsState",
                "point_sn=myb",
                crate::miyoushe::BINDING_SALT,
                None,
                false,
            ),
            (
                "signIn",
                Method::Post,
                "/apihub/app/api/signIn",
                "",
                crate::miyoushe::SIGN_IN_SALT,
                Some(r#"{"gids":2}"#),
                true,
            ),
        ];
        for (name, method, path, query, salt, body, app_json) in cases {
            let listener = StdTcpListener::bind(("127.0.0.1", 0))
                .unwrap_or_else(|error| panic!("{name}: bind failed: {error}"));
            let address = listener
                .local_addr()
                .unwrap_or_else(|error| panic!("{name}: addr failed: {error}"));
            let captured = Arc::new(StdMutex::new(String::new()));
            let writer = Arc::clone(&captured);
            let server = std::thread::spawn(move || {
                let Ok((mut socket, _)) = listener.accept() else {
                    return;
                };
                socket.set_read_timeout(Some(Duration::from_secs(5))).ok();
                let mut raw = Vec::new();
                let mut buffer = [0_u8; 1024];
                while !raw.windows(4).any(|window| window == b"\r\n\r\n") {
                    match socket.read(&mut buffer) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => raw.extend_from_slice(&buffer[..read]),
                    }
                }
                if let Ok(mut guard) = writer.lock() {
                    *guard = String::from_utf8_lossy(&raw).into_owned();
                }
                let body = br#"{"retcode":0,"message":"OK","data":{}}"#;
                let _ = std::io::Write::write_all(
                    &mut socket,
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                    .as_bytes(),
                );
                let _ = std::io::Write::write_all(&mut socket, body);
            });
            let client = RecordClient::new();
            let transport = Client::new().unwrap_or_else(|error| panic!("{name}: {error:?}"));
            let base = format!("http://{address}");
            let reply = client
                .send_community(
                    &transport,
                    &base,
                    CommunityRequest {
                        method,
                        path,
                        query,
                        salt,
                        body,
                        cookie: Some("account_id=10001; cookie_token=secret"),
                        device_id: "device-shared",
                        app_json,
                    },
                    Some("fpshared1234"),
                )
                .await
                .unwrap_or_else(|error| panic!("{name}: unexpected failure: {error:?}"));
            assert_eq!(reply["retcode"], 0, "{name}");
            server
                .join()
                .unwrap_or_else(|_| panic!("{name}: loopback server panicked"));
            let raw = captured.lock().map_or_default(|guard| guard.clone());
            let method_name = if matches!(method, Method::Get) {
                "GET"
            } else {
                "POST"
            };
            assert!(
                raw.starts_with(&format!("{method_name} {path}")),
                "{name}: {raw}"
            );
            if !query.is_empty() {
                assert!(
                    raw.starts_with(&format!("GET {path}?{query}")),
                    "{name}: {raw}"
                );
            }
            assert!(raw.contains("x-rpc-app_version: 2.102.1"), "{name}");
            assert!(raw.contains("x-rpc-tool_verison: v5.0.1-ys"), "{name}");
            assert!(raw.contains("x-rpc-device_fp: fpshared1234"), "{name}");
            assert!(raw.contains("x-rpc-device_id: device-shared"), "{name}");
            assert!(raw.to_ascii_lowercase().contains("ds: "), "{name}: {raw}");
            assert!(raw.contains("miHoYoBBS/2.102.1"), "{name}");
            assert!(
                raw.contains("account_id=10001; cookie_token=secret"),
                "{name}"
            );
            if app_json {
                assert!(
                    raw.contains("content-type: application/json; charset=UTF-8"),
                    "{name}: {raw}"
                );
                assert!(
                    raw.contains("x-rpc-verify_key: bll8iq97cem8"),
                    "{name}: {raw}"
                );
            }
        }
    }

    #[test]
    fn record_endpoint_modules_do_not_define_duplicate_headers_or_global_caches() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/miyoushe");
        let entries = std::fs::read_dir(&root)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", root.display()));
        let mut checked = 0_usize;
        for entry in entries {
            let entry = entry.unwrap_or_else(|error| panic!("dir entry: {error}"));
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                continue;
            }
            let file = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if file == "record_client.rs" || file == "mod.rs" || file == "test_transport.rs" {
                continue;
            }
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
            assert!(
                !source.contains("OnceLock"),
                "{file}: game-record/protocol submodules must not add process-wide OnceLock caches"
            );
            let is_record_endpoint = file == "daily_note.rs"
                || file == "game_record.rs"
                || file == "community_sign_in.rs"
                || source.contains("/game_record/");
            if !is_record_endpoint {
                continue;
            }
            checked += 1;
            for forbidden in [
                "APP_VERSION",
                "USER_AGENT",
                "x-rpc-app_version",
                "x-rpc-tool_verison",
                "x-rpc-client_type",
                "x-rpc-verify_key",
                "miHoYoBBS",
                "2.102.1",
                "2.106.2",
                "2.71.1",
                "okhttp/4.9.3",
                "HOST",
            ] {
                assert!(
                    !source.contains(forbidden),
                    "{file}: record endpoint must reuse RecordClient instead of defining `{forbidden}`"
                );
            }
        }
        assert!(
            checked >= 3,
            "expected daily_note, game_record and community_sign_in endpoints"
        );
    }
}
