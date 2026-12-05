use crate::accounts::{Authorization, QrSession, QrStatus};
use crate::miyoushe::{self, APP_ID};
use azure_core::http::{
    Context, Request,
    policies::{Policy, PolicyResult},
};
use serde_json::Value;
use std::{
    future::Future,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use uigf_mihoyo::{
    PassportClient, PassportClientOptions,
    models::{JsonObject, QrLoginCreateRequest, QrLoginStatusRequest},
    v4::PassportV4Client,
};

const PASSPORT: &str = "https://passport-api.mihoyo.com";
const EXCHANGE: &str = "https://passport-api.mihoyo.com/account/ma-cn-session/app/exchange";
const ROLE_ORIGIN: &str = "https://api-takumi.mihoyo.com";
const ROLE_QUERY: &str = "game_biz=hk4e_cn";

/// Passport exchange salt used to sign the token exchange payload.
const EXCHANGE_SALT: &str = "JwYDpKvLj6MrMqqYU6jTKF17KNO2PXoS";
const TOKEN_STOKEN: i64 = 1;
const TOKEN_LTOKEN: i64 = 2;
const TOKEN_COOKIE: i64 = 4;

#[derive(Debug)]
struct PassportHeaders(String);

#[async_trait::async_trait]
impl Policy for PassportHeaders {
    async fn send(
        &self,
        ctx: &Context,
        request: &mut Request,
        next: &[Arc<dyn Policy>],
    ) -> PolicyResult {
        request.insert_header("x-rpc-app_id", APP_ID);
        request.insert_header("x-rpc-device_id", self.0.clone());
        request.insert_header("x-rpc-client_type", "3");
        request.insert_header("x-rpc-game_biz", "bbs_cn");
        next[0].send(ctx, request, &next[1..]).await
    }
}

fn client(device: &str) -> Result<PassportClient, String> {
    let mut options = PassportClientOptions::default();
    options
        .client_options
        .per_call_policies
        .push(Arc::new(PassportHeaders(device.into())));
    PassportClient::with_no_credential(PASSPORT, Some(options))
        .map_err(|_| "无法初始化米游社服务".into())
}

fn run<T>(future: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "无法启动授权服务")?
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(30), future)
                .await
                .map_err(|_| "米游社服务超时，请重试")?
        })
}

