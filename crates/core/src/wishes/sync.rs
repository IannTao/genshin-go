//! Incremental official `getGachaLog` pagination for all Genshin wish pools.
//!
//! Each pool is paged newest-first with `end_id`; once a record already known
//! for the response UID is reached, paging stops for that pool. Requests use
//! the shared bounded [`crate::http::Transport`], throttle gently between
//! calls, back off on rate limiting (`retcode = -110`), honor cancellation,
//! and keep the `authkey` credential out of every error value.

use super::archive::{Pool, Wish};
use super::gacha::GachaLink;
use crate::http::{Error as HttpError, Transport};
use crate::model::validate_uid;
use serde_json::{Map, Value, json};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

/// Maximum accepted response body for one page.
pub const MAX_RESPONSE_BYTES: usize = 512 * 1024;

/// Ordered pool codes synchronized for one cache link.
pub const POOL_CODES: [(&str, Pool); 5] = [
    ("301", Pool::Character),
    ("302", Pool::Weapon),
    ("200", Pool::Standard),
    ("100", Pool::Beginner),
    ("500", Pool::ChronicledAndLightrace),
];

/// Structured failure of one wish sync; never contains `authkey`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncError {
    /// The user cancelled before the next request or write.
    Cancelled,
    /// No configured, discovered, or log-referenced game directory exists.
    GameDirNotFound,
    /// The game directory exists but its web cache file cannot be used.
    CacheUnavailable,
    /// The cache exists but contains no valid official wish-history link.
    HistoryNotOpened,
    /// The link credential expired or was rejected by the official service.
    AuthExpired,
    /// The official service kept rate limiting after bounded retries.
    RateLimited,
    /// The bounded HTTP transport failed.
    Network(HttpError),
    /// The official response body was not valid JSON.
    InvalidJson,
    /// The official response did not match the wish protocol.
    Malformed,
    /// The official service rejected the request with a non-zero `retcode`.
    Rejected {
        /// Safe numeric `retcode` returned by the official service.
        retcode: i64,
    },
    /// The cache record belongs to another UID than the selected data space.
    UidMismatch {
        /// UID currently selected by the user.
        active_uid: String,
        /// UID reported by the fetched records or cache.
        cached_uid: String,
    },
    /// Reading locally known records failed.
    LocalData,
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Cancelled => "已取消祈愿记录同步",
            Self::GameDirNotFound => "未找到游戏目录",
            Self::CacheUnavailable => "未找到游戏内祈愿缓存",
            Self::HistoryNotOpened => "未在游戏中打开祈愿历史记录",
            Self::AuthExpired => "祈愿记录链接已过期",
            Self::RateLimited => "请求过于频繁",
            Self::Network(error) => match error {
                HttpError::Timeout => "连接祈愿服务超时",
                HttpError::Connect => "网络连接异常",
                HttpError::Status(_) => "祈愿服务返回非成功状态码",
                HttpError::TooLarge { .. } => "祈愿服务响应内容过大",
                HttpError::Response => "祈愿服务响应读取失败",
                HttpError::Client => "网络客户端初始化失败",
                HttpError::Unsupported => "当前平台不支持网络同步祈愿记录",
            },
            Self::InvalidJson => "祈愿服务响应无法解析",
            Self::Malformed => "祈愿服务响应格式异常",
            Self::Rejected { .. } => "祈愿服务返回异常",
            Self::UidMismatch { .. } => "祈愿记录 UID 与当前 UID 不一致",
            Self::LocalData => "无法读取本机祈愿记录",
        })
    }
}

impl std::error::Error for SyncError {}

/// Tunable sync pacing and endpoint override.
#[derive(Clone, Debug)]
pub struct SyncOptions {
    /// Number of records requested per page.
    pub page_size: usize,
    /// Gentle delay between requests.
    pub interval: Duration,
    /// Initial backoff delay after `retcode = -110`.
    pub rate_limit_backoff: Duration,
    /// Maximum retries for one rate-limited request.
    pub rate_limit_retries: usize,
    /// Safety upper bound on pages fetched for a single pool.
    pub max_pages_per_pool: usize,
    /// Loopback HTTP fixture endpoint override.
    pub endpoint_override: Option<String>,
}

