//! Account authorization service used by the desktop host.
//!
//! The generated Passport SDK endpoints and the shared `MiYouShe` transport are both
//! reached directly from the application runtime. QR creation, polling, UID ownership
//! checks, and authorization checks are plain `async` functions; no nested Tokio
//! runtime or blocking worker bridge is involved.

use crate::miyoushe::{self, APP_ID, Method, Request, Transport};
use crate::model::{Authorization, QrSession, QrStatus, VerifiedRoleInfo};
use azure_core::http::{
    Context,
    policies::{Policy, PolicyResult},
};
use serde_json::Value;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use uigf_mihoyo::{
    PassportClient, PassportClientOptions,
    models::{JsonObject, QrLoginCreateRequest, QrLoginStatusRequest},
    v4::PassportV4Client,
};

const PASSPORT: &str = "https://passport-api.mihoyo.com";
const PASSPORT_V4: &str = "https://passport-api-v4.mihoyo.com";
const EXCHANGE: &str = "https://passport-api.mihoyo.com/account/ma-cn-session/app/exchange";
const ROLE_ORIGIN: &str = "https://api-takumi.mihoyo.com";
const ROLE_QUERY: &str = "game_biz=hk4e_cn";
const SERVICE_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_REPLY_BYTES: usize = 64 * 1024;

/// Passport exchange salt used to sign the token exchange payload.
const EXCHANGE_SALT: &str = "JwYDpKvLj6MrMqqYU6jTKF17KNO2PXoS";
const TOKEN_STOKEN: i64 = 1;
const TOKEN_LTOKEN: i64 = 2;
const TOKEN_COOKIE: i64 = 4;

/// The HTTP status and bounded JSON body returned by one Passport SDK call.
type Reply = Result<(u16, Value), String>;

#[derive(Debug)]
struct PassportHeaders(String);

#[async_trait::async_trait]
impl Policy for PassportHeaders {
    async fn send(
        &self,
        ctx: &Context,
        request: &mut azure_core::http::Request,
        next: &[Arc<dyn Policy>],
    ) -> PolicyResult {
        request.insert_header("x-rpc-app_id", APP_ID);
        request.insert_header("x-rpc-device_id", self.0.clone());
        request.insert_header("x-rpc-client_type", "3");
        request.insert_header("x-rpc-game_biz", "bbs_cn");
        next[0].send(ctx, request, &next[1..]).await
    }
}

/// Narrow seam over the generated Passport SDK endpoints.
///
/// Production uses [`SdkPassport`]; tests substitute scripted replies so QR creation,
/// polling, and token exchange run as one multi-step protocol without network access.
#[async_trait::async_trait]
trait Passport {
    /// Creates a QR login session on the Passport service.
    async fn create(&self, device: &str) -> Reply;
    /// Reads the current Passport state of a QR login session.
    async fn status(&self, qr: &QrSession) -> Reply;
    /// Verifies the saved `LToken` with the Passport v4 session endpoint.
    async fn verify_ltoken(&self, cookie: &str) -> Reply;
    /// Verifies the saved cookie token with the Passport web session endpoint.
    async fn verify_cookie_token(&self, device: &str, cookie: &str) -> Reply;
}

/// Production Passport adapter over the generated SDK.
struct SdkPassport;

fn client(device: &str) -> Result<PassportClient, String> {
    let mut options = PassportClientOptions::default();
    options
        .client_options
        .per_call_policies
        .push(Arc::new(PassportHeaders(device.into())));
    PassportClient::with_no_credential(PASSPORT, Some(options))
        .map_err(|_| "无法初始化米游社服务".into())
}

#[async_trait::async_trait]
impl Passport for SdkPassport {
    async fn create(&self, device: &str) -> Reply {
        let client = client(device)?.get_passport_qr_login_api_client();
        let body = QrLoginCreateRequest {
            app_id: Some(APP_ID.into()),
            device: Some(device.into()),
            ..Default::default()
        };
        response(
            client
                .create(body.try_into().map_err(|_| "无法创建扫码请求")?, None)
                .await,
        )
    }

    async fn status(&self, qr: &QrSession) -> Reply {
        let passport = client(&qr.device)?;
        let body = QrLoginStatusRequest {
            app_id: Some(APP_ID.into()),
            device: Some(qr.device.clone()),
            ticket: Some(qr.ticket.clone()),
            ..Default::default()
        };
        response(
            passport
                .get_passport_qr_login_api_client()
                .get_status(body.try_into().map_err(|_| "无法创建扫码请求")?, None)
                .await,
        )
    }

    async fn verify_ltoken(&self, cookie: &str) -> Reply {
        let v4 = PassportV4Client::with_no_credential(PASSPORT_V4, None)
            .map_err(|_| "无法初始化授权检查")?;
        let body = JsonObject::default()
            .try_into()
            .map_err(|_| "无法创建授权检查请求")?;
        response(
            v4.get_passport_v4_session_api_client()
                .verify_l_token(cookie.to_owned(), body, None)
                .await,
        )
    }

