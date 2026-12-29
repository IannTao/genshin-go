//! `MiYouShe` Genshin battle chronicle overview protocol.
//!
//! Fetches the verified official character's nickname, avatar, adventure rank,
//! active days, achievement total, friendship count, Spiral Abyss, and
//! Imaginarium Theater summary using the shared `MiYouShe` transport and risk
//! classification.

use super::{Failure as TransportFailure, Method, Outcome, Request, Transport};
use crate::local_db::CommunityGrant;
use crate::model::{AccountProfileCache, VerifiedAccount};
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

const HOST: &str = "https://api-takumi-record.mihoyo.com";
const SERVER_OFFICIAL: &str = "cn_gf01";
const APP_VERSION: &str = "2.71.1";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_REPLY_BYTES: usize = 512 * 1024;
const USER_AGENT: &str = "Mozilla/5.0 (Linux; Android 13; M2101K9C Build/TKQ1.220829.002; wv) \
AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/108.0.5359.128 Mobile Safari/537.36 miHoYoBBS/2.71.1";

/// Request passed across the battle chronicle port with loaded credentials.
#[derive(Clone)]
pub struct GameRecordRequest {
    /// Verified account whose game character overview is requested.
    pub account: VerifiedAccount,
    /// Decrypted web credentials and device identifier loaded from local storage.
    pub grant: CommunityGrant,
}

impl std::fmt::Debug for GameRecordRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameRecordRequest")
            .field("account", &self.account)
            .field("grant", &self.grant)
            .finish()
    }
}

/// Classifies a failed battle chronicle overview fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameRecordFailure {
    /// The saved authorization is no longer accepted.
    Authorization,
    /// The service requires manual risk-control verification.
    Verification,
    /// The user's battle chronicle is set to private on `MiYouShe`.
    Private,
    /// The request timed out and can be retried.
    Timeout,
    /// Any other player-readable failure description.
    Other(String),
}

impl GameRecordFailure {
    /// Returns a player-facing Chinese explanation for the failure.
    #[must_use]
    pub fn player_message(&self) -> String {
        match self {
            Self::Authorization => "米游社授权已失效，请重新扫码续期".to_owned(),
            Self::Verification => "米游社要求安全验证，请前往米游社完成验证后重试".to_owned(),
            Self::Private => {
                "米游社战绩未公开，请在米游社开启「实时便签/战绩展示」后重试".to_owned()
            }
            Self::Timeout => "连接米游社战绩服务超时，请稍后重试".to_owned(),
            Self::Other(message) => message.clone(),
        }
    }
}

/// Asynchronous result of one battle chronicle overview fetch.
pub type GameRecordOperation =
    Pin<Box<dyn Future<Output = Result<AccountProfileCache, GameRecordFailure>>>>;

fn overview_headers<'a>(device_id: &'a str, ds: &'a str) -> [(&'a str, &'a str); 9] {
    [
        ("accept", "application/json, text/plain, */*"),
        ("origin", "https://webstatic.mihoyo.com"),
        ("referer", "https://webstatic.mihoyo.com/"),
        ("x-rpc-client_type", "5"),
        ("x-rpc-app_version", APP_VERSION),
        ("x-rpc-device_id", device_id),
        ("x-requested-with", "com.mihoyo.hyperion"),
        ("user-agent", USER_AGENT),
        ("DS", ds),
    ]
}

/// Fetches and parses the battle chronicle overview for `request.account.uid`.
pub async fn fetch_overview(
    transport: &dyn Transport,
    request: GameRecordRequest,
) -> Result<AccountProfileCache, GameRecordFailure> {
    let timestamp =
        super::unix_seconds().ok_or_else(|| GameRecordFailure::Other("系统时间异常".into()))?;
    let query = format!("role_id={}&server={SERVER_OFFICIAL}", request.account.uid);
    let ds = super::ds2(super::BINDING_SALT, timestamp, "", &query)
        .map_err(|failure| map_transport_failure(&failure))?;
    let url = format!("{HOST}/game_record/app/genshin/api/index?{query}");
    let headers = overview_headers(request.grant.device_id.as_str(), ds.as_str());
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
    parse_overview(&request.account.uid, timestamp, &reply)
}

fn map_transport_failure(failure: &TransportFailure) -> GameRecordFailure {
    match failure {
        TransportFailure::Timeout => GameRecordFailure::Timeout,
        TransportFailure::Authorization | TransportFailure::Cookie => {
            GameRecordFailure::Authorization
        }
        TransportFailure::Verification(_) => GameRecordFailure::Verification,
        TransportFailure::Network | TransportFailure::Client | TransportFailure::Signing => {
            GameRecordFailure::Other("无法连接米游社战绩服务，请重试".into())
        }
        TransportFailure::Http(status) if super::is_timeout_status(*status) => {
            GameRecordFailure::Timeout
        }
        TransportFailure::Http(status) => {
            GameRecordFailure::Other(format!("米游社战绩请求失败（HTTP {status}）"))
        }
        TransportFailure::TooLarge => GameRecordFailure::Other("米游社战绩响应过大".into()),
        TransportFailure::Format | TransportFailure::MissingCode => {
            GameRecordFailure::Other("米游社战绩响应格式异常".into())
        }
    }
}