impl Default for SyncOptions {
    fn default() -> Self {
        Self {
            page_size: 20,
            interval: Duration::from_millis(300),
            rate_limit_backoff: Duration::from_secs(1),
            rate_limit_retries: 3,
            max_pages_per_pool: 1_000,
            endpoint_override: None,
        }
    }
}

impl SyncOptions {
    /// Reads and validates the loopback API override from the environment.
    pub fn endpoint_override_from_env() -> Option<String> {
        let raw = std::env::var(super::sync::API_ENDPOINT_ENV).ok()?;
        match super::gacha::validate_loopback_endpoint(&raw) {
            Ok(base) => Some(base),
            Err(error) => {
                log::warn!("忽略无效的祈愿接口覆盖地址：{error}");
                None
            }
        }
    }

    /// Returns options tuned for instant local loopback fixture tests.
    pub fn loopback(endpoint: String) -> Self {
        Self {
            interval: Duration::ZERO,
            rate_limit_backoff: Duration::from_millis(10),
            endpoint_override: Some(endpoint),
            ..Self::default()
        }
    }
}

/// Progress update emitted before each pool and after new records arrive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncProgress {
    /// Pool currently being synchronized.
    pub pool: Pool,
    /// One-based pool position among [`POOL_CODES`].
    pub pool_index: usize,
    /// Total pool count.
    pub pool_total: usize,
    /// New records fetched so far in this sync run.
    pub fetched: usize,
}

/// Result of one incremental pull; the caller stores wishes transactionally.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncResult {
    /// UID reported by the fetched records, when at least one was seen.
    pub uid: Option<String>,
    /// New records not present in the locally known set.
    pub wishes: Vec<Wish>,
    /// Number of HTTP requests issued (including rate-limit retries).
    pub requests: usize,
}

const API_ENDPOINT_ENV: &str = "GENSHIN_GO_WISH_API_URL";