    async fn verify_cookie_token(&self, device: &str, cookie: &str) -> Reply {
        response(
            client(device)?
                .get_passport_web_session_api_client()
                .verify_cookie_token(cookie.to_owned(), None)
                .await,
        )
    }
}

/// Returns the shared transport or a Passport-specific initialization error.
fn shared_transport() -> Result<&'static miyoushe::Client, String> {
    miyoushe::Client::shared().map_err(|failure| exchange_failure(&failure))
}

/// Bounds one public authorization call with the shared service timeout.
async fn within<T>(future: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    tokio::time::timeout(SERVICE_TIMEOUT, future)
        .await
        .map_err(|_| "米游社服务超时，请重试".to_owned())?
}

fn response<T>(
    result: azure_core::Result<azure_core::http::Response<T>>,
) -> Result<(u16, Value), String> {
    miyoushe::sdk_json(result, MAX_REPLY_BYTES).map_err(|failure| match failure {
        miyoushe::Failure::Network => "网络失败：无法连接米游社服务，请重试".into(),
        miyoushe::Failure::TooLarge => "米游社响应过大".into(),
        _ => "米游社响应格式异常".into(),
    })
}

fn success(value: &Value) -> Result<(), String> {
    match code(value)? {
        0 => Ok(()),
        n => Err(format!("米游社服务失败（服务代码 {n}）")),
    }
}
fn code(value: &Value) -> Result<i64, String> {
    miyoushe::retcode(value).map_err(|_| "扫码服务返回缺少状态码".into())
}
fn nonempty(value: &Value) -> Result<String, String> {
    value
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "扫码服务返回缺少必要字段".into())
}
fn deadline(url: &str) -> Result<u64, String> {
    url::Url::parse(url)
        .ok()
        .and_then(|url| {
            url.query_pairs()
                .find(|(key, _)| key == "expire")
                .and_then(|(_, value)| value.parse().ok())
        })
        .ok_or_else(|| "二维码缺少有效期".into())
}

/// Creates a new QR authorization session for the given local device identifier.
pub async fn create(device: &str) -> Result<QrSession, String> {
    within(create_with(&SdkPassport, device)).await
}

async fn create_with(passport: &dyn Passport, device: &str) -> Result<QrSession, String> {
    let (_, result) = passport.create(device).await?;
    success(&result)?;
    let url = nonempty(&result["data"]["url"])?;
    let parsed = url::Url::parse(&url).map_err(|_| "二维码地址无效")?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("user.mihoyo.com")
        || parsed.path() != "/login-platform/mobile.html"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
    {
        return Err("扫码服务返回不支持的二维码地址".into());
    }
    deadline(&url)?;
    Ok(QrSession {
        url,
        ticket: nonempty(&result["data"]["ticket"])?,
        device: device.into(),
    })
}

/// Retrieves the current state of a QR authorization session.
pub async fn poll(qr: &QrSession) -> Result<QrStatus, String> {
    let transport = shared_transport()?;
    within(poll_with(&SdkPassport, transport, qr)).await
}

async fn poll_with(
    passport: &dyn Passport,
    transport: &dyn Transport,
    qr: &QrSession,
) -> Result<QrStatus, String> {
    if miyoushe::unix_seconds().ok_or("系统时间异常")? >= deadline(&qr.url)? {
        return Ok(QrStatus::Expired);
    }
    let (_, result) = passport.status(qr).await?;
    match code(&result)? {
        -3501 => return Ok(QrStatus::Expired),
        -3505 => return Ok(QrStatus::Cancelled),
        _ => success(&result)?,
    }
    let data = &result["data"];
    match data["status"].as_str() {
        Some("Created") => Ok(QrStatus::Waiting),
        Some("Scanned") => Ok(QrStatus::Scanned),
        Some("Confirmed") => Ok(QrStatus::Confirmed(
            exchange(transport, &qr.device, data).await?,
        )),
        _ => Err("扫码服务返回未知状态，请重新扫码".into()),
    }
}

fn cookie_value(value: &Value) -> Result<&str, String> {
    cookie_text(value.as_str().ok_or("服务未返回有效的授权字段")?)
}

fn cookie_text(value: &str) -> Result<&str, String> {
    if !value.is_empty()
        && value.len() <= 4096
        && value
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b';' | b',' | b'"' | b'\\'))
    {
        Ok(value)
    } else {
        Err("服务未返回有效的授权字段".into())
    }
}

