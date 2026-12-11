//! Network helper for the data maintainer, never part of the desktop runtime.
//!
//! `fetch` is the only command in this crate that touches the network. It
//! updates the three upstream git checkouts and caches the 观测枢
//! `channel_id=189` static list as a canonical offline snapshot. Build, pack,
//! and verify remain fully offline and the desktop launcher never depends on
//! this crate, so no runtime code path can trigger a fetch.
//!
//! Network failures are retried a caller-selected number of times and can be
//! skipped with `--skip-observation` or `--skip-git`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;

use crate::error::GenError;
use crate::observation::ObservationKind;

/// Raw static list endpoint used by the optional snapshot cache.
const OBSERVATION_URL: &str = "https://api-static.mihoyo.com/common/blackboard/ys_obc/v1/home/content/list?app_sn=ys_obc&channel_id=189";

/// One upstream git checkout to synchronize.
const UPSTREAMS: [(&str, &str); 3] = [
    (
        "AnimeGameData",
        "https://github.com/DimbreathBot/AnimeGameData.git",
    ),
    (
        "Snap.Metadata",
        "https://github.com/SnapHutaoRemasteringProject/Snap.Metadata.git",
    ),
    ("genshin-db", "https://github.com/theBowja/genshin-db.git"),
];

/// Options controlling one `fetch` run.
#[derive(Clone, Debug)]
pub struct FetchOptions {
    /// Local `AnimeGameData` checkout to clone or fast-forward.
    pub anime_game_data: PathBuf,
    /// Local `Snap.Metadata` checkout to clone or fast-forward.
    pub snap_metadata: PathBuf,
    /// Local `genshin-db` checkout to clone or fast-forward.
    pub genshin_db: PathBuf,
    /// Canonical observation snapshot file to write.
    pub observation_output: PathBuf,
    /// Number of attempts per network operation.
    pub retries: u32,
    /// Whether git checkouts are left untouched.
    pub skip_git: bool,
    /// Whether the observation snapshot download is skipped.
    pub skip_observation: bool,
}

/// One upstream checkout touched by `fetch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchReportLine {
    /// Human-readable source name.
    pub name: String,
    /// Local checkout path.
    pub path: PathBuf,
    /// `cloned`, `updated`, or `skipped`.
    pub action: String,
}

/// Result of one successful `fetch` run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchReport {
    /// Upstream checkout results.
    pub repositories: Vec<FetchReportLine>,
    /// Snapshot file written by this run, if any.
    pub observation: Option<PathBuf>,
    /// Number of canonical snapshot rows written.
    pub observation_entries: usize,
}

/// Synchronizes the three upstream checkouts and caches one snapshot.
pub fn fetch(options: &FetchOptions) -> Result<FetchReport, GenError> {
    let mut repositories = Vec::new();
    if options.skip_git {
        for ((name, _), path) in UPSTREAMS.into_iter().zip([
            &options.anime_game_data,
            &options.snap_metadata,
            &options.genshin_db,
        ]) {
            repositories.push(FetchReportLine {
                name: name.to_owned(),
                path: path.clone(),
                action: "skipped".to_owned(),
            });
        }
    } else {
        for ((name, url), path) in UPSTREAMS.into_iter().zip([
            &options.anime_game_data,
            &options.snap_metadata,
            &options.genshin_db,
        ]) {
            let action = sync_repository(name, path, url, options.retries)?;
            repositories.push(FetchReportLine {
                name: name.to_owned(),
                path: path.clone(),
                action,
            });
        }
    }

    let mut observation = None;
    let mut observation_entries = 0;
    if !options.skip_observation {
        observation_entries = fetch_observation(&options.observation_output, options.retries)?;
        observation = Some(options.observation_output.clone());
    }
    Ok(FetchReport {
        repositories,
        observation,
        observation_entries,
    })
}

/// Clones a missing checkout or fast-forwards an existing one.
fn sync_repository(name: &str, path: &Path, url: &str, retries: u32) -> Result<String, GenError> {
    if path.join(".git").is_dir() {
        let mut last = String::new();
        for attempt in 1..=retries.max(1) {
            match run_git(path, &["pull", "--ff-only"]) {
                Ok(()) => return Ok("updated".to_owned()),
                Err(error) => last = format!("第 {attempt} 次：{error}"),
            }
            sleep_before_retry(attempt, retries);
        }
        Err(GenError::Observation(format!(
            "{name} 更新失败（{}）：{last}",
            path.display()
        )))
    } else if path.exists() {
        Err(GenError::Observation(format!(
            "{name} 路径已存在但不是 git 检出：{}",
            path.display()
        )))
    } else {
        let mut last = String::new();
        for attempt in 1..=retries.max(1) {
            match run_git_clone(url, path) {
                Ok(()) => return Ok("cloned".to_owned()),
                Err(error) => last = format!("第 {attempt} 次：{error}"),
            }
            sleep_before_retry(attempt, retries);
        }
        Err(GenError::Observation(format!(
            "{name} 克隆失败（{url}）：{last}"
        )))
    }
}