fn parse_overview(
    uid: &str,
    updated_at: u64,
    reply: &Value,
) -> Result<AccountProfileCache, GameRecordFailure> {
    match super::classify(reply).map_err(|failure| map_transport_failure(&failure))? {
        Outcome::Success => {}
        Outcome::Rejected(10102) => return Err(GameRecordFailure::Private),
        Outcome::Rejected(code) => {
            return Err(GameRecordFailure::Other(format!(
                "米游社战绩获取失败（服务代码 {code}）"
            )));
        }
    }
    let data = reply["data"]
        .as_object()
        .ok_or_else(|| GameRecordFailure::Other("米游社战绩响应格式异常".into()))?;
    let role = data.get("role");
    let stats = data.get("stats");
    let role_combat = data.get("role_combat");
    let avatars = data.get("avatars").and_then(Value::as_array);

    let nickname = role.and_then(|role| non_empty_str(&role["nickname"]));
    let region_name = role
        .and_then(|role| non_empty_str(&role["region"]))
        .and_then(|region| map_region_name(&region))
        .or_else(|| role.and_then(|role| non_empty_str(&role["region_name"])));
    let avatar_url = role
        .and_then(|role| {
            https_url(&role["game_head_icon"])
                .or_else(|| https_url(&role["AvatarUrl"]))
                .or_else(|| https_url(&role["avatar"]["icon"]))
        })
        .or_else(|| {
            avatars.and_then(|list| {
                list.first()
                    .and_then(|item| https_url(&item["icon"]).or_else(|| https_url(&item["image"])))
            })
        });
    let adventure_rank = role
        .and_then(|role| opt_u32(&role["level"]))
        .filter(|level| (1..=60).contains(level));
    let active_days = stats.and_then(|stats| opt_u32(&stats["active_day_number"]));
    let achievement_number = stats.and_then(|stats| opt_u32(&stats["achievement_number"]));
    let avatar_number = stats.and_then(|stats| opt_u32(&stats["avatar_number"]));
    let full_fetter_avatar_num = stats.and_then(|stats| opt_u32(&stats["full_fetter_avatar_num"]));
    let spiral_abyss = stats
        .and_then(|stats| non_empty_str(&stats["spiral_abyss"]))
        .filter(|value| value != "-");
    let role_combat_round = role_combat.and_then(|combat| {
        (combat["is_unlock"].as_bool() == Some(true))
            .then(|| opt_u32(&combat["max_round_id"]).filter(|round| *round > 0))
            .flatten()
    });

    Ok(AccountProfileCache {
        uid: uid.to_owned(),
        nickname,
        region_name,
        avatar_url,
        adventure_rank,
        active_days,
        achievement_number,
        avatar_number,
        full_fetter_avatar_num,
        spiral_abyss,
        role_combat_round,
        updated_at,
    })
}

fn non_empty_str(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn https_url(value: &Value) -> Option<String> {
    non_empty_str(value).filter(|url| url.starts_with("https://"))
}

fn opt_u32(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|number| u32::try_from(number).ok())
}