async fn exchange(
    transport: &dyn Transport,
    device: &str,
    data: &Value,
) -> Result<Authorization, String> {
    let aid = cookie_value(&data["user_info"]["aid"])?;
    let mid = cookie_value(&data["user_info"]["mid"])?;
    let stoken = data["tokens"]
        .as_array()
        .and_then(|tokens| tokens.iter().find(|t| t["token_type"] == TOKEN_STOKEN))
        .ok_or("扫码确认未返回 SToken")?;
    let stoken = cookie_value(&stoken["token"])?;
    let cookie = exchange_token(transport, device, mid, stoken, TOKEN_COOKIE).await?;
    let ltoken = exchange_token(transport, device, mid, stoken, TOKEN_LTOKEN).await?;
    let mut authorization = authorization_from_exchange(aid, mid, &cookie, &ltoken)?;
    authorization.community_cookie = Some(format!("stuid={aid}; stoken={stoken}; mid={mid}"));
    authorization.validate()?;
    Ok(authorization)
}

fn exchange_body(stoken: &str, mid: &str, token_type: i64) -> Result<String, String> {
    serde_json::to_string(&serde_json::json!({
        "dst_token_type": token_type,
        "mid": mid,
        "src_token": {"token": stoken, "token_type": TOKEN_STOKEN},
    }))
    .map_err(|_| "无法创建换票请求".into())
}

async fn exchange_token(
    transport: &dyn Transport,
    device: &str,
    mid: &str,
    stoken: &str,
    token_type: i64,
) -> Result<String, String> {
    let body = exchange_body(stoken, mid, token_type)?;
    let timestamp = miyoushe::unix_seconds().ok_or("系统时间异常")?;
    let ds = miyoushe::ds2(EXCHANGE_SALT, timestamp, &body, "")
        .map_err(|failure| exchange_failure(&failure))?;
    let headers = [
        ("accept", "application/json, text/plain, */*"),
        ("content-type", "application/json"),
        ("DS", ds.as_str()),
        (
            "user-agent",
            "Mozilla/5.0 (Linux; Android 12; Unspecified Device) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/103.0.5060.129 Mobile Safari/537.36 miHoYoBBS/2.119.2",
        ),
        ("x-rpc-app_id", APP_ID),
        ("x-rpc-app_version", "2.119.2"),
        ("x-rpc-client_type", "2"),
        ("x-rpc-game_biz", "bbs_cn"),
        ("x-rpc-sdk_version", "2.44.0"),
        ("x-rpc-account_version", "2.44.0"),
        ("x-rpc-device_id", device),
    ];
    let value = transport
        .send(Request {
            method: Method::Post,
            url: EXCHANGE,
            headers: &headers,
            body: Some(&body),
            cookie: None,
            timeout: SERVICE_TIMEOUT,
            limit: MAX_REPLY_BYTES,
        })
        .await
        .map_err(|failure| exchange_failure(&failure))?;
    exchange_success(&value)?;
    exchanged_token(&value, token_type)
}

fn exchange_failure(failure: &miyoushe::Failure) -> String {
    match failure {
        miyoushe::Failure::Timeout => "米游社服务超时，请重试".into(),
        miyoushe::Failure::Http(status) => format!("米游社服务失败（HTTP {status}）"),
        miyoushe::Failure::Authorization => "米游社登录状态失效，请重新扫码".into(),
        miyoushe::Failure::Verification(code) => {
            format!("米游社服务需要人机验证（服务代码 {code}），请稍后重试")
        }
        miyoushe::Failure::TooLarge => "米游社响应过大".into(),
        miyoushe::Failure::Cookie => "米游社授权信息无效，请重新扫码".into(),
        miyoushe::Failure::Network | miyoushe::Failure::Signing => {
            "网络失败：无法连接米游社服务，请重试".into()
        }
        miyoushe::Failure::Format | miyoushe::Failure::MissingCode => "米游社响应格式异常".into(),
        miyoushe::Failure::Client => "无法初始化米游社服务".into(),
    }
}

fn exchange_success(value: &Value) -> Result<(), String> {
    match miyoushe::classify(value) {
        Ok(miyoushe::Outcome::Success) => Ok(()),
        Ok(miyoushe::Outcome::Rejected(code @ (-464 | -5300))) => Err(format!(
            "米游社换票服务已停用（服务代码 {code}），请更新启动器后重新扫码"
        )),
        Ok(miyoushe::Outcome::Rejected(code)) => Err(format!("米游社服务失败（服务代码 {code}）")),
        Err(failure) => Err(exchange_failure(&failure)),
    }
}

fn exchanged_token(value: &Value, token_type: i64) -> Result<String, String> {
    let token = &value["data"]["token"];
    if token["token_type"]
        .as_i64()
        .is_some_and(|actual| actual != token_type)
    {
        return Err("米游社换票返回了错误类型的令牌".into());
    }
    cookie_value(&token["token"])
        .map(str::to_owned)
        .map_err(|_| "换票服务返回缺少授权令牌".into())
}

