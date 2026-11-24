use crate::archive_json::Object;
use crate::profile::validate_uid;
use chrono::{DateTime, FixedOffset, NaiveDateTime};
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Number, json};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

const VERSION: &str = "v1.1";
const EXPORT_APP: &str = "Genshin-Go";
const UNKNOWN_TIME: i64 = 253_402_271_999;

#[derive(Deserialize)]
#[serde(untagged)]
enum Uid {
    Text(String),
    Number(u64),
}

#[derive(Deserialize)]
struct Info {
    uiaf_version: String,
    export_app: String,
    #[serde(rename = "export_app_version")]
    _export_app_version: Option<String>,
    #[serde(rename = "export_timestamp")]
    _export_timestamp: Option<serde_json::Number>,
    uid: Option<Uid>,
    #[serde(rename = "genshin_go_completion_sources")]
    completion_sources: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct RawArchive {
    info: Object<Info>,
    list: Vec<Object<UiafRecord>>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(u8)]
#[serde(into = "u8")]
enum Status {
    Invalid = 0,
    Unfinished = 1,
    Finished = 2,
    Claimed = 3,
}

impl FromStr for Status {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "0" => Ok(Self::Invalid),
            "1" => Ok(Self::Unfinished),
            "2" => Ok(Self::Finished),
            "3" => Ok(Self::Claimed),
            _ => Err("UIAF 成就状态必须为 0、1、2 或 3"),
        }
    }
}