fn response<T>(
    result: azure_core::Result<azure_core::http::Response<T>>,
) -> Result<(u16, Value), String> {
    miyoushe::sdk_json(result, 64 * 1024).map_err(|failure| match failure {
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
pub(crate) fn create(device: &str) -> Result<QrSession, String> {
    run(async {
        let client = client(device)?.get_passport_qr_login_api_client();
        let body = QrLoginCreateRequest {
            app_id: Some(APP_ID.into()),
            device: Some(device.into()),
            ..Default::default()
        };
        let (_, result) = response(
            client
                .create(body.try_into().map_err(|_| "无法创建扫码请求")?, None)
                .await,
        )?;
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
    })
}

pub(crate) fn poll(qr: &QrSession) -> Result<QrStatus, String> {
    run(async {
        if SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "系统时间异常")?
            .as_secs()
            >= deadline(&qr.url)?
        {
            return Ok(QrStatus::Expired);
        }
        let passport = client(&qr.device)?;
        let body = QrLoginStatusRequest {
            app_id: Some(APP_ID.into()),
            device: Some(qr.device.clone()),
            ticket: Some(qr.ticket.clone()),
            ..Default::default()
        };
        let (_, result) = response(
            passport
                .get_passport_qr_login_api_client()
                .get_status(body.try_into().map_err(|_| "无法创建扫码请求")?, None)
                .await,
        )?;
        match code(&result)? {
            -3501 => return Ok(QrStatus::Expired),
            -3505 => return Ok(QrStatus::Cancelled),
            _ => success(&result)?,
        }
        let data = &result["data"];
        match data["status"].as_str() {
            Some("Created") => Ok(QrStatus::Waiting),
            Some("Scanned") => Ok(QrStatus::Scanned),
            Some("Confirmed") => Ok(QrStatus::Confirmed(exchange(&qr.device, data).await?)),
            _ => Err("扫码服务返回未知状态，请重新扫码".into()),
        }
    })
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

async fn exchange(device: &str, data: &Value) -> Result<Authorization, String> {
    let aid = cookie_value(&data["user_info"]["aid"])?;
    let mid = cookie_value(&data["user_info"]["mid"])?;
    let stoken = data["tokens"]
        .as_array()
        .and_then(|tokens| tokens.iter().find(|t| t["token_type"] == TOKEN_STOKEN))
        .ok_or("扫码确认未返回 SToken")?;
    let stoken = cookie_value(&stoken["token"])?;
    let cookie = exchange_token(device, mid, stoken, TOKEN_COOKIE).await?;
    let ltoken = exchange_token(device, mid, stoken, TOKEN_LTOKEN).await?;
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
    device: &str,
    mid: &str,
    stoken: &str,
    token_type: i64,
) -> Result<String, String> {
    let body = exchange_body(stoken, mid, token_type)?;
    let timestamp = miyoushe::unix_seconds().ok_or("系统时间异常")?;
    let ds = miyoushe::ds2(EXCHANGE_SALT, timestamp, &body, "")
        .map_err(|failure| exchange_failure(&failure))?;
    let client = miyoushe::Client::new(Duration::from_secs(30))
        .map_err(|failure| exchange_failure(&failure))?;
    let value = client
        .send_json(
            client
                .post(EXCHANGE)
                .header("accept", "application/json, text/plain, */*")
                .header("content-type", "application/json")
                .header("DS", ds)
                .header(
                    "user-agent",
                    "Mozilla/5.0 (Linux; Android 12; Unspecified Device) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/103.0.5060.129 Mobile Safari/537.36 miHoYoBBS/2.119.2",
                )
                .header("x-rpc-app_id", APP_ID)
                .header("x-rpc-app_version", "2.119.2")
                .header("x-rpc-client_type", "2")
                .header("x-rpc-game_biz", "bbs_cn")
                .header("x-rpc-sdk_version", "2.44.0")
                .header("x-rpc-account_version", "2.44.0")
                .header("x-rpc-device_id", device)
                .body(body),
            None,
            64 * 1024,
        )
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

pub(crate) fn verify_uid(authorization: &Authorization, device: &str) -> Result<String, String> {
    authorization.validate()?;
    run(async {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "系统时间异常")?
            .as_secs();
        // DS2 (client type 5 and 4X salt), as documented for the binding endpoint.
        let digest = miyoushe::ds2(miyoushe::BINDING_SALT, timestamp, "", ROLE_QUERY)
            .map_err(|failure| uid_failure(&failure))?;
        let url = url::Url::parse(&format!(
            "{ROLE_ORIGIN}/binding/api/getUserGameRolesByCookie?{ROLE_QUERY}"
        ))
        .map_err(|_| "游戏 UID 查询地址无效")?;
        let client = miyoushe::Client::new(Duration::from_secs(30))
            .map_err(|_| "无法初始化米游社服务".to_owned())?;
        let value = client
            .send_json(
                client
                    .get(url.as_str())
                    .header("origin", ROLE_ORIGIN)
                    .header("referer", "https://webstatic.mihoyo.com/")
                    .header("x-rpc-client_type", "5")
                    .header("x-rpc-app_version", "2.51.1")
                    .header("x-rpc-device_id", device)
                    .header("x-requested-with", "com.mihoyo.hyperion")
                    .header("user-agent", "Mozilla/5.0 (Linux; Android 13; M2101K9C Build/TKQ1.220829.002; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/108.0.5359.128 Mobile Safari/537.36 miHoYoBBS/2.51.1")
                    .header("ds", digest),
                Some(authorization.cookie_header.as_str()),
                64 * 1024,
            )
            .await
            .map_err(|failure| uid_failure(&failure))?;
        unique_official_uid(&value)
    })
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

fn unique_official_uid(value: &Value) -> Result<String, String> {
    success(value)?;
    let roles = value["data"]["list"]
        .as_array()
        .ok_or("游戏 UID 响应格式异常")?;
    let mut uid = None;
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
        crate::profile::validate_uid(candidate).map_err(|_| "米游社返回的游戏 UID 无效")?;
        if uid.is_some_and(|saved| saved != candidate) {
            return Err("该米哈游账号对应多个官服游戏 UID，无法验证唯一归属".into());
        }
        uid = Some(candidate);
    }
    uid.map(str::to_owned)
        .ok_or_else(|| "未查到该米哈游账号的游戏 UID".into())
}

pub(crate) fn check(authorization: &Authorization, device: &str) -> Result<bool, String> {
    authorization.validate()?;
    run(async {
        let v4 = PassportV4Client::with_no_credential("https://passport-api-v4.mihoyo.com", None)
            .map_err(|_| "无法初始化授权检查")?;
        let body = JsonObject::default()
            .try_into()
            .map_err(|_| "无法创建授权检查请求")?;
        let ltoken = v4
            .get_passport_v4_session_api_client()
            .verify_l_token(authorization.cookie_header.clone(), body, None)
            .await;
        verify("verifyLtoken", response(ltoken)?)?;
        let cookie = client(device)?
            .get_passport_web_session_api_client()
            .verify_cookie_token(authorization.cookie_header.clone(), None)
            .await;
        verify("verifyCookieToken", response(cookie)?)?;
        Ok(true)
    })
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
    use serde_json::json;

    fn probe_device() -> String {
        crate::local_db::random_uuid()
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
    #[test]
    #[ignore = "requires live Mihoyo service"]
    fn live_unconfirmed_qr() -> Result<(), Box<dyn std::error::Error>> {
        let device = probe_device();
        for _ in 0..2 {
            let qr = super::create(&device)?;
            assert_eq!(qr.device, device);
            assert!(matches!(super::poll(&qr)?, super::QrStatus::Waiting));
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires the live MiYouShe role service"]
    fn live_role_lookup_rejects_invalid_cookies() {
        let authorization = super::Authorization {
            account_id: "0".into(),
            cookie_header: "account_id=0; cookie_token=invalid; ltuid=0; ltoken=invalid".into(),
            community_cookie: None,
        };
        assert_eq!(
            super::verify_uid(&authorization, &probe_device()),
            Err("米游社服务失败（服务代码 -100）".into())
        );
    }

    #[test]
    #[ignore = "requires the live passport service"]
    fn live_passport_rejects_invalid_tokens() {
        let authorization = super::Authorization {
            account_id: "0".into(),
            cookie_header: "account_id_v2=0; ltoken_v2=invalid; cookie_token_v2=invalid".into(),
            community_cookie: None,
        };
        assert_eq!(
            super::check(&authorization, &probe_device()),
            Err("暂时无法验证授权（服务代码 -100）；可重试或重新扫码".into())
        );
    }
}
