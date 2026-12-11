//! Offline 观测枢 (`channel_id=189`) icon snapshot.
//!
//! The snapshot is **only** an offline input for the data maintainer. The
//! desktop launcher never reads it at runtime and never contacts 观测枢; the
//! optional [`crate::fetch`] command is the single networking entry point.
//!
//! A snapshot is a compact, already-flattened JSON document. `fetch` converts
//! the raw static list into this shape, and `build` accepts any hand-authored
//! fixture that uses it:
//!
//! ```json
//! {
//!   "channelId": 189,
//!   "fetchedAt": "2026-01-01T00:00:00Z",
//!   "entries": [
//!     {
//!       "kind": "domain",
//!       "name": "椛染之庭",
//!       "iconUrl": "https://webstatic.mihoyo.com/upload/op/xxx.png"
//!     }
//!   ]
//! }
//! ```
//!
//! Every URL is validated before it can reach a merged record: it must use
//! HTTPS and its host must be one of the official domains (or a subdomain).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::GenError;

/// Official hosts allowed to serve entity icons.
pub(crate) const ICON_HOSTS: [&str; 4] =
    ["mihoyo.com", "hoyoverse.com", "hoyolab.com", "yuanshen.com"];

/// One entity category covered by the observation snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ObservationKind {
    /// Playable character fallback icon.
    Character,
    /// Weapon fallback icon.
    Weapon,
    /// Artifact set fallback icon.
    ArtifactSet,
    /// Domain entrance icon.
    Domain,
    /// Enemy icon.
    Enemy,
    /// Material icon.
    Material,
    /// Food icon.
    Food,
    /// Achievement group icon.
    AchievementGroup,
}

impl ObservationKind {
    /// Returns the stable snapshot `kind` value.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Character => "character",
            Self::Weapon => "weapon",
            Self::ArtifactSet => "artifact-set",
            Self::Domain => "domain",
            Self::Enemy => "enemy",
            Self::Material => "material",
            Self::Food => "food",
            Self::AchievementGroup => "achievement-group",
        }
    }

    /// Returns the build-report count key.
    pub(crate) const fn count_key(self) -> &'static str {
        match self {
            Self::Character => "characters",
            Self::Weapon => "weapons",
            Self::ArtifactSet => "artifact-sets",
            Self::Domain => "domains",
            Self::Enemy => "enemies",
            Self::Material => "materials",
            Self::Food => "foods",
            Self::AchievementGroup => "achievement-groups",
        }
    }

    /// Parses a snapshot `kind` value.
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "character" | "characters" => Some(Self::Character),
            "weapon" | "weapons" => Some(Self::Weapon),
            "artifact-set" | "artifact_set" | "artifacts" | "artifact" => Some(Self::ArtifactSet),
            "domain" | "domains" => Some(Self::Domain),
            "enemy" | "enemies" | "monster" | "monsters" => Some(Self::Enemy),
            "material" | "materials" => Some(Self::Material),
            "food" | "foods" => Some(Self::Food),
            "achievement-group" | "achievement_group" | "achievementgroups" => {
                Some(Self::AchievementGroup)
            }
            _ => None,
        }
    }
}

/// Provenance recorded in the repository manifest for the snapshot file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotProvenance {
    /// RFC 3339 timestamp written by `fetch` or a hand-authored fixture.
    pub fetched_at: String,
    /// Lowercase SHA-256 of the snapshot file bytes.
    pub sha256: String,
}

/// A parsed, validated offline snapshot.
#[derive(Clone, Debug)]
pub(crate) struct ObservationSnapshot {
    provenance: SnapshotProvenance,
    icons: BTreeMap<ObservationKind, BTreeMap<String, String>>,
}