/// Pulls new records across all pools, stopping each pool at known records.
pub async fn sync_gacha<T: Transport>(
    transport: &T,
    link: &GachaLink,
    active_uid: Option<&str>,
    existing_ids: &dyn Fn(&str) -> Result<Vec<String>, String>,
    cancel: &dyn Fn() -> bool,
    progress: &dyn Fn(SyncProgress),
    options: &SyncOptions,
) -> Result<SyncResult, SyncError> {
    if cancel() {
        return Err(SyncError::Cancelled);
    }
    let mut known: HashMap<String, HashSet<String>> = HashMap::new();
    let mut uid: Option<String> = None;
    let mut wishes = Vec::new();
    let mut requests = 0usize;

    for (pool_offset, (gacha_type, pool)) in POOL_CODES.iter().enumerate() {
        if cancel() {
            return Err(SyncError::Cancelled);
        }
        progress(SyncProgress {
            pool: *pool,
            pool_index: pool_offset + 1,
            pool_total: POOL_CODES.len(),
            fetched: wishes.len(),
        });
        if requests > 0 {
            sleep_cancellable(options.interval, cancel).await?;
        }
        let mut end_id: Option<String> = None;
        for _page in 0..options.max_pages_per_pool {
            if cancel() {
                return Err(SyncError::Cancelled);
            }
            let request_url = link
                .request_url(
                    gacha_type,
                    end_id.as_deref(),
                    options.endpoint_override.as_deref(),
                )
                .map_err(|_| SyncError::Malformed)?;
            let value = fetch_page(transport, &request_url, cancel, options, &mut requests).await?;
            if cancel() {
                return Err(SyncError::Cancelled);
            }
            let data = value.get("data");
            let response_uid = data
                .and_then(|data| data.get("uid"))
                .and_then(text_or_number)
                .filter(|uid| !uid.is_empty());
            if let Some(response_uid) = response_uid.as_deref() {
                observe_uid(response_uid, active_uid, existing_ids, &mut uid, &mut known)?;
            }
            let list = data
                .and_then(|data| data.get("list"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut stop_pool = list.is_empty() || list.len() < options.page_size;
            let mut next_end_id: Option<String> = None;
            for item in &list {
                if cancel() {
                    return Err(SyncError::Cancelled);
                }
                let item_uid = item
                    .get("uid")
                    .and_then(text_or_number)
                    .filter(|uid| !uid.is_empty())
                    .or_else(|| uid.clone())
                    .ok_or(SyncError::Malformed)?;
                observe_uid(&item_uid, active_uid, existing_ids, &mut uid, &mut known)?;
                let (wish, raw_id) = parse_item(&item_uid, item)?;
                let known_for_uid = known.get_mut(&item_uid).ok_or(SyncError::Malformed)?;
                if known_for_uid.contains(&wish.id) {
                    stop_pool = true;
                    break;
                }
                known_for_uid.insert(wish.id.clone());
                next_end_id = Some(raw_id);
                wishes.push(wish);
                progress(SyncProgress {
                    pool: *pool,
                    pool_index: pool_offset + 1,
                    pool_total: POOL_CODES.len(),
                    fetched: wishes.len(),
                });
            }
            if stop_pool || next_end_id.is_none() {
                break;
            }
            end_id = next_end_id;
        }
    }
    Ok(SyncResult {
        uid,
        wishes,
        requests,
    })
}

fn observe_uid(
    candidate: &str,
    active_uid: Option<&str>,
    existing_ids: &dyn Fn(&str) -> Result<Vec<String>, String>,
    uid: &mut Option<String>,
    known: &mut HashMap<String, HashSet<String>>,
) -> Result<(), SyncError> {
    validate_uid(candidate).map_err(|_| SyncError::Malformed)?;
    if let Some(current) = uid {
        if current != candidate {
            return Err(SyncError::Malformed);
        }
        return Ok(());
    }
    if let Some(active) = active_uid
        && active != candidate
    {
        return Err(SyncError::UidMismatch {
            active_uid: active.to_owned(),
            cached_uid: candidate.to_owned(),
        });
    }
    let ids = existing_ids(candidate).map_err(|_| SyncError::LocalData)?;
    known.insert(candidate.to_owned(), ids.into_iter().collect());
    *uid = Some(candidate.to_owned());
    Ok(())
}

async fn fetch_page<T: Transport>(
    transport: &T,
    url: &str,
    cancel: &dyn Fn() -> bool,
    options: &SyncOptions,
    requests: &mut usize,
) -> Result<Value, SyncError> {
    let mut retries = 0usize;
    loop {
        if cancel() {
            return Err(SyncError::Cancelled);
        }
        *requests = requests.saturating_add(1);
        let body = transport
            .get(url, MAX_RESPONSE_BYTES)
            .await
            .map_err(SyncError::Network)?;
        if cancel() {
            return Err(SyncError::Cancelled);
        }
        let value: Value = serde_json::from_slice(&body).map_err(|_| SyncError::InvalidJson)?;
        let retcode = retcode_of(&value).ok_or(SyncError::Malformed)?;
        match retcode {
            0 => return Ok(value),
            -101 | -100 => return Err(SyncError::AuthExpired),
            -110 => {
                if retries >= options.rate_limit_retries {
                    return Err(SyncError::RateLimited);
                }
                let shift = u32::try_from(retries.min(4)).unwrap_or(0);
                let factor = 1_u32 << shift;
                retries += 1;
                sleep_cancellable(options.rate_limit_backoff.saturating_mul(factor), cancel)
                    .await?;
            }
            retcode => return Err(SyncError::Rejected { retcode }),
        }
    }
}

fn retcode_of(value: &Value) -> Option<i64> {
    let value = value.get("retcode")?;
    value.as_i64().or_else(|| {
        value
            .as_str()
            .and_then(|text| text.trim().parse::<i64>().ok())
    })
}

async fn sleep_cancellable(duration: Duration, cancel: &dyn Fn() -> bool) -> Result<(), SyncError> {
    let mut remaining = duration;
    while !remaining.is_zero() {
        if cancel() {
            return Err(SyncError::Cancelled);
        }
        let step = remaining.min(Duration::from_millis(25));
        tokio::time::sleep(step).await;
        remaining = remaining.saturating_sub(step);
    }
    if cancel() {
        Err(SyncError::Cancelled)
    } else {
        Ok(())
    }
}

fn text_or_number(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.trim().to_owned()),
        Value::Number(number) => number.as_u64().map(|value| value.to_string()),
        _ => None,
    }
}

