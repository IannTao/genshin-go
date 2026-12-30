//! `MiYouShe` Genshin battle chronicle overview protocol.
//!
//! Fetches the verified official character's nickname, avatar, adventure rank,
//! active days, achievement total, friendship count, Spiral Abyss, and
//! Imaginarium Theater summary using the shared `MiYouShe` transport and risk
//! classification.

use super::Transport;
use super::record_client::{RecordClient, RecordCopy, RecordFailure, RecordRequest};
use crate::local_db::CommunityGrant;
use crate::model::{AccountProfileCache, VerifiedAccount};
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;

const OVERVIEW_PATH: &str = "/game_record/app/genshin/api/index";
const COPY: RecordCopy = RecordCopy {
    label: "米游社战绩",
    connect: "米游社战绩服务",
    timeout: "连接米游社战绩服务",
};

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

/// Fetches and parses the battle chronicle overview for `request.account.uid`.
pub async fn fetch_overview(
    client: &RecordClient,
    transport: &dyn Transport,
    request: GameRecordRequest,
) -> Result<AccountProfileCache, GameRecordFailure> {
    let updated_at =
        super::unix_seconds().ok_or_else(|| map_record_failure(RecordFailure::Clock))?;
    let reply = client
        .fetch(
            transport,
            RecordRequest {
                path: OVERVIEW_PATH,
                uid: request.account.uid.as_str(),
                cookie: request.grant.web_cookie.as_str(),
                device_id: request.grant.device_id.as_str(),
            },
        )
        .await
        .map_err(map_record_failure)?;
    parse_overview(&request.account.uid, updated_at, &reply)
}

fn map_record_failure(failure: RecordFailure) -> GameRecordFailure {
    match failure {
        RecordFailure::Authorization => GameRecordFailure::Authorization,
        RecordFailure::Verification(_) => GameRecordFailure::Verification,
        RecordFailure::Timeout => GameRecordFailure::Timeout,
        RecordFailure::Rejected(10102) => GameRecordFailure::Private,
        other => GameRecordFailure::Other(other.translate(&COPY)),
    }
}

fn parse_overview(
    uid: &str,
    updated_at: u64,
    reply: &Value,
) -> Result<AccountProfileCache, GameRecordFailure> {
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
    use crate::miyoushe::test_transport::{MemoryTransport, Recorded};
    use serde_json::json;

    fn fp_reply(device_fp: &str) -> Value {
        json!({
            "retcode": 0,
            "message": "OK",
            "data": {"code": 200, "device_fp": device_fp, "msg": "ok"}
        })
    }

    fn scripted(reply: Result<Value, crate::miyoushe::Failure>) -> MemoryTransport {
        MemoryTransport::new(vec![Ok(fp_reply("fpoverview12")), reply])
    }

    fn header<'a>(recorded: &'a Recorded, name: &str) -> Option<&'a str> {
        recorded
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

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
        let transport = scripted(Ok(json!({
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
        })));

        let cache = fetch_overview(&RecordClient::new(), &transport, sample_request())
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
        assert_eq!(requests.len(), 2);
        let overview = &requests[1];
        assert!(overview.url.contains("role_id=123456789&server=cn_gf01"));
        assert!(overview.url.contains("/game_record/app/genshin/api/index?"));
        assert_eq!(header(overview, "x-rpc-device_id"), Some("device-1"));
        assert_eq!(header(overview, "x-rpc-device_fp"), Some("fpoverview12"));
        assert_eq!(
            header(overview, "x-requested-with"),
            Some("com.mihoyo.hyperion")
        );
    }

    #[tokio::test]
    async fn handles_optional_fields_and_fallback_avatar() {
        let transport = MemoryTransport::new(vec![
            Ok(fp_reply("fpoverview12")),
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

        let client = RecordClient::new();
        let cache = fetch_overview(&client, &transport, sample_request())
            .await
            .unwrap_or_else(|error| panic!("unexpected failure: {error:?}"));
        assert_eq!(
            cache.avatar_url.as_deref(),
            Some("https://upload-os-bbs.mihoyo.com/avatar-url.png")
        );
        assert_eq!(cache.spiral_abyss, None);
        assert_eq!(cache.role_combat_round, None);

        let fallback = fetch_overview(&client, &transport, sample_request())
            .await
            .unwrap_or_else(|error| panic!("unexpected failure: {error:?}"));
        assert_eq!(
            fallback.avatar_url.as_deref(),
            Some("https://upload-os-bbs.mihoyo.com/fallback.png")
        );
        assert_eq!(
            transport
                .requests()
                .iter()
                .filter(|request| request.url.contains("getFp"))
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn classifies_private_authorization_verification_and_timeout_errors() {
        use crate::miyoushe::Failure as TransportFailure;

        let private = scripted(Ok(
            json!({"retcode": 10102, "message": "Data is not public"}),
        ));
        assert_eq!(
            fetch_overview(&RecordClient::new(), &private, sample_request()).await,
            Err(GameRecordFailure::Private)
        );

        let auth = scripted(Ok(json!({"retcode": -100, "message": "Please login"})));
        assert_eq!(
            fetch_overview(&RecordClient::new(), &auth, sample_request()).await,
            Err(GameRecordFailure::Authorization)
        );

        let expired = scripted(Ok(json!({"retcode": 10001, "message": "Please login"})));
        assert_eq!(
            fetch_overview(&RecordClient::new(), &expired, sample_request()).await,
            Err(GameRecordFailure::Authorization)
        );

        let risk = scripted(Ok(json!({"retcode": 0, "data": {"risk_code": 1034}})));
        assert_eq!(
            fetch_overview(&RecordClient::new(), &risk, sample_request()).await,
            Err(GameRecordFailure::Verification)
        );

        let risk_5003 = scripted(Ok(json!({"retcode": 5003, "message": "", "data": null})));
        assert_eq!(
            fetch_overview(&RecordClient::new(), &risk_5003, sample_request()).await,
            Err(GameRecordFailure::Verification)
        );

        let timeout = scripted(Err(TransportFailure::Timeout));
        assert_eq!(
            fetch_overview(&RecordClient::new(), &timeout, sample_request()).await,
            Err(GameRecordFailure::Timeout)
        );

        let malformed = scripted(Ok(json!({"retcode": 0, "data": null})));
        assert!(matches!(
            fetch_overview(&RecordClient::new(), &malformed, sample_request()).await,
            Err(GameRecordFailure::Other(_))
        ));
    }
}