impl ObservationSnapshot {
    /// Loads and validates one canonical snapshot file.
    pub(crate) fn load(path: &Path) -> Result<Self, GenError> {
        let bytes = std::fs::read(path).map_err(|source| GenError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let document: SnapshotDocument =
            serde_json::from_slice(&bytes).map_err(|source| GenError::Json {
                path: path.to_path_buf(),
                source,
            })?;
        if let Some(channel) = document.channel_id
            && channel != 189
        {
            return Err(GenError::Observation(format!(
                "观测枢快照 channelId 应为 189，实际 {channel}"
            )));
        }
        let fetched_at = document.fetched_at.trim();
        if fetched_at.is_empty() {
            return Err(GenError::Observation(
                "观测枢快照缺少 fetchedAt 抓取时间".to_owned(),
            ));
        }

        let mut icons: BTreeMap<ObservationKind, BTreeMap<String, String>> = BTreeMap::new();
        for entry in document.entries {
            let Some(kind) = ObservationKind::parse(&entry.kind) else {
                continue;
            };
            let name = entry.name.trim();
            if name.is_empty() {
                continue;
            }
            let Some(url) = entry
                .icon_url
                .as_deref()
                .map(str::trim)
                .filter(|url| !url.is_empty())
            else {
                continue;
            };
            validate_icon_url(url).map_err(|reason| GenError::IconUrlRejected {
                domain: "observation",
                name: name.to_owned(),
                url: url.to_owned(),
                reason,
            })?;
            icons
                .entry(kind)
                .or_default()
                .entry(name.to_owned())
                .or_insert_with(|| url.to_owned());
        }

        Ok(Self {
            provenance: SnapshotProvenance {
                fetched_at: fetched_at.to_owned(),
                sha256: sha256_hex(&bytes),
            },
            icons,
        })
    }

    /// Returns the manifest provenance of this snapshot.
    pub(crate) const fn provenance(&self) -> &SnapshotProvenance {
        &self.provenance
    }

    /// Returns the icon URL matched by exact Chinese name.
    pub(crate) fn icon_url(&self, kind: ObservationKind, name: &str) -> Option<&str> {
        self.icons
            .get(&kind)
            .and_then(|entries| entries.get(name))
            .map(String::as_str)
    }
}

/// Raw canonical snapshot body.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotDocument {
    #[serde(default)]
    channel_id: Option<u32>,
    #[serde(default)]
    fetched_at: String,
    #[serde(default)]
    entries: Vec<SnapshotEntry>,
}

/// One canonical snapshot row.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotEntry {
    kind: String,
    name: String,
    #[serde(default)]
    icon_url: Option<String>,
}

/// Validates that one icon URL is HTTPS and points at an official host.
///
/// Returns a human-readable reason on rejection. Callers fail closed: a
/// third-party URL must never be written into the repository.
pub(crate) fn validate_icon_url(url: &str) -> Result<(), String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("URL 为空".to_owned());
    }
    if url
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err("URL 含空白或控制字符".to_owned());
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return Err("必须使用 HTTPS".to_owned());
    };
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .filter(|authority| !authority.is_empty())
        .ok_or_else(|| "缺少主机名".to_owned())?;
    if authority.contains('@') {
        return Err("不允许 URL 用户信息段".to_owned());
    }
    if authority.starts_with('[') {
        return Err("不允许 IP 字面量主机".to_owned());
    }
    let host = authority
        .split(':')
        .next()
        .filter(|host| !host.is_empty())
        .ok_or_else(|| "缺少主机名".to_owned())?
        .to_ascii_lowercase();
    if host.parse::<std::net::IpAddr>().is_ok() {
        return Err("不允许 IP 字面量主机".to_owned());
    }
    if host.split('.').any(str::is_empty) {
        return Err(format!("主机名 `{host}` 格式无效"));
    }
    if ICON_HOSTS.iter().any(|suffix| {
        host == *suffix
            || host
                .strip_suffix(suffix)
                .is_some_and(|prefix| prefix.ends_with('.'))
    }) {
        Ok(())
    } else {
        Err(format!("主机 `{host}` 不在官方白名单内"))
    }
}

/// Returns the lowercase SHA-256 of one byte slice.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_https_official_hosts() {
        for url in [
            "https://mihoyo.com/a.png",
            "https://webstatic.mihoyo.com/upload/op/a.png",
            "https://upload-bbs.mihoyo.com/upload/a.png",
            "https://img-static.hoyoverse.com/a.png",
            "https://hoyolab.com/a.png",
            "https://act.yuanshen.com/a.png",
            "https://webstatic.mihoyo.com:443/a.png?x=1#f",
        ] {
            assert!(validate_icon_url(url).is_ok(), "{url}");
        }
    }

    #[test]
    fn rejects_http_bad_suffix_and_ip_hosts() {
        for url in [
            "http://webstatic.mihoyo.com/a.png",
            "https://mihoyo.com.evil.example/a.png",
            "https://notmihoyo.com/a.png",
            "https://evil.example/a.png",
            "https://127.0.0.1/a.png",
            "https://[::1]/a.png",
            "https://user:pass@mihoyo.com/a.png",
            "https://mihoyo.com.",
            "ftp://mihoyo.com/a.png",
        ] {
            assert!(validate_icon_url(url).is_err(), "{url}");
        }
    }
}