fn run_git(path: &Path, arguments: &[&str]) -> Result<(), String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(path)
        .args(arguments)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

fn run_git_clone(url: &str, path: &Path) -> Result<(), String> {
    let output = Command::new("git")
        .args(["clone", "--depth", "1", url])
        .arg(path)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

fn sleep_before_retry(attempt: u32, retries: u32) {
    if attempt < retries.max(1) {
        std::thread::sleep(Duration::from_secs(u64::from(attempt).min(5)));
    }
}

/// Downloads the raw static list and writes the canonical snapshot.
fn fetch_observation(output: &Path, retries: u32) -> Result<usize, GenError> {
    let parent = output.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|source| GenError::Io {
        path: parent.to_path_buf(),
        source,
    })?;
    let download = output.with_extension("download.json");
    let mut last = String::new();
    for attempt in 1..=retries.max(1) {
        let result = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" })
            .args([
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--max-time",
                "180",
                "--output",
            ])
            .arg(&download)
            .arg(OBSERVATION_URL)
            .output();
        match result {
            Ok(result) if result.status.success() => {
                let bytes = std::fs::read(&download).map_err(|source| GenError::Io {
                    path: download.clone(),
                    source,
                })?;
                let raw: Value =
                    serde_json::from_slice(&bytes).map_err(|source| GenError::Json {
                        path: download.clone(),
                        source,
                    })?;
                let entries = flatten_observation(&raw);
                if entries.is_empty() {
                    last.clear();
                    last.push_str("下载内容未解析出任何图标条目");
                } else {
                    let snapshot = FetchedSnapshot {
                        channel_id: 189,
                        fetched_at: now_rfc3339(),
                        entries,
                    };
                    let mut bytes =
                        serde_json::to_vec_pretty(&snapshot).map_err(|source| GenError::Json {
                            path: output.to_path_buf(),
                            source,
                        })?;
                    bytes.push(b'\n');
                    std::fs::write(output, bytes).map_err(|source| GenError::Io {
                        path: output.to_path_buf(),
                        source,
                    })?;
                    let _ = std::fs::remove_file(&download);
                    return Ok(snapshot.entries.len());
                }
            }
            Ok(result) => {
                last.clear();
                last.push_str(String::from_utf8_lossy(&result.stderr).trim());
            }
            Err(error) => last = error.to_string(),
        }
        sleep_before_retry(attempt, retries);
    }
    let _ = std::fs::remove_file(&download);
    Err(GenError::Observation(format!(
        "观测枢快照下载失败：{last}（可用 --skip-observation 跳过）"
    )))
}

/// Canonical snapshot document written by `fetch`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FetchedSnapshot {
    channel_id: u32,
    fetched_at: String,
    entries: Vec<FetchedEntry>,
}

/// One canonical snapshot row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct FetchedEntry {
    kind: String,
    name: String,
    icon_url: String,
}

/// Flattens the raw static list tree into canonical rows.
///
/// The raw tree nests sections (`角色`, `武器`, `圣遗物`, `敌人`, `食物`,
/// `秘境`, `成就`, `材料`) with `list`/`children` arrays. Every leaf that
/// carries a Chinese title and an HTTPS icon becomes one row; unrelated leaf
/// cards are ignored.
fn flatten_observation(raw: &Value) -> Vec<FetchedEntry> {
    let mut rows: BTreeMap<(ObservationKind, String), String> = BTreeMap::new();
    walk_observation(raw, None, &mut rows, 0);
    rows.into_iter()
        .map(|((kind, name), icon_url)| FetchedEntry {
            kind: kind.as_str().to_owned(),
            name,
            icon_url,
        })
        .collect()
}