fn parse_item(_uid: &str, item: &Value) -> Result<(Wish, String), SyncError> {
    let object: &Map<String, Value> = item.as_object().ok_or(SyncError::Malformed)?;
    let raw_id = object
        .get("id")
        .and_then(text_or_number)
        .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
        .ok_or(SyncError::Malformed)?;
    let gacha_type = object
        .get("gacha_type")
        .and_then(text_or_number)
        .ok_or(SyncError::Malformed)?;
    let uigf_gacha_type = if gacha_type == "400" {
        "301"
    } else {
        gacha_type.as_str()
    };
    let item_id = object
        .get("item_id")
        .and_then(text_or_number)
        .unwrap_or_default();
    let mut value = json!({
        "id": raw_id,
        "time": object.get("time").and_then(text_or_number).ok_or(SyncError::Malformed)?,
        "item_id": item_id,
        "gacha_type": gacha_type,
        "uigf_gacha_type": uigf_gacha_type,
    });
    let Some(fields) = value.as_object_mut() else {
        return Err(SyncError::Malformed);
    };
    for name in ["name", "rank_type", "item_type", "count"] {
        if let Some(text) = object.get(name).and_then(text_or_number) {
            fields.insert(name.to_owned(), Value::String(text));
        }
    }
    let mut wish: Wish = serde_json::from_value(value).map_err(|_| SyncError::Malformed)?;
    wish.normalize(8).map_err(|_| SyncError::Malformed)?;
    Ok((wish, raw_id))
}

