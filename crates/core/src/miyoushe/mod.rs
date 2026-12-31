//! Shared `MiYouShe` transport, DS2 signing, and reply classification.
//!
//! Protocol modules keep their endpoint paths and user-facing text; this module owns the
//! common HTTP client, cookie handling, bounded JSON reads, retcode/risk-control rules,
//! and the Passport SDK response adapter.

#[doc(hidden)]
pub mod community_sign_in;
#[doc(hidden)]
pub mod daily_note;
#[doc(hidden)]
pub mod game_record;
#[doc(hidden)]
pub mod game_sign_in;
#[doc(hidden)]
pub mod materials;
pub mod record_client;
#[doc(hidden)]
pub mod sign_in;
#[cfg(test)]
pub(crate) mod test_transport;

use azure_core::http::Response as SdkResponse;
use reqwest::{Client as HttpClient, Response, StatusCode, header};
use serde_json::Value;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uigf_mihoyo::ds::{DsGeneration, DsSigningOptions};

/// `MiYouShe` application identifier shared by Passport and risk-control headers.
pub const APP_ID: &str = "bll8iq97cem8";

/// Binding endpoint salt used by the game UID lookup.
pub const BINDING_SALT: &str = "xV8v4Qu54lUKrEYFZkJhB8cuOh9Asafs";

/// Community sign-in salt used by the submission endpoint.
pub const SIGN_IN_SALT: &str = "t0qEgfub6cvueAPgR5m9aQWWVciEer7v";

/// Classifies a failed `MiYouShe` exchange without choosing user-facing text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The HTTP client could not be initialized.
    Client,
    /// The request exceeded the configured timeout.
    Timeout,
    /// The transport could not reach the remote service.
    Network,
    /// The service returned a non-success HTTP status.
    Http(u16),
    /// A Cookie header value was malformed.
    Cookie,
    /// The reply exceeded the caller's size limit.
    TooLarge,
    /// The reply was not valid JSON.
    Format,
    /// The reply did not contain a numeric `retcode`.
    MissingCode,
    /// The saved authorization is no longer accepted.
    Authorization,
    /// The service requires manual risk-control verification.
    Verification(i64),
    /// A DS2 signature could not be created.
    Signing,
}

/// Result of the shared retcode and risk-control rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The service accepted the request.
    Success,
    /// The service rejected the request with a non-zero code.
    Rejected(i64),
}

/// HTTP method used by one protocol request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// A GET request without a body.
    Get,
    /// A POST request that may carry a JSON body.
    Post,
}

/// One credentialed request sent through a [`Transport`].
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// Selects the HTTP method.
    pub method: Method,
    /// Contains the absolute endpoint URL.
    pub url: &'a str,
    /// Contains the protocol headers; the Cookie header is attached separately.
    pub headers: &'a [(&'a str, &'a str)],
    /// Contains an optional request body.
    pub body: Option<&'a str>,
    /// Contains the sensitive Cookie header value for authorized endpoints.
    pub cookie: Option<&'a str>,
    /// Bounds how long the request may take.
    pub timeout: Duration,
    /// Bounds the reply size in bytes.
    pub limit: usize,
}

/// Sends protocol requests and returns their bounded JSON replies.
///
/// Production uses [`Client`]; tests substitute an in-memory adapter so multi-step
/// protocol orchestration runs without network access.
#[async_trait::async_trait]
pub trait Transport: Send + Sync {
    /// Sends one request and reads its bounded JSON reply.
    async fn send(&self, request: Request<'_>) -> Result<Value, Failure>;
}

/// HTTP client configured for credentialed `MiYouShe` exchanges.
pub struct Client {
    inner: HttpClient,
}

impl Client {
    /// Builds a client that disables redirects and retries.
    pub fn new() -> Result<Self, Failure> {
        HttpClient::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map(|inner| Self { inner })
            .map_err(|_| Failure::Client)
    }