impl From<Status> for u8 {
    fn from(status: Status) -> Self {
        status as Self
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
struct UiafRecord {
    #[serde(deserialize_with = "whole_number")]
    id: u32,
    #[serde(deserialize_with = "whole_number")]
    current: u32,
    #[serde(deserialize_with = "whole_number")]
    status: Status,
    #[serde(default = "unknown_time", deserialize_with = "whole_number")]
    timestamp: i64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum CompletionSource {
    Manual,
    Uiaf,
}

/// Stores UIAF progress and the local provenance of its completion.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub(crate) struct Record {
    #[serde(flatten)]
    fields: UiafRecord,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    completion_source: Option<CompletionSource>,
}

fn unknown_time() -> i64 {
    // The UIGF-org verifier also accepts files that omit the time.
    UNKNOWN_TIME
}

fn whole_number<'de, D, T>(decoder: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: FromStr,
    T::Err: std::fmt::Display,
{
    let number = Number::deserialize(decoder)?;
    let text = if let Some(decimal) = number.as_f64().filter(|_| number.is_f64()) {
        if decimal.fract() != 0.0 || decimal.abs() > 9_007_199_254_740_991.0 {
            return Err(de::Error::custom("UIAF 成就字段必须为可精确表示的整数"));
        }
        format!("{decimal:.0}")
    } else {
        number.to_string()
    };
    text.parse().map_err(de::Error::custom)
}

impl Record {
    /// Identifies the achievement in the game.
    pub(super) fn id(self) -> u32 {
        self.fields.id
    }

    /// Compares progress as represented in the UIAF exchange format.
    pub(super) fn same_progress(self, other: Self) -> bool {
        self.fields == other.fields
    }

    /// Represents progress with no observed count or completion time.
    pub(super) fn unfinished(id: u32) -> Self {
        Self {
            fields: UiafRecord {
                id,
                current: 0,
                status: Status::Unfinished,
                timestamp: UNKNOWN_TIME,
            },
            completion_source: None,
        }
    }

    /// Applies a manual completion change while preserving the observed count.
    pub(super) fn with_completion(self, completed: bool) -> Self {
        if self.completed() == completed {
            return self;
        }
        Self {
            fields: UiafRecord {
                status: if completed {
                    Status::Finished
                } else {
                    Status::Unfinished
                },
                timestamp: UNKNOWN_TIME,
                ..self.fields
            },
            completion_source: completed.then_some(CompletionSource::Manual),
        }
    }

    /// Indicates whether the achievement is finished or its reward is claimed.
    pub(super) fn completed(self) -> bool {
        self.fields.status >= Status::Finished
    }

    /// Describes the completion time and its source for a finished achievement.
    pub(super) fn completion_details(self) -> Option<String> {
        if !self.completed() {
            return None;
        }
        let time = self.fields.completion_time();
        let label = match time {
            Some(time) => format!("完成时间：{} (UTC+8)", time.format("%Y-%m-%d %H:%M:%S")),
            None => "完成时间未知".into(),
        };
        let source = match self.completion_source {
            Some(CompletionSource::Manual) => "手动标记",
            Some(CompletionSource::Uiaf) => "UIAF 导入",
            // Before sources were saved, only UIAF imports supplied completion dates.
            None if time.is_some() => "UIAF 导入",
            None => "未知",
        };
        Some(format!("{label} · 来源：{source}"))
    }

    /// Formats the saved achievement status and current progress.
    pub(super) fn label(self) -> String {
        let status = match self.fields.status {
            Status::Invalid => "无效",
            Status::Unfinished => "未完成",
            Status::Finished => "已完成",
            Status::Claimed => "已领取",
        };
        let progress = if self.fields.current == 0 {
            "进度未记录".into()
        } else {
            format!("进度 {}", self.fields.current)
        };
        format!("成就 {} · {status} · {progress}", self.id())
    }

    /// Preserves stronger status, known completion time, and the greatest progress.
    pub(super) fn merge(self, other: Self) -> Self {
        let status = self.fields.status.max(other.fields.status);
        let time_record = if (self.completed() && other.completed())
            || self.fields.status == other.fields.status
        {
            // Prefer a known time, then the earliest one, regardless of import order.
            std::cmp::min_by_key(self, other, |record| {
                (
                    record.fields.completion_time().is_none(),
                    record.fields.timestamp,
                )
            })
        } else if self.fields.status == status {
            self
        } else {
            other
        };
        Self {
            fields: UiafRecord {
                id: self.id(),
                current: self.fields.current.max(other.fields.current),
                status,
                timestamp: time_record.fields.timestamp,
            },
            completion_source: time_record.completion_source,
        }
    }
}

impl UiafRecord {
    fn completion_time(self) -> Option<NaiveDateTime> {
        if matches!(self.timestamp, 0 | UNKNOWN_TIME) {
            return None;
        }
        let offset = FixedOffset::east_opt(8 * 60 * 60)?;
        DateTime::from_timestamp(self.timestamp, 0)?
            .naive_utc()
            .checked_add_offset(offset)
    }
}

/// Holds validated UIAF records grouped by achievement ID.
#[derive(PartialEq, Eq)]
pub(crate) struct Archive {
    /// Identifies the source UID when the exporter supplies the optional extension.
    pub(super) uid: Option<String>,
    /// Contains one merged record per achievement.
    pub(super) records: BTreeMap<u32, Record>,
    /// Counts additional identical rows in the input file.
    pub(super) duplicates: usize,
    /// Counts additional differing rows for the same achievement in the input file.
    pub(super) conflicts: usize,
}

impl Archive {
    /// Reads a UIAF v1.1 JSON file and combines repeated achievement IDs.
    pub(super) fn read(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|error| format!("无法读取 UIAF 文件：{error}"))?;
        let Object(RawArchive { info, list }) =
            serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
                .map_err(|error| format!("UIAF JSON 无效：{error}"))?;
        if info.0.uiaf_version != VERSION {
            return Err(format!(
                "仅支持 UIAF {VERSION}，文件为 {}",
                info.0.uiaf_version
            ));
        }
        let uid = info.0.uid.map(|uid| match uid {
            Uid::Text(uid) => uid,
            Uid::Number(uid) => uid.to_string(),
        });
        if let Some(uid) = &uid {
            validate_uid(uid).map_err(|_| "UIAF 文件声明的游戏 UID 无效")?;
        }
        let sources: Option<BTreeMap<u32, Option<CompletionSource>>> = info
            .0
            .completion_sources
            .filter(|_| info.0.export_app == EXPORT_APP)
            .and_then(|sources| serde_json::from_value(sources).ok());
        Ok(Self::from_records(
            uid,
            list.into_iter().map(|Object(fields)| Record {
                completion_source: if fields.status >= Status::Finished {
                    sources
                        .as_ref()
                        .and_then(|sources| sources.get(&fields.id))
                        .copied()
                        .unwrap_or(Some(CompletionSource::Uiaf))
                } else {
                    None
                },
                fields,
            }),
        ))
    }

    /// Combines achievement progress and counts repeated or conflicting source rows.
    pub(crate) fn from_records(
        uid: Option<String>,
        list: impl IntoIterator<Item = Record>,
    ) -> Self {
        let mut records = BTreeMap::<u32, Record>::new();
        let mut seen = HashSet::new();
        let mut duplicates = 0;
        let mut conflicts = 0;
        for record in list {
            if !seen.insert(record) {
                duplicates += 1;
                continue;
            }
            records
                .entry(record.id())
                .and_modify(|existing| {
                    conflicts += 1;
                    *existing = existing.merge(record);
                })
                .or_insert(record);
        }
        Self {
            uid,
            records,
            duplicates,
            conflicts,
        }
    }
}

/// Distinguishes portable exports from local backups that preserve completion sources.
#[derive(Clone, Copy)]
pub(super) enum ArchiveKind {
    /// Writes the UIAF exchange fields and UID for reimport.
    Export,
    /// Adds local completion sources to the UIAF metadata.
    Backup,
}

/// Encodes UIAF v1.1 with UID metadata for unambiguous reimport.
pub(super) fn encode(uid: &str, records: &[Record], kind: ArchiveKind) -> Result<Vec<u8>, String> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_secs();
    let mut info = json!({
        "export_app": EXPORT_APP,
        "export_app_version": env!("CARGO_PKG_VERSION"),
        "export_timestamp": timestamp,
        "uiaf_version": VERSION,
        "uid": uid,
    });
    if matches!(kind, ArchiveKind::Backup) {
        let sources: BTreeMap<_, _> = records
            .iter()
            .filter(|record| record.completed())
            .map(|record| (record.id(), record.completion_source))
            .collect();
        info["genshin_go_completion_sources"] = json!(sources);
    }
    serde_json::to_vec_pretty(&json!({
        "info": info,
        "list": records.iter().map(|record| record.fields).collect::<Vec<_>>(),
    }))
    .map_err(|error| error.to_string())
}