fn authorization_from_exchange(
    aid: &str,
    mid: &str,
    cookie: &str,
    login: &str,
) -> Result<Authorization, String> {
    let cookie = cookie_text(cookie)?;
    let login = cookie_text(login)?;
    let authorization = Authorization {
        account_id: aid.into(),
        cookie_header: format!(
            "ltoken={login}; ltuid={aid}; account_id={aid}; cookie_token={cookie}; \
             account_mid_v2={mid}; account_id_v2={aid}; cookie_token_v2={cookie}; \
             ltoken_v2={login}; ltmid_v2={mid}; ltuid_v2={aid}"
        ),
        community_cookie: None,
    };
    authorization.validate()?;
    Ok(authorization)
}

/// Resolves the unique game UID associated with the scanned authorization.
pub async fn verify_uid(authorization: &Authorization, device: &str) -> Result<String, String> {
    verify_role(authorization, device)
        .await
        .map(|role| role.uid)
}

/// Resolves the unique official game role metadata associated with the scanned authorization.
pub async fn verify_role(
    authorization: &Authorization,
    device: &str,
) -> Result<VerifiedRoleInfo, String> {
    let transport = shared_transport()?;
    within(verify_role_with(transport, authorization, device)).await
}

async fn verify_role_with(
    transport: &dyn Transport,
    authorization: &Authorization,
    device: &str,
) -> Result<VerifiedRoleInfo, String> {
    authorization.validate()?;
    let timestamp = miyoushe::unix_seconds().ok_or("系统时间异常")?;
    // DS2 (client type 5 and 4X salt), as documented for the binding endpoint.
    let digest = miyoushe::ds2(miyoushe::BINDING_SALT, timestamp, "", ROLE_QUERY)
        .map_err(|failure| uid_failure(&failure))?;
    let url = url::Url::parse(&format!(
        "{ROLE_ORIGIN}/binding/api/getUserGameRolesByCookie?{ROLE_QUERY}"
    ))
    .map_err(|_| "游戏 UID 查询地址无效")?;
    let headers = [
        ("origin", ROLE_ORIGIN),
        ("referer", "https://webstatic.mihoyo.com/"),
        ("x-rpc-client_type", "5"),
        ("x-rpc-app_version", "2.51.1"),
        ("x-rpc-device_id", device),
        ("x-requested-with", "com.mihoyo.hyperion"),
        (
            "user-agent",
            "Mozilla/5.0 (Linux; Android 13; M2101K9C Build/TKQ1.220829.002; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/108.0.5359.128 Mobile Safari/537.36 miHoYoBBS/2.51.1",
        ),
        ("ds", digest.as_str()),
    ];
    let value = transport
        .send(Request {
            method: Method::Get,
            url: url.as_str(),
            headers: &headers,
            body: None,
            cookie: Some(authorization.cookie_header.as_str()),
            timeout: SERVICE_TIMEOUT,
            limit: MAX_REPLY_BYTES,
        })
        .await
        .map_err(|failure| uid_failure(&failure))?;
    unique_official_role(&value)
}

fn uid_failure(failure: &miyoushe::Failure) -> String {
    match failure {
        miyoushe::Failure::Timeout => "米游社服务超时，请重试".into(),
        miyoushe::Failure::Http(status) => format!("游戏 UID 查询失败（HTTP {status}）"),
        miyoushe::Failure::Authorization => "游戏 UID 查询失败（HTTP 401）".into(),
        miyoushe::Failure::TooLarge => "无法读取游戏 UID 响应，或响应过大".into(),
        miyoushe::Failure::Format => "游戏 UID 响应格式异常".into(),
        miyoushe::Failure::Client => "无法初始化米游社服务".into(),
        miyoushe::Failure::Network
        | miyoushe::Failure::Cookie
        | miyoushe::Failure::MissingCode
        | miyoushe::Failure::Verification(_)
        | miyoushe::Failure::Signing => "网络失败：无法查询游戏 UID，请重新扫码".into(),
    }
}

fn unique_official_role(value: &Value) -> Result<VerifiedRoleInfo, String> {
    success(value)?;
    let roles = value["data"]["list"]
        .as_array()
        .ok_or("游戏 UID 响应格式异常")?;
    let mut verified: Option<VerifiedRoleInfo> = None;
    for role in roles {
        if role["game_biz"].as_str() != Some("hk4e_cn") {
            return Err("游戏 UID 响应包含非预期游戏".into());
        }
        let official = role["is_official"]
            .as_bool()
            .ok_or("游戏 UID 响应缺少服务器信息")?;
        if !official {
            continue;
        }
        let candidate = role["game_uid"]
            .as_str()
            .ok_or("米游社返回的游戏 UID 无效")?;
        crate::model::validate_uid(candidate).map_err(|_| "米游社返回的游戏 UID 无效")?;
        if verified
            .as_ref()
            .is_some_and(|saved| saved.uid != candidate)
        {
            return Err("该米哈游账号对应多个官服游戏 UID，无法验证唯一归属".into());
        }
        let nickname = role["nickname"]
            .as_str()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        let region_name = role["region_name"]
            .as_str()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        let adventure_rank = role["level"]
            .as_u64()
            .and_then(|level| u32::try_from(level).ok())
            .filter(|level| (1..=60).contains(level));
        verified = Some(VerifiedRoleInfo {
            uid: candidate.to_owned(),
            nickname,
            region_name,
            adventure_rank,
        });
    }
    verified.ok_or_else(|| "未查到该米哈游账号的游戏 UID".into())
}

