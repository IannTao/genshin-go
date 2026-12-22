//! Official Genshin Impact wish-history link validation and cache scanning.
//!
//! The cached link carries a short-lived `authkey`; every value here stays in
//! memory only and its debug representation is redacted so the credential
//! never reaches logs, notices, archives, or the local database.

use std::fmt;

/// Server region encoded by an official wish-history link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameBiz {
    /// Mainland China server (`hk4e_cn`).
    Cn,
    /// International server (`hk4e_global`).
    Global,
}

impl GameBiz {
    /// Returns the official `game_biz` query value.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Cn => "hk4e_cn",
            Self::Global => "hk4e_global",
        }
    }

    /// Parses an official `game_biz` query value.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "hk4e_cn" => Some(Self::Cn),
            "hk4e_global" => Some(Self::Global),
            _ => None,
        }
    }

    /// Returns the canonical official `getGachaLog` endpoint for this region.
    pub const fn endpoint(self) -> &'static str {
        match self {
            Self::Cn => "https://public-operation-hk4e.mihoyo.com/gacha_info/api/getGachaLog",
            Self::Global => {
                "https://public-operation-hk4e-sg.hoyoverse.com/gacha_info/api/getGachaLog"
            }
        }
    }
}

const CN_HOSTS: &[&str] = &["public-operation-hk4e.mihoyo.com", "hk4e-api.mihoyo.com"];
const GLOBAL_HOSTS: &[&str] = &[
    "public-operation-hk4e-sg.hoyoverse.com",
    "hk4e-api-os.hoyoverse.com",
    "hk4e-api-os.mihoyo.com",
];

fn host_allowed(host: &str, biz: GameBiz) -> bool {
    let hosts = match biz {
        GameBiz::Cn => CN_HOSTS,
        GameBiz::Global => GLOBAL_HOSTS,
    };
    hosts
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(host))
}

fn official_path(path: &str) -> bool {
    path.ends_with("/gacha_info/api/getGachaLog")
}

/// One validated official wish-history link.
///
/// The raw query string is intentionally private and never printed; use
/// [`GachaLink::request_url`] only for the bounded HTTP transport call.
#[derive(Clone)]
pub struct GachaLink {
    host: String,
    path: String,
    biz: GameBiz,
    raw_query: String,
    timestamp: Option<u64>,
}

impl PartialEq for GachaLink {
    fn eq(&self, other: &Self) -> bool {
        self.host == other.host
            && self.path == other.path
            && self.biz == other.biz
            && self.raw_query == other.raw_query
    }
}

impl Eq for GachaLink {}

impl fmt::Debug for GachaLink {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("GachaLink")
            .field("host", &self.host)
            .field("path", &self.path)
            .field("biz", &self.biz)
            .field("raw_query", &"[REDACTED]")
            .field("timestamp", &self.timestamp)
            .finish()
    }
}