    /// Returns the process-wide client shared by every `MiYouShe` adapter.
    pub fn shared() -> Result<&'static Self, Failure> {
        static CLIENT: OnceLock<Result<Client, Failure>> = OnceLock::new();
        CLIENT
            .get_or_init(Client::new)
            .as_ref()
            .map_err(Clone::clone)
    }
}

#[async_trait::async_trait]
impl Transport for Client {
    async fn send(&self, request: Request<'_>) -> Result<Value, Failure> {
        let mut builder = match request.method {
            Method::Get => self.inner.get(request.url),
            Method::Post => self.inner.post(request.url),
        };
        builder = builder.timeout(request.timeout);
        for (name, value) in request.headers {
            builder = builder.header(*name, *value);
        }
        if let Some(cookie) = request.cookie {
            builder = builder.header(header::COOKIE, cookie_header(cookie)?);
        }
        if let Some(body) = request.body {
            builder = builder.body(body.to_owned());
        }
        let mut reply = builder.send().await.map_err(|error| transport(&error))?;
        match reply.status() {
            StatusCode::UNAUTHORIZED => return Err(Failure::Authorization),
            status if !status.is_success() => return Err(Failure::Http(status.as_u16())),
            _ => {}
        }
        read_json(&mut reply, request.limit).await
    }
}

/// Creates a sensitive Cookie header value or reports a malformed credential.
fn cookie_header(cookie: &str) -> Result<header::HeaderValue, Failure> {
    let mut value = header::HeaderValue::from_str(cookie).map_err(|_| Failure::Cookie)?;
    value.set_sensitive(true);
    Ok(value)
}

/// Maps a reqwest transport error to the shared timeout or network category.
fn transport(error: &reqwest::Error) -> Failure {
    if error.is_timeout() {
        Failure::Timeout
    } else {
        Failure::Network
    }
}

/// Reads a chunked JSON reply without buffering more than `limit` bytes.
async fn read_json(reply: &mut Response, limit: usize) -> Result<Value, Failure> {
    let mut bytes = Vec::new();
    while let Some(chunk) = reply.chunk().await.map_err(|error| transport(&error))? {
        if bytes.len() + chunk.len() > limit {
            return Err(Failure::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| Failure::Format)
}

/// Reads a bounded JSON body returned by the generated Passport SDK.
pub fn sdk_json<T>(
    result: azure_core::Result<SdkResponse<T>>,
    limit: usize,
) -> Result<(u16, Value), Failure> {
    let reply = result.map_err(|_| Failure::Network)?;
    let status = u16::from(reply.status());
    let body = reply.into_body();
    let bytes = body.as_ref();
    if bytes.len() > limit {
        return Err(Failure::TooLarge);
    }
    let value = serde_json::from_slice(bytes).map_err(|_| Failure::Format)?;
    Ok((status, value))
}

/// Reports whether an HTTP status is a gateway timeout that callers treat as a retryable timeout.
pub const fn is_timeout_status(status: u16) -> bool {
    matches!(status, 408 | 504)
}

/// Reads the current Unix time, or `None` when the system clock predates the epoch.
pub fn unix_seconds() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|elapsed| elapsed.as_secs())
}

/// Converts Unix seconds to the Beijing calendar day (UTC+08:00).
pub const fn beijing_day(seconds: u64) -> u64 {
    (seconds + 8 * 3600) / 86_400
}

/// Reads the numeric `retcode` shared by `MiYouShe` JSON replies.
pub fn retcode(value: &Value) -> Result<i64, Failure> {
    value["retcode"].as_i64().ok_or(Failure::MissingCode)
}

/// Reports whether a `MiYouShe` retcode requires risk-control verification.
pub const fn is_verification_code(code: i64) -> bool {
    matches!(code, 1034 | 5003 | 10035 | 10041)
}