fn map_region_name(region: &str) -> Option<String> {
    match region {
        "cn_gf01" => Some("天空岛".to_owned()),
        "cn_qd01" => Some("世界树".to_owned()),
        other if !other.is_empty() => Some(other.to_owned()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::miyoushe::test_transport::MemoryTransport;
    use serde_json::json;

    fn sample_request() -> GameRecordRequest {
        GameRecordRequest {
            account: VerifiedAccount {
                account_id: "10001".into(),
                uid: "123456789".into(),
                revision: "rev-1".into(),
            },
            grant: CommunityGrant {
                web_cookie: "account_id=10001; cookie_token=secret".into(),
                community_cookie: None,
                device_id: "device-1".into(),
            },
        }
    }

    #[test]
    fn debug_redacts_sensitive_grant() {
        let formatted = format!("{:?}", sample_request());
        assert!(formatted.contains("123456789"));
        assert!(!formatted.contains("secret"));
        assert!(formatted.contains("[REDACTED]"));
    }

    #[tokio::test]
    async fn fetches_and_parses_full_chronicle_overview() {
        let transport = MemoryTransport::new(vec![Ok(json!({
            "retcode": 0,
            "message": "OK",
            "data": {
                "role": {
                    "nickname": "望月旅人",
                    "level": 60,
                    "region": "cn_gf01",
                    "game_head_icon": "https://upload-os-bbs.mihoyo.com/head.png"
                },
                "stats": {
                    "active_day_number": 987,
                    "achievement_number": 1606,
                    "avatar_number": 70,
                    "full_fetter_avatar_num": 26,
                    "spiral_abyss": "12-3"
                },
                "role_combat": {
                    "is_unlock": true,
                    "max_round_id": 10
                }
            }
        }))]);

        let cache = fetch_overview(&transport, sample_request())
            .await
            .unwrap_or_else(|error| panic!("unexpected failure: {error:?}"));
        assert_eq!(cache.uid, "123456789");
        assert_eq!(cache.nickname.as_deref(), Some("望月旅人"));
        assert_eq!(cache.region_name.as_deref(), Some("天空岛"));
        assert_eq!(
            cache.avatar_url.as_deref(),
            Some("https://upload-os-bbs.mihoyo.com/head.png")
        );
        assert_eq!(cache.adventure_rank, Some(60));
        assert_eq!(cache.active_days, Some(987));
        assert_eq!(cache.achievement_number, Some(1606));
        assert_eq!(cache.avatar_number, Some(70));
        assert_eq!(cache.full_fetter_avatar_num, Some(26));
        assert_eq!(cache.spiral_abyss.as_deref(), Some("12-3"));
        assert_eq!(cache.role_combat_round, Some(10));
        assert!(cache.updated_at > 0);
        let requests = transport.requests();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].url.contains("role_id=123456789&server=cn_gf01"));
        assert!(
            overview_headers("device-1", "1,2,3")
                .iter()
                .any(|&(name, value)| name == "x-requested-with" && value == "com.mihoyo.hyperion")
        );
    }

    #[tokio::test]
    async fn handles_optional_fields_and_fallback_avatar() {
        let transport = MemoryTransport::new(vec![
            Ok(json!({
                "retcode": 0,
                "data": {
                    "role": {
                        "nickname": "旅行者",
                        "level": 55,
                        "region": "cn_gf01",
                        "game_head_icon": "http://insecure.invalid/icon.png",
                        "AvatarUrl": "https://upload-os-bbs.mihoyo.com/avatar-url.png",
                        "avatar": {"icon": "https://upload-os-bbs.mihoyo.com/fallback.png"}
                    },
                    "stats": {
                        "spiral_abyss": "-"
                    },
                    "role_combat": {
                        "is_unlock": false,
                        "max_round_id": 8
                    }
                }
            })),
            Ok(json!({
                "retcode": 0,
                "data": {
                    "role": {
                        "nickname": "旅行者",
                        "level": 55,
                        "region": "cn_gf01",
                        "game_head_icon": "http://insecure.invalid/icon.png",
                        "avatar": {"icon": "https://upload-os-bbs.mihoyo.com/fallback.png"}
                    },
                    "stats": {
                        "spiral_abyss": "-"
                    },
                    "role_combat": {
                        "is_unlock": false,
                        "max_round_id": 8
                    }
                }
            })),
        ]);

        let cache = fetch_overview(&transport, sample_request())
            .await
            .unwrap_or_else(|error| panic!("unexpected failure: {error:?}"));
        assert_eq!(
            cache.avatar_url.as_deref(),
            Some("https://upload-os-bbs.mihoyo.com/avatar-url.png")
        );
        assert_eq!(cache.spiral_abyss, None);
        assert_eq!(cache.role_combat_round, None);

        let fallback = fetch_overview(&transport, sample_request())
            .await
            .unwrap_or_else(|error| panic!("unexpected failure: {error:?}"));
        assert_eq!(
            fallback.avatar_url.as_deref(),
            Some("https://upload-os-bbs.mihoyo.com/fallback.png")
        );
    }

    #[tokio::test]
    async fn classifies_private_authorization_verification_and_timeout_errors() {
        let private = MemoryTransport::new(vec![Ok(
            json!({"retcode": 10102, "message": "Data is not public"}),
        )]);
        assert_eq!(
            fetch_overview(&private, sample_request()).await,
            Err(GameRecordFailure::Private)
        );

        let auth = MemoryTransport::new(vec![Ok(
            json!({"retcode": -100, "message": "Please login"}),
        )]);
        assert_eq!(
            fetch_overview(&auth, sample_request()).await,
            Err(GameRecordFailure::Authorization)
        );

        let expired = MemoryTransport::new(vec![Ok(
            json!({"retcode": 10001, "message": "Please login"}),
        )]);
        assert_eq!(
            fetch_overview(&expired, sample_request()).await,
            Err(GameRecordFailure::Authorization)
        );

        let risk =
            MemoryTransport::new(vec![Ok(json!({"retcode": 0, "data": {"risk_code": 1034}}))]);
        assert_eq!(
            fetch_overview(&risk, sample_request()).await,
            Err(GameRecordFailure::Verification)
        );

        let risk_5003 = MemoryTransport::new(vec![Ok(
            json!({"retcode": 5003, "message": "", "data": null}),
        )]);
        assert_eq!(
            fetch_overview(&risk_5003, sample_request()).await,
            Err(GameRecordFailure::Verification)
        );

        let timeout = MemoryTransport::new(vec![Err(TransportFailure::Timeout)]);
        assert_eq!(
            fetch_overview(&timeout, sample_request()).await,
            Err(GameRecordFailure::Timeout)
        );

        let malformed = MemoryTransport::new(vec![Ok(json!({"retcode": 0, "data": null}))]);
        assert!(matches!(
            fetch_overview(&malformed, sample_request()).await,
            Err(GameRecordFailure::Other(_))
        ));
    }
}