impl GachaLink {
    /// Parses and validates one official `getGachaLog` URL.
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let url = url::Url::parse(trimmed).ok()?;
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || url.fragment().is_some()
        {
            return None;
        }
        let host = url.host_str()?.to_ascii_lowercase();
        let path = url.path().to_owned();
        if !official_path(&path) {
            return None;
        }
        let raw_query = url.query().unwrap_or_default().to_owned();
        let mut biz = None;
        let mut authkey = false;
        let mut timestamp = None;
        for pair in raw_query.split('&').filter(|pair| !pair.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let decoded = url::form_urlencoded::parse(format!("{key}={value}").as_bytes())
                .next()
                .map_or_else(String::new, |(_, value)| value.into_owned());
            match key {
                "game_biz" => biz = GameBiz::parse(&decoded),
                "authkey" => authkey = !decoded.trim().is_empty(),
                "timestamp" | "t" => {
                    if let Ok(value) = decoded.parse::<u64>() {
                        timestamp = Some(timestamp.unwrap_or(0).max(value));
                    }
                }
                _ => {}
            }
        }
        let biz = biz?;
        if !authkey || !host_allowed(&host, biz) {
            return None;
        }
        Some(Self {
            host,
            path,
            biz,
            raw_query,
            timestamp,
        })
    }

    /// Returns the validated `game_biz`.
    pub const fn biz(&self) -> GameBiz {
        self.biz
    }

    /// Returns the validated official host name.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Returns the link freshness timestamp when the cache recorded one.
    pub const fn timestamp(&self) -> Option<u64> {
        self.timestamp
    }

    /// Builds the paged API request URL for `gacha_type` and optional `end_id`.
    ///
    /// `endpoint_override` is only accepted for loopback test endpoints; any
    /// other value is rejected so an environment override can never send the
    /// in-memory `authkey` to a non-official host.
    pub fn request_url(
        &self,
        gacha_type: &str,
        end_id: Option<&str>,
        endpoint_override: Option<&str>,
    ) -> Result<String, String> {
        let base = match endpoint_override {
            Some(base) => validate_loopback_endpoint(base)?,
            None => {
                if host_allowed(&self.host, self.biz) {
                    self.biz.endpoint().to_owned()
                } else {
                    return Err("祈愿链接不是官方地址".into());
                }
            }
        };
        let mut pairs = Vec::new();
        for pair in self.raw_query.split('&').filter(|pair| !pair.is_empty()) {
            let key = pair.split_once('=').map_or(pair, |(key, _)| key);
            if matches!(key, "gacha_type" | "size" | "end_id" | "page") {
                continue;
            }
            pairs.push(pair.to_owned());
        }
        pairs.push(format!("gacha_type={gacha_type}"));
        pairs.push("size=20".to_owned());
        if let Some(end_id) = end_id.filter(|value| !value.is_empty()) {
            pairs.push(format!("end_id={end_id}"));
        }
        Ok(format!("{base}?{}", pairs.join("&")))
    }
}

/// Validates a loopback HTTP(S) endpoint base used only by local fixtures.
pub fn validate_loopback_endpoint(base: &str) -> Result<String, String> {
    let url = url::Url::parse(base.trim()).map_err(|_| "本地祈愿夹具地址无效".to_owned())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("本地祈愿夹具地址无效".to_owned());
    }
    let host = url
        .host_str()
        .ok_or_else(|| "本地祈愿夹具地址无效".to_owned())?;
    if !matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]") {
        return Err("本地祈愿夹具地址必须指向本机回环".to_owned());
    }
    if !url.path().ends_with("getGachaLog") {
        return Err("本地祈愿夹具地址缺少祈愿接口路径".to_owned());
    }
    Ok(url.as_str().trim_end_matches('?').to_owned())
}

fn is_url_byte(byte: u8) -> bool {
    byte.is_ascii_graphic()
        && !matches!(
            byte,
            b'"' | b'<' | b'>' | b'\\' | b'^' | b'`' | b'{' | b'}' | b'|'
        )
}

/// Extracts every valid official wish-history link from raw cache bytes.
pub fn links_from_cache(bytes: &[u8]) -> Vec<GachaLink> {
    let marker = b"getGachaLog";
    let prefix = b"https://";
    let mut links = Vec::new();
    let mut cursor = 0;
    while cursor + marker.len() <= bytes.len() {
        let Some(relative) = bytes[cursor..]
            .windows(marker.len())
            .position(|window| window == marker)
        else {
            break;
        };
        let hit = cursor + relative;
        let mut start = hit;
        while start > 0 && is_url_byte(bytes[start - 1]) && hit - start < 4096 {
            start -= 1;
        }
        let prefix_at = (start..hit).rev().find(|&index| {
            index + prefix.len() <= bytes.len() && bytes[index..index + prefix.len()] == *prefix
        });
        let Some(prefix_at) = prefix_at else {
            cursor = hit + marker.len();
            continue;
        };
        let mut end = hit + marker.len();
        while end < bytes.len() && is_url_byte(bytes[end]) {
            end += 1;
        }
        if let Ok(candidate) = std::str::from_utf8(&bytes[prefix_at..end])
            && let Some(link) = GachaLink::parse(candidate)
        {
            links.push(link);
        }
        cursor = end.max(hit + marker.len());
    }
    links
}