/// Reports whether a `MiYouShe` retcode means the saved authorization expired.
pub const fn is_authorization_code(code: i64) -> bool {
    matches!(code, -100 | 10001)
}

/// Reads the risk-control marker carried by a reply, if the service raised one.
fn risk_code(value: &Value) -> Option<i64> {
    let data = &value["data"];
    let gt_result = &data["gt_result"];
    let marker = |field: &Value| -> Option<i64> {
        if let Some(code) = field.as_i64() {
            return (code != 0).then_some(code);
        }
        if let Some(text) = field.as_str() {
            return (!text.is_empty() && text != "0").then_some(1034);
        }
        (field.as_bool() == Some(true)).then_some(1034)
    };
    marker(&data["risk_code"])
        .or_else(|| marker(&value["risk_code"]))
        .or_else(|| marker(&data["is_risk"]))
        .or_else(|| marker(&gt_result["risk_code"]))
        .or_else(|| marker(&gt_result["is_risk"]))
        .or_else(|| marker(&gt_result["captcha"]))
        .or_else(|| marker(&gt_result["gt"]))
        .or_else(|| marker(&gt_result["challenge"]))
        .or_else(|| marker(&data["captcha"]))
        .or_else(|| marker(&value["captcha"]))
        .or_else(|| marker(&data["gt"]))
        .or_else(|| marker(&data["challenge"]))
}

/// Reports whether a reply carries a risk-control or captcha marker.
pub fn has_risk_marker(value: &Value) -> bool {
    risk_code(value).is_some()
}

/// Applies the shared authorization and risk-control rules to a JSON reply.
pub fn classify(value: &Value) -> Result<Outcome, Failure> {
    let code = retcode(value)?;
    if let Some(risk) = risk_code(value) {
        let reported = if is_verification_code(code) {
            code
        } else {
            risk
        };
        return Err(Failure::Verification(reported));
    }
    let message = value["message"].as_str().unwrap_or_default();
    let verification = message.contains("验证码")
        || message.contains("人机验证")
        || message.contains("安全验证")
        || message.contains("完成验证")
        || message.contains("安全校验")
        || message.contains("滑块验证")
        || message.contains("行为验证")
        || message.contains("风控");
    Ok(match code {
        0 => Outcome::Success,
        code if is_authorization_code(code) => return Err(Failure::Authorization),
        code if is_verification_code(code) => return Err(Failure::Verification(code)),
        code if verification => return Err(Failure::Verification(code)),
        code => Outcome::Rejected(code),
    })
}

/// Detects the message phrase that sign-in endpoints use for an already completed day.
pub fn already_signed(value: &Value) -> bool {
    value["message"].as_str().is_some_and(|message| {
        [
            "已签到",
            "已经签到",
            "请勿重复签到",
            "重复打卡",
            "请勿重复打卡",
            "已经打卡",
        ]
        .iter()
        .any(|phrase| message.contains(phrase))
    })
}

/// Creates the DS2 header for a dynamic-secret protected endpoint.
pub fn ds2(salt: &str, timestamp: u64, body: &str, query: &str) -> Result<String, Failure> {
    uigf_mihoyo::ds::create_header(
        &DsSigningOptions::new(salt, DsGeneration::V2)
            .with_timestamp(timestamp)
            .with_body(body)
            .with_query(query),
    )
    .map_err(|_| Failure::Signing)
}