#[cfg(test)]
fn unique_official_uid(value: &Value) -> Result<String, String> {
    unique_official_role(value).map(|role| role.uid)
}

/// Checks a saved account authorization with the remote `MiYouShe` service.
pub async fn check(authorization: &Authorization, device: &str) -> Result<bool, String> {
    within(check_with(&SdkPassport, authorization, device)).await
}

async fn check_with(
    passport: &dyn Passport,
    authorization: &Authorization,
    device: &str,
) -> Result<bool, String> {
    authorization.validate()?;
    let ltoken = passport
        .verify_ltoken(authorization.cookie_header.as_str())
        .await;
    verify("verifyLtoken", ltoken?)?;
    let cookie = passport
        .verify_cookie_token(device, authorization.cookie_header.as_str())
        .await;
    verify("verifyCookieToken", cookie?)?;
    Ok(true)
}

fn verify(action: &str, (status, value): (u16, Value)) -> Result<(), String> {
    if std::env::var_os("GENSHIN_GO_TRACE_PASSPORT").is_some() {
        trace_session_response(action, status, &value);
    }
    match code(&value)? {
        0 => Ok(()),
        n => Err(format!(
            "暂时无法验证授权（服务代码 {n}）；可重试或重新扫码"
        )),
    }
}
fn trace_session_response(action: &str, status: u16, value: &Value) {
    let message = match value.get("message").and_then(Value::as_str) {
        Some("OK") => "OK",
        Some("登录状态失效，请重新登录") => "登录状态失效，请重新登录",
        Some(_) => "<redacted>",
        None => "<missing or non-string>",
    };
    let data = match value.get("data") {
        None => "missing",
        Some(Value::Null) => "null",
        Some(Value::Object(_)) => "object",
        Some(Value::Array(_)) => "array",
        Some(_) => "<redacted>",
    };
    let extra_fields = value.as_object().map_or(0, |fields| {
        fields
            .keys()
            .filter(|key| !matches!(key.as_str(), "retcode" | "message" | "data"))
            .count()
    });
    eprintln!(
        "[passport-session] {action} HTTP {status} retcode={:?} message={message:?} data={data} extra_fields={extra_fields}",
        value["retcode"].as_i64()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::miyoushe::test_transport::MemoryTransport;
    use serde_json::json;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    fn probe_device() -> String {
        crate::local_db::random_uuid()
    }

    /// Scripted Passport adapter used by the QR orchestration tests.
    struct ScriptedPassport {
        create: Reply,
        statuses: Mutex<VecDeque<Reply>>,
        ltokens: Mutex<VecDeque<Reply>>,
        cookies: Mutex<VecDeque<Reply>>,
    }

    impl ScriptedPassport {
        fn new(create: Reply, statuses: Vec<Reply>) -> Self {
            Self {
                create,
                statuses: Mutex::new(statuses.into()),
                ltokens: Mutex::new(VecDeque::new()),
                cookies: Mutex::new(VecDeque::new()),
            }
        }

        fn with_checks(self, ltokens: Vec<Reply>, cookies: Vec<Reply>) -> Self {
            Self {
                ltokens: Mutex::new(ltokens.into()),
                cookies: Mutex::new(cookies.into()),
                ..self
            }
        }

        fn next(replies: &Mutex<VecDeque<Reply>>) -> Reply {
            match replies.lock() {
                Ok(mut replies) => replies.pop_front().unwrap_or(Err("缺少脚本响应".into())),
                Err(_) => Err("脚本响应不可用".into()),
            }
        }
    }

    #[async_trait::async_trait]
    impl Passport for ScriptedPassport {
        async fn create(&self, _device: &str) -> Reply {
            self.create.clone()
        }

        async fn status(&self, _qr: &QrSession) -> Reply {
            Self::next(&self.statuses)
        }

        async fn verify_ltoken(&self, _cookie: &str) -> Reply {
            Self::next(&self.ltokens)
        }

        async fn verify_cookie_token(&self, _device: &str, _cookie: &str) -> Reply {
            Self::next(&self.cookies)
        }
    }

    fn qr_reply(status: &str) -> (u16, Value) {
        (
            200,
            json!({"retcode": 0, "message": "OK", "data": {"status": status}}),
        )
    }

    fn qr_url() -> String {
        format!(
            "https://user.mihoyo.com/login-platform/mobile.html?expire={}",
            u64::MAX
        )
    }

    #[test]
    fn maps_shared_failures_to_uid_lookup_messages() {
        assert_eq!(
            super::uid_failure(&crate::miyoushe::Failure::Http(504)),
            "游戏 UID 查询失败（HTTP 504）"
        );
        assert_eq!(
            super::uid_failure(&crate::miyoushe::Failure::Authorization),
            "游戏 UID 查询失败（HTTP 401）"
        );
        assert_eq!(
            super::uid_failure(&crate::miyoushe::Failure::Timeout),
            "米游社服务超时，请重试"
        );
        assert_eq!(
            super::uid_failure(&crate::miyoushe::Failure::TooLarge),
            "无法读取游戏 UID 响应，或响应过大"
        );
    }

    #[test]
    fn accepts_only_a_unique_official_game_uid() -> Result<(), String> {
        let official = json!({"game_biz":"hk4e_cn","game_uid":"123456789","is_official":true});
        let other = json!({"game_biz":"hk4e_cn","game_uid":"987654321","is_official":false});
        let reply = |list| json!({"retcode":0,"data":{"list":list}});
        assert_eq!(
            super::unique_official_uid(&reply(vec![other.clone(), official.clone()]))?,
            "123456789"
        );
        assert!(super::unique_official_uid(&reply(vec![])).is_err());
        assert!(super::unique_official_uid(&reply(vec![other])).is_err());
        let mut invalid = official.clone();
        invalid["game_uid"] = json!("invalid");
        assert!(super::unique_official_uid(&reply(vec![official.clone(), invalid])).is_err());
        let mut another = official.clone();
        another["game_uid"] = json!("987654321");
        assert!(super::unique_official_uid(&reply(vec![official, another])).is_err());
        assert!(super::unique_official_uid(&json!({"retcode":-100,"data":null})).is_err());

        let detailed = json!({
            "retcode": 0,
            "data": {
                "list": [{
                    "game_biz": "hk4e_cn",
                    "game_uid": "123456789",
                    "is_official": true,
                    "nickname": "望月旅人",
                    "region_name": "天空岛",
                    "level": 60
                }]
            }
        });
        let role = super::unique_official_role(&detailed)?;
        assert_eq!(role.uid, "123456789");
        assert_eq!(role.nickname.as_deref(), Some("望月旅人"));
        assert_eq!(role.region_name.as_deref(), Some("天空岛"));
        assert_eq!(role.adventure_rank, Some(60));
        Ok(())
    }

    #[test]
    fn builds_exchange_body_with_stoken_mid_and_requested_type() -> Result<(), String> {
        assert_eq!(
            super::exchange_body("v2_stoken", "mid-1", super::TOKEN_COOKIE)?,
            r#"{"dst_token_type":4,"mid":"mid-1","src_token":{"token":"v2_stoken","token_type":1}}"#
        );
        assert_eq!(
            super::exchange_body("v2_stoken", "mid-1", super::TOKEN_LTOKEN)?,
            r#"{"dst_token_type":2,"mid":"mid-1","src_token":{"token":"v2_stoken","token_type":1}}"#
        );
        Ok(())
    }

    #[test]
    fn reads_exchanged_token_and_rejects_a_mismatched_type() -> Result<(), String> {
        let cookie = json!({"retcode":0,"data":{"token":{"token_type":4,"token":"v2_cookie"}}});
        assert_eq!(
            super::exchanged_token(&cookie, super::TOKEN_COOKIE)?,
            "v2_cookie"
        );
        assert!(super::exchanged_token(&cookie, super::TOKEN_LTOKEN).is_err());
        assert!(
            super::exchanged_token(
                &json!({"retcode":0,"data":{"token":{"token_type":2,"token":"v2_login"}}}),
                super::TOKEN_LTOKEN
            )
            .is_ok()
        );
        assert!(
            super::exchanged_token(
                &json!({"retcode":0,"data":{"token":{"token_type":4}}}),
                super::TOKEN_COOKIE
            )
            .is_err()
        );
        assert!(
            super::exchanged_token(&json!({"retcode":0,"data":null}), super::TOKEN_COOKIE).is_err()
        );
        Ok(())
    }

    #[test]
    fn classifies_retired_exchange_and_risk_control_errors() {
        assert_eq!(super::exchange_success(&json!({"retcode":0})), Ok(()));
        for code in [-464, -5300] {
            assert_eq!(
                super::exchange_success(&json!({"retcode":code})),
                Err(format!(
                    "米游社换票服务已停用（服务代码 {code}），请更新启动器后重新扫码"
                ))
            );
        }
        assert_eq!(
            super::exchange_success(&json!({"retcode":-100})),
            Err("米游社登录状态失效，请重新扫码".into())
        );
        assert_eq!(
            super::exchange_success(&json!({"retcode":1034})),
            Err("米游社服务需要人机验证（服务代码 1034），请稍后重试".into())
        );
        assert_eq!(
            super::exchange_success(&json!({"retcode":0,"data":{"risk_code":1034}})),
            Err("米游社服务需要人机验证（服务代码 1034），请稍后重试".into())
        );
        assert_eq!(
            super::exchange_success(&json!({"retcode":-1,"message":"当前操作频繁"})),
            Err("米游社服务失败（服务代码 -1）".into())
        );
        assert_eq!(
            super::exchange_success(&json!({})),
            Err("米游社响应格式异常".into())
        );
    }

    #[test]
    fn stores_exchanged_cookies_for_the_confirmed_account() -> Result<(), String> {
        let auth = super::authorization_from_exchange("123", "mid-1", "v2_cookie", "v2_login")?;
        for field in [
            "account_id=123",
            "cookie_token=v2_cookie",
            "ltuid=123",
            "ltoken=v2_login",
            "account_id_v2=123",
            "account_mid_v2=mid-1",
            "cookie_token_v2=v2_cookie",
            "ltoken_v2=v2_login",
            "ltmid_v2=mid-1",
            "ltuid_v2=123",
        ] {
            assert!(auth.cookie_header.contains(field), "missing {field}");
        }
        assert!(super::authorization_from_exchange("abc", "mid-1", "cookie", "login").is_err());
        assert!(super::authorization_from_exchange("123", "mid-1", "a;b=c", "login").is_err());
        assert!(super::authorization_from_exchange("123", "mid-1", "cookie", "a;b=c").is_err());
        Ok(())
    }

    #[tokio::test]
    async fn creates_expires_and_cancels_qr_sessions_from_the_passport_replies() {
        let passport = ScriptedPassport::new(
            Ok((
                200,
                json!({"retcode":0,"data":{"url": qr_url(), "ticket": "ticket-1"}}),
            )),
            vec![
                Ok(qr_reply("Created")),
                Ok((200, json!({"retcode":-3501,"message":"二维码已过期"}))),
                Ok((200, json!({"retcode":-3505,"message":"已取消"}))),
            ],
        );
        let qr = match create_with(&passport, "device-1").await {
            Ok(qr) => qr,
            Err(error) => panic!("qr creation failed: {error}"),
        };
        assert_eq!(qr.url, qr_url());
        assert_eq!(qr.ticket, "ticket-1");
        assert_eq!(qr.device, "device-1");
        let transport = MemoryTransport::new(vec![]);

        assert!(matches!(
            poll_with(&passport, &transport, &qr).await,
            Ok(QrStatus::Waiting)
        ));
        assert!(matches!(
            poll_with(&passport, &transport, &qr).await,
            Ok(QrStatus::Expired)
        ));
        assert!(matches!(
            poll_with(&passport, &transport, &qr).await,
            Ok(QrStatus::Cancelled)
        ));
    }

    #[tokio::test]
    async fn polls_scanned_then_confirms_and_exchanges_both_tokens() {
        let passport = ScriptedPassport::new(
            Ok((
                200,
                json!({"retcode":0,"data":{"url": qr_url(), "ticket": "ticket-1"}}),
            )),
            vec![
                Ok(qr_reply("Scanned")),
                Ok((
                    200,
                    json!({
                        "retcode": 0,
                        "message": "OK",
                        "data": {
                            "status": "Confirmed",
                            "user_info": {"aid": "10001", "mid": "mid-1"},
                            "tokens": [{"token": "stoken-1", "token_type": 1}]
                        }
                    }),
                )),
            ],
        );
        let transport = MemoryTransport::new(vec![
            Ok(json!({"retcode":0,"data":{"token":{"token_type":4,"token":"v2_cookie"}}})),
            Ok(json!({"retcode":0,"data":{"token":{"token_type":2,"token":"v2_login"}}})),
        ]);
        let Ok(qr) = create_with(&passport, "device-1").await else {
            panic!("qr creation failed");
        };

        assert!(matches!(
            poll_with(&passport, &transport, &qr).await,
            Ok(QrStatus::Scanned)
        ));
        let confirmed = poll_with(&passport, &transport, &qr).await;
        let Ok(QrStatus::Confirmed(authorization)) = confirmed else {
            panic!("expected a confirmed authorization");
        };
        assert_eq!(authorization.account_id, "10001");
        assert!(
            authorization
                .cookie_header
                .contains("cookie_token=v2_cookie")
        );
        assert!(authorization.cookie_header.contains("ltoken=v2_login"));
        assert_eq!(
            authorization.community_cookie.as_deref(),
            Some("stuid=10001; stoken=stoken-1; mid=mid-1")
        );
        assert_eq!(transport.requests().len(), 2);
        assert_eq!(transport.requests()[0].method, Method::Post);
        assert!(
            transport.requests()[0]
                .body
                .as_deref()
                .is_some_and(|body| body.contains("\"dst_token_type\":4"))
        );
        assert!(
            transport.requests()[1]
                .body
                .as_deref()
                .is_some_and(|body| body.contains("\"dst_token_type\":2"))
        );
    }

    #[tokio::test]
    async fn stops_qr_confirmation_when_the_exchange_requires_verification() {
        let passport = ScriptedPassport::new(
            Ok((
                200,
                json!({"retcode":0,"data":{"url": qr_url(), "ticket": "ticket-1"}}),
            )),
            vec![Ok((
                200,
                json!({
                    "retcode": 0,
                    "data": {
                        "status": "Confirmed",
                        "user_info": {"aid": "10001", "mid": "mid-1"},
                        "tokens": [{"token": "stoken-1", "token_type": 1}]
                    }
                }),
            ))],
        );
        let transport =
            MemoryTransport::new(vec![Ok(json!({"retcode":0,"data":{"risk_code":1034}}))]);
        let Ok(qr) = create_with(&passport, "device-1").await else {
            panic!("qr creation failed");
        };

        match poll_with(&passport, &transport, &qr).await {
            Err(error) => assert_eq!(error, "米游社服务需要人机验证（服务代码 1034），请稍后重试"),
            Ok(_) => panic!("expected a risk-control failure"),
        }
        assert_eq!(transport.requests().len(), 1);
    }

    #[tokio::test]
    async fn falls_back_to_a_new_scan_when_the_exchange_authorization_expires() {
        let passport = ScriptedPassport::new(
            Ok((
                200,
                json!({"retcode":0,"data":{"url": qr_url(), "ticket": "ticket-1"}}),
            )),
            vec![Ok((
                200,
                json!({
                    "retcode": 0,
                    "data": {
                        "status": "Confirmed",
                        "user_info": {"aid": "10001", "mid": "mid-1"},
                        "tokens": [{"token": "stoken-1", "token_type": 1}]
                    }
                }),
            ))],
        );
        let transport = MemoryTransport::new(vec![Ok(json!({"retcode":-100}))]);
        let Ok(qr) = create_with(&passport, "device-1").await else {
            panic!("qr creation failed");
        };

        match poll_with(&passport, &transport, &qr).await {
            Err(error) => assert_eq!(error, "米游社登录状态失效，请重新扫码"),
            Ok(_) => panic!("expected an authorization fallback"),
        }
    }

    #[tokio::test]
    async fn verifies_both_saved_tokens_for_the_authorization_check() {
        let authorization = Authorization {
            account_id: "10001".into(),
            cookie_header: "ltoken_v2=login; cookie_token_v2=cookie".into(),
            community_cookie: None,
        };
        let passport = ScriptedPassport::new(Err("unused".into()), vec![]).with_checks(
            vec![Ok((200, json!({"retcode":0})))],
            vec![Ok((200, json!({"retcode":0})))],
        );

        assert_eq!(
            check_with(&passport, &authorization, "device-1").await,
            Ok(true)
        );
    }

    #[tokio::test]
    #[ignore = "requires live Mihoyo service"]
    async fn live_unconfirmed_qr() -> Result<(), Box<dyn std::error::Error>> {
        let device = probe_device();
        for _ in 0..2 {
            let qr = super::create(&device).await?;
            assert_eq!(qr.device, device);
            assert!(matches!(super::poll(&qr).await?, super::QrStatus::Waiting));
        }
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires the live MiYouShe role service"]
    async fn live_role_lookup_rejects_invalid_cookies() {
        let authorization = super::Authorization {
            account_id: "0".into(),
            cookie_header: "account_id=0; cookie_token=invalid; ltuid=0; ltoken=invalid".into(),
            community_cookie: None,
        };
        assert_eq!(
            super::verify_uid(&authorization, &probe_device()).await,
            Err("米游社服务失败（服务代码 -100）".into())
        );
    }

    #[tokio::test]
    #[ignore = "requires the live passport service"]
    async fn live_passport_rejects_invalid_tokens() {
        let authorization = super::Authorization {
            account_id: "0".into(),
            cookie_header: "account_id_v2=0; ltoken_v2=invalid; cookie_token_v2=invalid".into(),
            community_cookie: None,
        };
        assert_eq!(
            super::check(&authorization, &probe_device()).await,
            Err("暂时无法验证授权（服务代码 -100）；可重试或重新扫码".into())
        );
    }
}