/// Maps a structured sync failure to player-facing copy without credentials.
pub fn player_message(error: &SyncError) -> String {
    match error {
        SyncError::Cancelled => "已取消祈愿记录同步，本次结果未写入".to_owned(),
        SyncError::GameDirNotFound => "未找到游戏目录，请先在游戏管理中设置游戏目录".to_owned(),
        SyncError::CacheUnavailable => {
            "未找到游戏内祈愿缓存，请在游戏内打开祈愿历史记录后重试".to_owned()
        }
        SyncError::HistoryNotOpened => {
            "未在游戏内打开祈愿历史记录，请打开祈愿历史记录后重试".to_owned()
        }
        SyncError::AuthExpired => {
            "祈愿记录链接已过期，请在游戏内重新打开祈愿历史记录后重试".to_owned()
        }
        SyncError::RateLimited => "请求过于频繁，请稍后重试".to_owned(),
        SyncError::Network(error) => match error {
            HttpError::Timeout => "连接祈愿服务超时，请检查网络后重试".to_owned(),
            HttpError::Connect => "网络连接异常，请检查网络后重试".to_owned(),
            HttpError::Status(status) => {
                format!("祈愿服务返回 HTTP {status}，请稍后重试")
            }
            HttpError::TooLarge { .. } => "祈愿服务响应内容过大，请稍后重试".to_owned(),
            HttpError::Response => "祈愿服务响应读取失败，请检查网络后重试".to_owned(),
            HttpError::Client => "网络客户端初始化失败，请稍后重试".to_owned(),
            HttpError::Unsupported => "当前平台不支持网络同步祈愿记录".to_owned(),
        },
        SyncError::InvalidJson => "祈愿服务返回内容无法解析，请稍后重试".to_owned(),
        SyncError::Malformed => "祈愿服务响应格式异常，请稍后重试".to_owned(),
        SyncError::Rejected { retcode } => {
            format!("祈愿服务返回异常（错误码 {retcode}），请稍后重试")
        }
        SyncError::UidMismatch {
            active_uid,
            cached_uid,
        } => format!(
            "游戏内祈愿记录属于 UID {cached_uid}，当前已选 UID {active_uid}，请先切换至 UID {cached_uid} 后再同步"
        ),
        SyncError::LocalData => "无法读取本机祈愿记录，请稍后重试".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Error as HttpError;
    use std::future::Future;

    struct ScriptedTransport {
        replies: std::cell::RefCell<std::collections::VecDeque<Result<Vec<u8>, HttpError>>>,
        urls: std::cell::RefCell<Vec<String>>,
        calls: std::cell::Cell<usize>,
    }

    impl ScriptedTransport {
        fn new(replies: impl IntoIterator<Item = Result<Vec<u8>, HttpError>>) -> Self {
            Self {
                replies: std::cell::RefCell::new(replies.into_iter().collect()),
                urls: std::cell::RefCell::new(Vec::new()),
                calls: std::cell::Cell::new(0),
            }
        }

        fn calls(&self) -> usize {
            self.calls.get()
        }
    }

    impl Transport for ScriptedTransport {
        fn get(
            &self,
            url: &str,
            _max_bytes: usize,
        ) -> impl Future<Output = Result<Vec<u8>, HttpError>> {
            self.urls.borrow_mut().push(url.to_owned());
            self.calls.set(self.calls.get() + 1);
            let reply = self
                .replies
                .borrow_mut()
                .pop_front()
                .unwrap_or(Err(HttpError::Response));
            async move { reply }
        }
    }

    fn link() -> Result<GachaLink, String> {
        GachaLink::parse(
            "https://public-operation-hk4e.mihoyo.com/gacha_info/api/getGachaLog?authkey_ver=1&sign_type=2&game_biz=hk4e_cn&region=cn_gf01&lang=zh-cn&authkey=test-secret-token",
        )
        .ok_or_else(|| "expected official link".to_owned())
    }

    fn item(uid: &str, id: &str, time: &str, gacha_type: &str, rank: &str) -> Value {
        json!({
            "uid": uid,
            "gacha_type": gacha_type,
            "item_id": "10000002",
            "count": "1",
            "time": time,
            "name": "神里绫华",
            "lang": "zh-cn",
            "item_type": "角色",
            "rank_type": rank,
            "id": id
        })
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "test helper keeps JSON page call sites concise"
    )]
    fn page_json(uid: &str, list: Vec<Value>) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "retcode": 0,
            "message": "OK",
            "data": { "uid": uid, "page": "1", "size": "20", "total": "0", "list": list }
        }))
        .unwrap_or_default()
    }

    #[tokio::test]
    async fn pages_all_pools_maps_types_and_stops_pool_at_existing_record() -> Result<(), String> {
        let uid = "123456789";
        let first = page_json(
            uid,
            vec![
                item(
                    uid,
                    "1000000000000000003",
                    "2025-10-09 16:00:02",
                    "400",
                    "5",
                ),
                item(
                    uid,
                    "1000000000000000002",
                    "2025-10-09 16:00:01",
                    "400",
                    "3",
                ),
            ],
        );
        let second = page_json(
            uid,
            vec![item(
                uid,
                "1000000000000000001",
                "2025-10-09 16:00:00",
                "301",
                "4",
            )],
        );
        let empty = page_json(uid, Vec::new());
        let transport = ScriptedTransport::new([
            Ok(first),
            Ok(second),
            Ok(empty.clone()),
            Ok(empty.clone()),
            Ok(empty.clone()),
            Ok(empty),
        ]);
        let seen = std::cell::RefCell::new(Vec::new());
        let progress = |update: SyncProgress| seen.borrow_mut().push(update);
        let options = SyncOptions {
            page_size: 2,
            interval: Duration::ZERO,
            ..Default::default()
        };
        let result = sync_gacha(
            &transport,
            &link()?,
            Some(uid),
            &|_| Ok(vec!["1000000000000000001".to_owned()]),
            &|| false,
            &progress,
            &options,
        )
        .await
        .map_err(|error| error.to_string())?;
        assert_eq!(result.uid.as_deref(), Some(uid));
        assert_eq!(result.wishes.len(), 2);
        let wish = &result.wishes[0];
        assert_eq!(wish.id, "1000000000000000003");
        assert_eq!(wish.time, "2025-10-09 08:00:02");
        assert_eq!(wish.banner_code(), "400");
        assert_eq!(wish.uigf_gacha_type(), "301");
        assert_eq!(result.requests, 6);
        let urls = transport.urls.borrow();
        assert!(urls[0].contains("gacha_type=301"));
        assert!(urls[1].contains("end_id=1000000000000000002"));
        assert!(urls[2].contains("gacha_type=302"));
        for url in urls.iter() {
            assert!(url.contains("authkey=test-secret-token"));
        }
        assert!(
            seen.borrow()
                .iter()
                .any(|update| update.pool == Pool::Character && update.fetched == 2)
        );
        assert!(
            seen.borrow()
                .iter()
                .any(|update| update.pool == Pool::Weapon)
        );
        Ok(())
    }

    #[tokio::test]
    async fn retries_rate_limit_with_backoff_and_maps_auth_expiry_and_cancel() -> Result<(), String>
    {
        let uid = "123456789";
        let rate = serde_json::to_vec(&json!({"retcode": -110, "message": "visit too frequently"}))
            .map_err(|error| error.to_string())?;
        let ok = page_json(uid, vec![item(uid, "1", "2025-10-09 16:00:00", "301", "3")]);
        let empty = page_json(uid, Vec::new());
        let transport = ScriptedTransport::new([
            Ok(rate.clone()),
            Ok(rate.clone()),
            Ok(ok.clone()),
            Ok(empty.clone()),
            Ok(empty.clone()),
            Ok(empty.clone()),
            Ok(empty),
        ]);
        let options = SyncOptions {
            interval: Duration::ZERO,
            rate_limit_backoff: Duration::ZERO,
            rate_limit_retries: 2,
            ..Default::default()
        };
        let result = sync_gacha(
            &transport,
            &link()?,
            None,
            &|_| Ok(Vec::new()),
            &|| false,
            &|_| {},
            &options,
        )
        .await
        .map_err(|error| error.to_string())?;
        assert_eq!(result.wishes.len(), 1);
        assert_eq!(transport.calls(), 7);
        assert_eq!(
            transport
                .urls
                .borrow()
                .iter()
                .filter(|url| url.contains("gacha_type=301"))
                .count(),
            3
        );

        let expired = serde_json::to_vec(&json!({"retcode": -101, "message": "authkey timeout"}))
            .map_err(|error| error.to_string())?;
        let transport = ScriptedTransport::new([Ok(expired)]);
        let error = sync_gacha(
            &transport,
            &link()?,
            None,
            &|_| Ok(Vec::new()),
            &|| false,
            &|_| {},
            &SyncOptions {
                interval: Duration::ZERO,
                ..Default::default()
            },
        )
        .await
        .err()
        .ok_or("expected auth expiry")?;
        assert_eq!(error, SyncError::AuthExpired);
        assert!(!error.to_string().contains("test-secret-token"));

        let transport = ScriptedTransport::new([Ok(ok), Ok(rate.clone())]);
        let cancel_after_call = || transport.calls() >= 1;
        let error = sync_gacha(
            &transport,
            &link()?,
            None,
            &|_| Ok(Vec::new()),
            &cancel_after_call,
            &|_| {},
            &options,
        )
        .await
        .err()
        .ok_or("expected cancellation")?;
        assert_eq!(error, SyncError::Cancelled);

        let transport = ScriptedTransport::new([Ok(rate)]);
        let error = sync_gacha(
            &transport,
            &link()?,
            None,
            &|_| Ok(Vec::new()),
            &|| false,
            &|_| {},
            &SyncOptions {
                interval: Duration::ZERO,
                rate_limit_backoff: Duration::ZERO,
                rate_limit_retries: 0,
                ..Default::default()
            },
        )
        .await
        .err()
        .ok_or("expected rate limit")?;
        assert_eq!(error, SyncError::RateLimited);
        Ok(())
    }

    #[tokio::test]
    async fn refuses_uid_mismatch_and_auto_accepts_unselected_uid() -> Result<(), String> {
        let uid = "123456789";
        let reply = page_json(uid, vec![item(uid, "1", "2025-10-09 16:00:00", "301", "3")]);
        let transport = ScriptedTransport::new([Ok(reply.clone())]);
        let error = sync_gacha(
            &transport,
            &link()?,
            Some("987654321"),
            &|_| Err("must not load on mismatch".into()),
            &|| false,
            &|_| {},
            &SyncOptions {
                interval: Duration::ZERO,
                ..Default::default()
            },
        )
        .await
        .err()
        .ok_or("expected mismatch")?;
        assert_eq!(
            error,
            SyncError::UidMismatch {
                active_uid: "987654321".into(),
                cached_uid: uid.into()
            }
        );
        let message = player_message(&error);
        assert!(message.contains("123456789") && message.contains("987654321"));
        assert!(!message.contains("test-secret-token"));

        let empty = page_json(uid, Vec::new());
        let transport = ScriptedTransport::new([
            Ok(reply),
            Ok(empty.clone()),
            Ok(empty.clone()),
            Ok(empty.clone()),
            Ok(empty),
        ]);
        let loaded = std::cell::Cell::new(0);
        let result = sync_gacha(
            &transport,
            &link()?,
            None,
            &|candidate| {
                assert_eq!(candidate, uid);
                loaded.set(loaded.get() + 1);
                Ok(Vec::new())
            },
            &|| false,
            &|_| {},
            &SyncOptions {
                interval: Duration::ZERO,
                ..Default::default()
            },
        )
        .await
        .map_err(|error| error.to_string())?;
        assert_eq!(loaded.get(), 1);
        assert_eq!(result.uid.as_deref(), Some(uid));
        assert_eq!(result.wishes.len(), 1);
        Ok(())
    }

    #[tokio::test]
    async fn loopback_http_fixture_uses_shared_transport() -> Result<(), String> {
        use crate::http::{Client, Config};
        use tokio::{
            io::{AsyncReadExt as _, AsyncWriteExt as _},
            net::TcpListener,
        };
        let uid = "123456789";
        let body = page_json(
            uid,
            vec![item(uid, "42", "2025-10-09 16:00:00", "301", "5")],
        );
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|error| format!("bind loopback failed: {error}"))?;
        let address = listener
            .local_addr()
            .map_err(|error| format!("local addr failed: {error}"))?;
        let seen_query = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen_clone = std::sync::Arc::clone(&seen_query);
        let task = tokio::spawn(async move {
            for _ in 0..5 {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let body = body.clone();
                let seen = std::sync::Arc::clone(&seen_clone);
                tokio::spawn(async move {
                    let mut buffer = [0_u8; 2048];
                    let read = socket.read(&mut buffer).await.unwrap_or(0);
                    let request = String::from_utf8_lossy(&buffer[..read]);
                    if let Some(line) = request.lines().next()
                        && let Some(target) = line.split_whitespace().nth(1)
                        && let Ok(mut guard) = seen.lock()
                    {
                        guard.push(target.to_owned());
                    }
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(head.as_bytes()).await;
                    let _ = socket.write_all(&body).await;
                    let _ = socket.flush().await;
                });
            }
        });
        let base = format!("http://{address}/gacha_info/api/getGachaLog");
        let transport = Client::new(Config {
            redirect_limit: 0,
            timeout: Some(Duration::from_secs(5)),
            ..Config::default()
        });
        let options = SyncOptions {
            interval: Duration::ZERO,
            endpoint_override: Some(base),
            max_pages_per_pool: 1,
            ..Default::default()
        };
        let result = sync_gacha(
            &transport,
            &link()?,
            None,
            &|_| Ok(Vec::new()),
            &|| false,
            &|_| {},
            &options,
        )
        .await
        .map_err(|error| error.to_string())?;
        assert_eq!(result.wishes.len(), 1);
        let seen = seen_query.lock().map_err(|_| "mutex poisoned".to_owned())?;
        assert_eq!(seen.len(), 5);
        for target in seen.iter() {
            assert!(target.contains("gacha_type="));
            assert!(target.contains("authkey=test-secret-token"));
        }
        task.abort();
        Ok(())
    }

    #[tokio::test]
    async fn accepts_official_items_with_empty_item_id() -> Result<(), String> {
        let uid = "123456789";
        let mut official = item(
            uid,
            "1000000000000000001",
            "2025-10-09 16:00:00",
            "301",
            "5",
        );
        if let Some(object) = official.as_object_mut() {
            object.insert("item_id".to_owned(), Value::String(String::new()));
        }
        let empty = page_json(uid, Vec::new());
        let transport = ScriptedTransport::new([
            Ok(page_json(uid, vec![official])),
            Ok(empty.clone()),
            Ok(empty.clone()),
            Ok(empty.clone()),
            Ok(empty),
        ]);
        let result = sync_gacha(
            &transport,
            &link()?,
            Some(uid),
            &|_| Ok(Vec::new()),
            &|| false,
            &|_| {},
            &SyncOptions {
                interval: Duration::ZERO,
                ..Default::default()
            },
        )
        .await
        .map_err(|error| error.to_string())?;
        assert_eq!(result.wishes.len(), 1);
        assert_eq!(result.wishes[0].item_id(), "");
        assert_eq!(result.wishes[0].name(), Some("神里绫华"));
        Ok(())
    }

    #[tokio::test]
    async fn classifies_invalid_json_rejected_retcode_and_http_status_without_secret()
    -> Result<(), String> {
        let options = SyncOptions {
            interval: Duration::ZERO,
            rate_limit_backoff: Duration::ZERO,
            max_pages_per_pool: 1,
            ..Default::default()
        };
        let invalid = ScriptedTransport::new([Ok(b"<html>bad gateway</html>".to_vec())]);
        let error = sync_gacha(
            &invalid,
            &link()?,
            None,
            &|_| Ok(Vec::new()),
            &|| false,
            &|_| {},
            &options,
        )
        .await
        .err()
        .ok_or("expected invalid json")?;
        assert_eq!(error, SyncError::InvalidJson);
        let message = player_message(&error);
        assert!(message.contains("无法解析"), "{message}");
        assert!(!message.contains("test-secret-token"));

        let rejected_body = serde_json::to_vec(&json!({
            "retcode": 400_001,
            "message": "request rejected"
        }))
        .map_err(|error| error.to_string())?;
        let rejected = ScriptedTransport::new([Ok(rejected_body)]);
        let error = sync_gacha(
            &rejected,
            &link()?,
            None,
            &|_| Ok(Vec::new()),
            &|| false,
            &|_| {},
            &options,
        )
        .await
        .err()
        .ok_or("expected rejected retcode")?;
        assert_eq!(error, SyncError::Rejected { retcode: 400_001 });
        let message = player_message(&error);
        assert!(message.contains("400001"), "{message}");
        assert!(!message.contains("test-secret-token"));
        assert!(!message.contains("http"));

        let status = SyncError::Network(HttpError::Status(503));
        let message = player_message(&status);
        assert!(message.contains("HTTP 503"), "{message}");
        assert!(!message.contains("test-secret-token"));
        assert_ne!(
            message,
            player_message(&SyncError::Network(HttpError::Connect))
        );
        assert_ne!(
            message,
            player_message(&SyncError::Network(HttpError::Timeout))
        );
        Ok(())
    }

    #[test]
    fn maps_network_and_malformed_errors_without_secret() {
        let error = SyncError::Network(HttpError::Connect);
        assert!(!player_message(&error).contains("test-secret-token"));
        let error = SyncError::Malformed;
        assert!(!player_message(&error).contains("http"));
        assert!(!player_message(&error).contains("test-secret-token"));
    }
}