/// Creates the DS1 header used by the legacy game sign-in activity endpoints.
pub fn ds1(salt: &str, timestamp: u64) -> Result<String, Failure> {
    uigf_mihoyo::ds::create_header(
        &DsSigningOptions::new(salt, DsGeneration::V1).with_timestamp(timestamp),
    )
    .map_err(|_| Failure::Signing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn classifies_authorization_risk_control_and_rejections() {
        assert_eq!(classify(&json!({"retcode": 0})), Ok(Outcome::Success));
        assert_eq!(
            classify(&json!({"retcode": -100})),
            Err(Failure::Authorization)
        );
        assert_eq!(
            classify(&json!({"retcode": 10001, "message": "Please login"})),
            Err(Failure::Authorization)
        );
        assert_eq!(
            classify(&json!({"retcode": 1034})),
            Err(Failure::Verification(1034))
        );
        assert_eq!(
            classify(&json!({"retcode": 5003, "message": "", "data": null})),
            Err(Failure::Verification(5003))
        );
        assert_eq!(
            classify(&json!({"retcode": 10035, "message": "", "data": null})),
            Err(Failure::Verification(10035))
        );
        assert_eq!(
            classify(&json!({"retcode": 10041, "message": "", "data": null})),
            Err(Failure::Verification(10041))
        );
        assert_eq!(
            classify(&json!({
                "retcode": 1034,
                "message": "验证码校验失败",
                "data": {
                    "gt": "captcha-gt",
                    "challenge": "captcha-challenge",
                    "new_captcha": 1
                }
            })),
            Err(Failure::Verification(1034))
        );
        assert_eq!(
            classify(&json!({"retcode": 5003, "data": {"risk_code": 1034}})),
            Err(Failure::Verification(5003))
        );
        assert_eq!(
            classify(&json!({"retcode": -1, "message": "请完成验证码"})),
            Err(Failure::Verification(-1))
        );
        assert_eq!(
            classify(&json!({"retcode": -1, "message": "需要人机验证"})),
            Err(Failure::Verification(-1))
        );
        assert_eq!(
            classify(&json!({"retcode": -1, "message": "账号存在风控"})),
            Err(Failure::Verification(-1))
        );
        assert_eq!(
            classify(&json!({"retcode": -1, "message": "请完成验证后重试"})),
            Err(Failure::Verification(-1))
        );
        assert_eq!(
            classify(&json!({"retcode": -1, "message": "请通过滑块验证"})),
            Err(Failure::Verification(-1))
        );
        assert_eq!(
            classify(&json!({"retcode": -1, "message": "当前人数过多"})),
            Ok(Outcome::Rejected(-1))
        );
        assert_eq!(
            classify(&json!({"retcode": 10102, "message": "Data is not public"})),
            Ok(Outcome::Rejected(10102))
        );
        assert_eq!(
            classify(&json!({"retcode": 10101, "message": "too many accounts"})),
            Ok(Outcome::Rejected(10101))
        );
        assert_eq!(
            classify(&json!({"retcode": -110, "message": "visit too frequently"})),
            Ok(Outcome::Rejected(-110))
        );
        assert_eq!(
            classify(&json!({"retcode": 1028, "message": "visit too frequently"})),
            Ok(Outcome::Rejected(1028))
        );
        assert!(is_verification_code(5003));
        assert!(is_verification_code(10035));
        assert!(is_verification_code(10041));
        assert!(is_verification_code(1034));
        assert!(!is_verification_code(-5003));
        assert!(is_authorization_code(-100));
        assert!(is_authorization_code(10001));
        assert!(!is_authorization_code(-10001));
        assert_eq!(classify(&json!({"data": null})), Err(Failure::MissingCode));
    }

    #[test]
    fn unified_classification_recognizes_risk_markers_for_every_protocol() {
        assert!(has_risk_marker(&json!({"data": {"risk_code": 1034}})));
        assert!(has_risk_marker(&json!({"data": {"is_risk": true}})));
        assert!(has_risk_marker(
            &json!({"data": {"captcha": "请完成验证码"}})
        ));
        assert!(!has_risk_marker(&json!({"data": {"risk_code": 0}})));
        assert!(!has_risk_marker(&json!({"data": null})));
        assert_eq!(
            classify(&json!({"retcode": 0, "data": {"risk_code": 1034}})),
            Err(Failure::Verification(1034))
        );
        assert_eq!(
            classify(&json!({"retcode": 0, "data": {"is_risk": true}})),
            Err(Failure::Verification(1034))
        );
        assert!(has_risk_marker(&json!({
            "data": {
                "gt_result": {
                    "success": 1,
                    "gt": "captcha-gt",
                    "challenge": "captcha-challenge",
                    "new_captcha": 1,
                    "risk_code": 1034
                }
            }
        })));
        assert_eq!(
            classify(&json!({
                "retcode": 0,
                "data": {"gt_result": {"risk_code": 1034, "gt": "captcha-gt"}}
            })),
            Err(Failure::Verification(1034))
        );
    }

    #[test]
    fn detects_the_shared_already_signed_message_phrase() {
        assert!(already_signed(
            &json!({"retcode": -1, "message": "今日已签到"})
        ));
        assert!(already_signed(
            &json!({"retcode": -1, "message": "请勿重复签到"})
        ));
        assert!(already_signed(
            &json!({"retcode": 1008, "message": "打卡失败或重复打卡"})
        ));
        assert!(!already_signed(
            &json!({"retcode": -1, "message": "活动未开始"})
        ));
        assert!(!already_signed(&json!({"retcode": -1})));
    }

    #[test]
    fn signs_ds2_with_v2_payload_and_sorted_query() {
        let timestamp = 1_700_000_000;
        let Ok(header) = ds2(BINDING_SALT, timestamp, "", "b=2&a=1") else {
            panic!("DS2 signing failed");
        };
        let parts: Vec<&str> = header.split(',').collect();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], timestamp.to_string());
        assert!(parts[1].bytes().all(|byte| byte.is_ascii_digit()));
        let expected = format!(
            "{:x}",
            md5::compute(format!(
                "salt={BINDING_SALT}&t={timestamp}&r={}&b=&q=a=1&b=2",
                parts[1]
            ))
        );
        assert_eq!(parts[2], expected);
    }

    #[test]
    fn signs_the_community_body_with_the_sign_in_salt() {
        let timestamp = 1_700_000_000;
        let Ok(header) = ds2(SIGN_IN_SALT, timestamp, r#"{"gids":2}"#, "") else {
            panic!("DS2 signing failed");
        };
        let parts: Vec<&str> = header.split(',').collect();
        let expected = format!(
            "{:x}",
            md5::compute(format!(
                "salt={SIGN_IN_SALT}&t={timestamp}&r={}&b={{\"gids\":2}}&q=",
                parts[1]
            ))
        );
        assert_eq!(parts[2], expected);
    }

    #[test]
    fn signs_ds1_with_a_six_character_nonce() {
        let timestamp = 1_700_000_000;
        let Ok(header) = ds1(BINDING_SALT, timestamp) else {
            panic!("DS1 signing failed");
        };
        let parts: Vec<&str> = header.split(',').collect();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], timestamp.to_string());
        assert_eq!(parts[1].len(), 6);
        assert!(
            parts[1]
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase())
        );
        let expected = format!(
            "{:x}",
            md5::compute(format!("salt={BINDING_SALT}&t={timestamp}&r={}", parts[1]))
        );
        assert_eq!(parts[2], expected);
    }

    #[test]
    fn cookie_headers_are_sensitive_and_reject_invalid_values() {
        let Ok(cookie) = cookie_header("account_id=1; cookie_token=secret") else {
            panic!("valid cookie rejected");
        };
        assert!(cookie.is_sensitive());
        assert_eq!(cookie_header("bad\nvalue"), Err(Failure::Cookie));
    }

    #[test]
    fn treats_gateway_timeouts_as_retryable() {
        assert!(is_timeout_status(408));
        assert!(is_timeout_status(504));
        assert!(!is_timeout_status(500));
    }

    #[test]
    fn builds_a_shared_client_once() {
        assert!(Client::new().is_ok());
        assert!(Client::shared().is_ok());
    }
}
