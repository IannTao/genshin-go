//! Shared `MiYouShe` transport, DS2 signing, and reply classification.
//!
//! Protocol modules keep their endpoint paths and user-facing text; this module owns the
//! common HTTP client, cookie handling, bounded JSON reads, retcode/risk-control rules,
//! and the Passport SDK response adapter.

use azure_core::http::Response as SdkResponse;
use reqwest::{Client as HttpClient, RequestBuilder, Response, StatusCode, header};
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uigf_mihoyo::ds::{DsGeneration, DsSigningOptions};

/// `MiYouShe` application identifier shared by Passport and risk-control headers.
pub(crate) const APP_ID: &str = "bll8iq97cem8";

/// Binding endpoint salt used by the game UID lookup.
pub(crate) const BINDING_SALT: &str = "xV8v4Qu54lUKrEYFZkJhB8cuOh9Asafs";

/// Community sign-in salt used by the submission endpoint.
pub(crate) const SIGN_IN_SALT: &str = "t0qEgfub6cvueAPgR5m9aQWWVciEer7v";

/// Classifies a failed `MiYouShe` exchange without choosing user-facing text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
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
pub(crate) enum Outcome {
    /// The service accepted the request.
    Success,
    /// The service rejected the request with a non-zero code.
    Rejected(i64),
}

/// HTTP client configured for credentialed `MiYouShe` exchanges.
pub(crate) struct Client {
    inner: HttpClient,
}

impl Client {
    /// Builds a client that disables redirects and retries and applies `timeout` per request.
    pub(crate) fn new(timeout: Duration) -> Result<Self, Failure> {
        HttpClient::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(timeout)
            .build()
            .map(|inner| Self { inner })
            .map_err(|_| Failure::Client)
    }

    /// Starts a GET request with this client.
    pub(crate) fn get(&self, url: &str) -> RequestBuilder {
        self.inner.get(url)
    }

    /// Starts a POST request with this client.
    pub(crate) fn post(&self, url: &str) -> RequestBuilder {
        self.inner.post(url)
    }

    /// Sends a request with an optional sensitive Cookie header and reads bounded JSON.
    pub(crate) async fn send_json(
        &self,
        mut request: RequestBuilder,
        cookie: Option<&str>,
        limit: usize,
    ) -> Result<Value, Failure> {
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie_header(cookie)?);
        }
        let mut reply = request.send().await.map_err(|error| transport(&error))?;
        match reply.status() {
            StatusCode::UNAUTHORIZED => return Err(Failure::Authorization),
            status if !status.is_success() => return Err(Failure::Http(status.as_u16())),
            _ => {}
        }
        read_json(&mut reply, limit).await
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
pub(crate) fn sdk_json<T>(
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
pub(crate) const fn is_timeout_status(status: u16) -> bool {
    matches!(status, 408 | 504)
}

/// Reads the current Unix time, or `None` when the system clock predates the epoch.
pub(crate) fn unix_seconds() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|elapsed| elapsed.as_secs())
}

/// Converts Unix seconds to the Beijing calendar day (UTC+08:00).
pub(crate) const fn beijing_day(seconds: u64) -> u64 {
    (seconds + 8 * 3600) / 86_400
}

/// Reads the numeric `retcode` shared by `MiYouShe` JSON replies.
pub(crate) fn retcode(value: &Value) -> Result<i64, Failure> {
    value["retcode"].as_i64().ok_or(Failure::MissingCode)
}

/// Applies the shared authorization and risk-control rules to a JSON reply.
pub(crate) fn classify(value: &Value) -> Result<Outcome, Failure> {
    let code = retcode(value)?;
    let message = value["message"].as_str().unwrap_or_default();
    let verification = message.contains("验证码") || message.contains("人机验证");
    Ok(match code {
        0 => Outcome::Success,
        -100 => return Err(Failure::Authorization),
        1034 => return Err(Failure::Verification(1034)),
        code if verification => return Err(Failure::Verification(code)),
        code => Outcome::Rejected(code),
    })
}

/// Creates the DS2 header for a dynamic-secret protected endpoint.
pub(crate) fn ds2(salt: &str, timestamp: u64, body: &str, query: &str) -> Result<String, Failure> {
    uigf_mihoyo::ds::create_header(
        &DsSigningOptions::new(salt, DsGeneration::V2)
            .with_timestamp(timestamp)
            .with_body(body)
            .with_query(query),
    )
    .map_err(|_| Failure::Signing)
}

/// Creates the DS1 header used by the legacy game sign-in activity endpoints.
pub(crate) fn ds1(salt: &str, timestamp: u64) -> Result<String, Failure> {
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
            classify(&json!({"retcode": 1034})),
            Err(Failure::Verification(1034))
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
            classify(&json!({"retcode": -1, "message": "当前人数过多"})),
            Ok(Outcome::Rejected(-1))
        );
        assert_eq!(classify(&json!({"data": null})), Err(Failure::MissingCode));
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
    fn builds_a_client_for_supported_timeouts() {
        assert!(Client::new(Duration::from_secs(1)).is_ok());
    }
}