fn walk_observation(
    value: &Value,
    section: Option<ObservationKind>,
    rows: &mut BTreeMap<(ObservationKind, String), String>,
    depth: usize,
) {
    if depth > 32 {
        return;
    }
    match value {
        Value::Array(items) => {
            for item in items {
                walk_observation(item, section, rows, depth + 1);
            }
        }
        Value::Object(object) => {
            let name = text_field(object, &["title", "name"]).map(str::to_owned);
            let kind = object
                .get("kind")
                .and_then(Value::as_str)
                .and_then(ObservationKind::parse)
                .or_else(|| name.as_deref().and_then(kind_from_label))
                .or(section);
            let mut has_children = false;
            for key in ["list", "children", "items", "contentList", "content_list"] {
                if let Some(children) = object.get(key).and_then(Value::as_array) {
                    has_children = true;
                    for child in children {
                        walk_observation(child, kind, rows, depth + 1);
                    }
                }
            }
            if has_children {
                return;
            }
            if icon_field(object).is_none() {
                for (key, child) in object {
                    if key == "sExt" {
                        continue;
                    }
                    if child.is_object() || child.is_array() {
                        walk_observation(child, kind, rows, depth + 1);
                    }
                }
            }
            let (Some(kind), Some(name)) = (kind, name) else {
                return;
            };
            let Some(icon) = icon_field(object) else {
                return;
            };
            rows.entry((kind, name)).or_insert(icon);
        }
        _ => {}
    }
}

fn text_field<'a>(object: &'a serde_json::Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| {
        object
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    })
}

fn icon_field(object: &serde_json::Map<String, Value>) -> Option<String> {
    for key in ["icon", "iconUrl", "icon_url", "cover", "image"] {
        if let Some(url) = object
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|url| url.starts_with("https://"))
        {
            return Some(url.to_owned());
        }
    }
    let extension = object.get("sExt")?;
    match extension {
        Value::Object(inner) => icon_field(inner),
        Value::String(text) => {
            let parsed: Value = serde_json::from_str(text).ok()?;
            parsed.as_object().and_then(icon_field)
        }
        _ => None,
    }
}

fn kind_from_label(label: &str) -> Option<ObservationKind> {
    let label = label.trim();
    let matches: [(ObservationKind, &[&str]); 8] = [
        (ObservationKind::AchievementGroup, &["成就"]),
        (ObservationKind::ArtifactSet, &["圣遗物"]),
        (ObservationKind::Character, &["角色"]),
        (ObservationKind::Weapon, &["武器"]),
        (ObservationKind::Enemy, &["敌人", "魔物"]),
        (ObservationKind::Food, &["食物", "料理"]),
        (ObservationKind::Domain, &["秘境"]),
        (ObservationKind::Material, &["材料", "背包"]),
    ];
    matches
        .into_iter()
        .find(|(_, needles)| needles.iter().any(|needle| label.contains(needle)))
        .map(|(kind, _)| kind)
}

/// Formats the current UTC time as an RFC 3339 second-precision timestamp.
fn now_rfc3339() -> String {
    let Ok(duration) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return "1970-01-01T00:00:00Z".to_owned();
    };
    let seconds = duration.as_secs();
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let remainder = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        remainder / 3_600,
        (remainder % 3_600) / 60,
        remainder % 60
    )
}

/// Converts days since the Unix epoch into a Gregorian calendar date.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = u32::try_from(day_of_year - (153 * month_part + 2) / 5 + 1).unwrap_or(1);
    let month = u32::try_from(month_part + if month_part < 10 { 3 } else { -9 }).unwrap_or(1);
    if month <= 2 {
        year += 1;
    }
    (year, month, day)
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "raw fixture parsing fails fast with its context"
)]
mod tests {
    use super::*;

    #[test]
    fn flattens_nested_static_list_into_canonical_rows() {
        let raw: Value = serde_json::from_str(
            r#"{
                "data": {
                    "list": [
                        {
                            "name": "角色",
                            "list": [
                                {
                                    "title": "胡桃",
                                    "icon": "https://webstatic.mihoyo.com/upload/op/hutao.png"
                                }
                            ]
                        },
                        {
                            "name": "敌人",
                            "list": [
                                {
                                    "title": "丘丘人",
                                    "sExt": "{\"icon\":\"https://upload-bbs.mihoyo.com/upload/hili.png\"}"
                                }
                            ]
                        }
                    ]
                }
            }"#,
        )
        .expect("raw fixture parses");
        let rows = flatten_observation(&raw);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].kind, "character");
        assert_eq!(rows[0].name, "胡桃");
        assert_eq!(rows[1].kind, "enemy");
        assert_eq!(rows[1].name, "丘丘人");
    }

    #[test]
    fn ignores_non_https_icons() {
        let raw: Value = serde_json::from_str(
            r#"{
                "name": "武器",
                "list": [{ "title": "护摩之杖", "icon": "http://webstatic.mihoyo.com/a.png" }]
            }"#,
        )
        .expect("raw fixture parses");
        assert_eq!(flatten_observation(&raw).len(), 0);
    }

    #[test]
    fn date_conversion_matches_epoch_boundaries() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
    }
}