/// Returns the newest valid official link in cache bytes, comparing timestamps
/// when present and otherwise preferring the last cache occurrence.
pub fn latest_link_from_cache(bytes: &[u8]) -> Option<GachaLink> {
    links_from_cache(bytes)
        .into_iter()
        .enumerate()
        .max_by_key(|(index, link)| (link.timestamp.unwrap_or(0), *index))
        .map(|(_, link)| link)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CN_LINK: &str = "https://public-operation-hk4e.mihoyo.com/gacha_info/api/getGachaLog?authkey_ver=1&sign_type=2&auth_appid=webview_gacha&lang=zh-cn&game_biz=hk4e_cn&region=cn_gf01&timestamp=1760000000000&authkey=secret-cn-token";
    const GLOBAL_LINK: &str = "https://hk4e-api-os.hoyoverse.com/event/gacha_info/api/getGachaLog?authkey_ver=1&game_biz=hk4e_global&region=os_asia&authkey=secret-global-token";

    #[test]
    fn validates_official_domains_and_redacts_authkey() {
        let Some(cn) = GachaLink::parse(CN_LINK) else {
            panic!("official CN link");
        };
        assert_eq!(cn.biz(), GameBiz::Cn);
        assert_eq!(cn.host(), "public-operation-hk4e.mihoyo.com");
        assert!(!format!("{cn:?}").contains("secret-cn-token"));

        let Some(global) = GachaLink::parse(GLOBAL_LINK) else {
            panic!("official global link");
        };
        assert_eq!(global.biz(), GameBiz::Global);

        for bad in [
            "https://evil.example/gacha_info/api/getGachaLog?game_biz=hk4e_cn&authkey=x",
            "https://public-operation-hk4e.mihoyo.com.evil.example/gacha_info/api/getGachaLog?game_biz=hk4e_cn&authkey=x",
            "https://public-operation-hk4e.mihoyo.com/gacha_info/api/getGachaLog?game_biz=hk4e_global&authkey=x",
            "http://public-operation-hk4e.mihoyo.com/gacha_info/api/getGachaLog?game_biz=hk4e_cn&authkey=x",
            "https://public-operation-hk4e.mihoyo.com/gacha_info/api/getGachaLog?game_biz=hk4e_cn",
            "https://public-operation-hk4e.mihoyo.com/gacha_info/api/getGachaLog?game_biz=hk4e_cn&authkey=%20",
        ] {
            assert!(GachaLink::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn builds_paged_request_urls_without_losing_authkey_encoding() -> Result<(), String> {
        let link = GachaLink::parse(
            "https://hk4e-api.mihoyo.com/event/gacha_info/api/getGachaLog?page=2&size=10&gacha_type=302&game_biz=hk4e_cn&authkey=abc%2Bdef%3D&lang=zh-cn",
        )
        .ok_or("expected link")?;
        let url = link.request_url("301", Some("12345"), None)?;
        assert!(
            url.starts_with("https://public-operation-hk4e.mihoyo.com/gacha_info/api/getGachaLog?")
        );
        assert!(url.contains("authkey=abc%2Bdef%3D"));
        assert!(url.contains("gacha_type=301"));
        assert!(url.contains("size=20"));
        assert!(url.contains("end_id=12345"));
        assert!(!url.contains("page="));
        assert!(!url.contains("gacha_type=302"));

        let local = link.request_url(
            "301",
            None,
            Some("http://127.0.0.1:8123/gacha_info/api/getGachaLog"),
        )?;
        assert!(local.starts_with("http://127.0.0.1:8123/gacha_info/api/getGachaLog?"));
        assert!(
            link.request_url(
                "301",
                None,
                Some("https://evil.example/gacha_info/api/getGachaLog")
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn scans_binary_cache_and_picks_latest_valid_official_link() {
        let old = CN_LINK.replace("1760000000000", "1750000000000");
        let mut bytes = vec![0_u8, 1, 2, 0xff, 0x00];
        bytes.extend_from_slice(b"header\0");
        bytes.extend_from_slice(old.as_bytes());
        bytes.extend_from_slice(&[0, 7, 0]);
        bytes.extend_from_slice(
            b"https://evil.example/gacha_info/api/getGachaLog?game_biz=hk4e_cn&authkey=bad",
        );
        bytes.extend_from_slice(&[0, 3, 0]);
        bytes.extend_from_slice(CN_LINK.as_bytes());
        bytes.extend_from_slice(&[0, 0, 0]);
        let Some(link) = latest_link_from_cache(&bytes) else {
            panic!("latest link");
        };
        assert_eq!(link.timestamp(), Some(1_760_000_000_000));
        assert_eq!(links_from_cache(&bytes).len(), 2);
    }
}
