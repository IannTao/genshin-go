use crate::archive_json::Object;
use crate::profile::validate_uid;
use chrono::{Duration, NaiveDateTime};
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const TIME_FORMAT: &str = "%Y-%m-%d %H:%M:%S";

#[derive(Deserialize)]
#[serde(untagged)]
enum TextOrInteger {
    Text(String),
    Integer(i64),
}

impl TextOrInteger {
    fn into_string(self) -> String {
        match self {
            Self::Text(value) => value,
            Self::Integer(value) => value.to_string(),
        }
    }
}

#[derive(Deserialize)]
struct Info {
    #[serde(default, deserialize_with = "when_present")]
    version: Option<String>,
    uigf_version: Option<String>,
    #[serde(
        default,
        rename = "export_timestamp",
        deserialize_with = "when_present"
    )]
    timestamp: Option<TextOrInteger>,
    #[serde(default, rename = "export_app", deserialize_with = "when_present")]
    app: Option<String>,
    #[serde(
        default,
        rename = "export_app_version",
        deserialize_with = "when_present"
    )]
    app_version: Option<String>,
}

fn when_present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    decoder: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(decoder).map(Some)
}

#[derive(Deserialize)]
struct RawArchive {
    info: Object<Info>,
    #[serde(default)]
    hk4e: Vec<Object<RawGroup>>,
    #[serde(default, deserialize_with = "when_present")]
    hkrpg: Option<IgnoredAny>,
    #[serde(default, deserialize_with = "when_present")]
    nap: Option<IgnoredAny>,
    #[serde(default, deserialize_with = "when_present")]
    hk4e_ugc: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct RawGroup {
    uid: Option<TextOrInteger>,
    timezone: i32,
    #[serde(default, deserialize_with = "when_present")]
    lang: Option<String>,
    list: Vec<Object<Wish>>,
}

/// Describes display metadata and guarantee limits for a wish pool.
#[derive(Clone, Copy)]
pub(super) struct PoolMeta {
    pub(super) label: &'static str,
    pub(super) card_test_id: &'static str,
    pub(super) filter_test_id: &'static str,
    pub(super) five_star_limit: Option<usize>,
}

/// Identifies wish pools that accumulate separate guarantee counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Pool {
    Character,
    Weapon,
    ChronicledAndLightrace,
    Standard,
    Beginner,
}

impl Pool {
    /// Lists all wish pools in display order.
    pub(super) const ALL: [Self; 5] = [
        Self::Character,
        Self::Weapon,
        Self::ChronicledAndLightrace,
        Self::Standard,
        Self::Beginner,
    ];

    /// Returns metadata and guarantee rules for this pool.
    pub(super) fn meta(self) -> PoolMeta {
        match self {
            Self::Character => PoolMeta {
                label: "角色活动祈愿",
                card_test_id: "wish-pool-character",
                filter_test_id: "wish-filter-pool-character",
                five_star_limit: Some(90),
            },
            Self::Weapon => PoolMeta {
                label: "武器活动祈愿",
                card_test_id: "wish-pool-weapon",
                filter_test_id: "wish-filter-pool-weapon",
                five_star_limit: Some(80),
            },
            Self::ChronicledAndLightrace => PoolMeta {
                label: "集录／溯光祈愿",
                card_test_id: "wish-pool-chronicled",
                filter_test_id: "wish-filter-pool-chronicled",
                five_star_limit: Some(90),
            },
            Self::Standard => PoolMeta {
                label: "常驻祈愿",
                card_test_id: "wish-pool-standard",
                filter_test_id: "wish-filter-pool-standard",
                five_star_limit: Some(90),
            },
            Self::Beginner => PoolMeta {
                label: "新手祈愿",
                card_test_id: "wish-pool-beginner",
                filter_test_id: "wish-filter-pool-beginner",
                five_star_limit: None,
            },
        }
    }

    /// Returns the display name for the shared pool.
    pub(super) fn label(self) -> &'static str {
        self.meta().label
    }
}

/// Classifies a wish result as a character, weapon, or unknown category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ItemKind {
    Character,
    Weapon,
    Unknown,
}

impl ItemKind {
    fn label(self) -> &'static str {
        match self {
            Self::Character => "角色",
            Self::Weapon => "武器",
            Self::Unknown => "未分类",
        }
    }
}

/// Represents the rarity explicitly recorded by the UIGF archive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rarity {
    Three,
    Four,
    Five,
    Unknown,
}

/// Represents a single original game wish with its time normalized to UTC.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct Wish {
    /// Identifies the draw within its UID.
    pub(super) id: String,
    /// Records the UTC date and time of the draw.
    pub(super) time: String,
    item_id: String,
    gacha_type: String,
    uigf_gacha_type: String,
    #[serde(
        default,
        deserialize_with = "when_present",
        skip_serializing_if = "Option::is_none"
    )]
    name: Option<String>,
    #[serde(
        default,
        deserialize_with = "when_present",
        skip_serializing_if = "Option::is_none"
    )]
    rank_type: Option<String>,
    #[serde(
        default,
        deserialize_with = "when_present",
        skip_serializing_if = "Option::is_none"
    )]
    item_type: Option<String>,
    #[serde(
        default,
        deserialize_with = "when_present",
        skip_serializing_if = "Option::is_none"
    )]
    count: Option<String>,
}

impl Wish {
    fn pool_code(&self) -> &str {
        match self.gacha_type.as_str() {
            "400" => "301",
            code => code,
        }
    }

    /// Returns the shared pool for the raw game banner code.
    pub(super) fn pool(&self) -> Option<Pool> {
        Some(match self.pool_code() {
            "100" => Pool::Beginner,
            "200" => Pool::Standard,
            "301" => Pool::Character,
            "302" => Pool::Weapon,
            "500" => Pool::ChronicledAndLightrace,
            _ => return None,
        })
    }

    /// Interprets the archived star rating, preserving missing or invalid values as unknown.
    pub(super) fn rarity(&self) -> Rarity {
        match self.rank_type.as_deref() {
            Some("3") => Rarity::Three,
            Some("4") => Rarity::Four,
            Some("5") => Rarity::Five,
            _ => Rarity::Unknown,
        }
    }

    /// Validates a draw and normalizes its ID and timestamp to local storage format.
    pub(crate) fn normalize(&mut self, timezone: i32) -> Result<(), String> {
        if self.id.len() > 19 || !is_decimal(&self.id) {
            return Err("id 必须是 1–19 位数字字符串".into());
        }
        self.id = self
            .id
            .parse::<u64>()
            .map_err(|error| error.to_string())?
            .to_string();
        if !is_decimal(&self.item_id) {
            return Err("item_id 必须是数字字符串".into());
        }
        self.pool().ok_or("gacha_type 无效")?;
        if self.uigf_gacha_type != self.pool_code() {
            return Err("uigf_gacha_type 与 gacha_type 不匹配".into());
        }
        let local = NaiveDateTime::parse_from_str(&self.time, TIME_FORMAT)
            .map_err(|_| "time 必须是有效的 YYYY-MM-DD HH:mm:ss")?;
        if local.format(TIME_FORMAT).to_string() != self.time || self.time.len() != 19 {
            return Err("time 必须是有效的 YYYY-MM-DD HH:mm:ss".into());
        }
        let utc = local
            .checked_sub_signed(Duration::hours(i64::from(timezone)))
            .ok_or("time 超出可表示范围")?;
        self.time = utc.format(TIME_FORMAT).to_string();
        if self.time.len() != 19 {
            return Err("time 转换为 UTC 后超出可表示范围".into());
        }
        Ok(())
    }

    /// Checks whether another copy represents the same draw with compatible facts.
    pub(super) fn agrees_with(&self, other: &Self) -> bool {
        fn compatible(left: Option<&str>, right: Option<&str>) -> bool {
            left.zip(right).is_none_or(|(left, right)| left == right)
        }
        self.time == other.time
            && self.item_id == other.item_id
            && self.gacha_type == other.gacha_type
            && compatible(self.count.as_deref(), other.count.as_deref())
            && compatible(self.rank_type.as_deref(), other.rank_type.as_deref())
    }

    /// Fills omitted optional fields from another compatible copy of this draw.
    pub(super) fn fill_missing_fields(&mut self, other: &Self) {
        if self.count.is_none() {
            self.count.clone_from(&other.count);
        }
        if self.rank_type.is_none() {
            self.rank_type.clone_from(&other.rank_type);
        }
        if self.name.is_none() {
            self.name.clone_from(&other.name);
        }
        if self.item_type.is_none() {
            self.item_type.clone_from(&other.item_type);
        }
    }

    /// Classifies the item as a character or weapon from `item_type` or its `item_id` range.
    pub(super) fn item_kind(&self) -> ItemKind {
        if let Some(kind) = self.item_type.as_deref().map(str::trim) {
            match kind.to_lowercase().as_str() {
                "角色"
                | "character"
                | "キャラクター"
                | "캐릭터"
                | "personnage"
                | "personaje"
                | "figur"
                | "nhân vật"
                | "ตัวละคร"
                | "karakter"
                | "персонаж"
                | "personaggio" => {
                    return ItemKind::Character;
                }
                "武器" | "weapon" | "arme" | "arma" | "armas" | "waffe" | "무기" | "vũ khí"
                | "อาวุธ" | "senjata" | "оружие" | "silah" => {
                    return ItemKind::Weapon;
                }
                _ => {}
            }
        }
        match self.item_id.parse::<u32>() {
            Ok(10_000_000..20_000_000) => ItemKind::Character,
            Ok(10_000..20_000) => ItemKind::Weapon,
            _ => ItemKind::Unknown,
        }
    }

    /// Returns the display name for this item, falling back to `物品 <item_id>`.
    pub(super) fn display_name(&self) -> String {
        self.name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map_or_else(|| format!("物品 {}", self.item_id), str::to_owned)
    }

    fn pool_label(&self) -> &str {
        match self.pool() {
            Some(pool) => pool.label(),
            None => self.gacha_type.as_str(),
        }
    }

    /// Checks whether this wish matches a keyword query across item, pool, or ID fields.
    pub(super) fn matches_query(&self, query: &str) -> bool {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return true;
        }
        self.display_name().to_lowercase().contains(&needle)
            || self.item_id.to_lowercase().contains(&needle)
            || self.pool_label().to_lowercase().contains(&needle)
            || self.id.to_lowercase().contains(&needle)
            || self
                .item_type
                .as_deref()
                .is_some_and(|item_type| item_type.to_lowercase().contains(&needle))
            || self.item_kind().label().contains(&needle)
    }

    /// Formats the draw for browsing, using the item ID when the name is absent.
    pub(super) fn label(&self) -> String {
        let pool = self.pool_label();
        let name = self.display_name();
        let rank = self
            .rank_type
            .as_deref()
            .filter(|rank| !rank.is_empty())
            .map_or_else(String::new, |rank| format!(" · {rank} 星"));
        format!("{} · {pool} · {name}{rank}", self.time)
    }
}

/// Holds one source UID's records from a UIGF archive.
#[derive(PartialEq, Eq)]
pub(super) struct Group {
    /// Identifies the source UID when its syntax is recognized.
    pub(super) uid: Option<String>,
    /// Records the whole-hour timezone offset declared for this group.
    pub(super) timezone: i32,
    /// Contains the normalized wish records in the group.
    pub(super) list: Vec<Wish>,
}

impl Group {
    /// Formats the declared whole-hour timezone offset for display.
    pub(super) fn timezone_label(&self) -> String {
        let sign = if self.timezone >= 0 { '+' } else { '-' };
        format!("UTC{sign}{:02}:00", self.timezone.unsigned_abs())
    }
}

/// Contains the original game wish groups and summaries of skipped data.
#[derive(PartialEq, Eq)]
pub(super) struct Archive {
    /// Records the validated UIGF archive version.
    pub(super) version: String,
    /// Lists the original game wish groups available for import.
    pub(super) groups: Vec<Group>,
    /// Names the unsupported data sections present in the file.
    pub(super) skipped: Vec<&'static str>,
}

impl Archive {
    /// Reads and validates a local UIGF v4.0–v4.2 file.
    pub(super) fn read(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|error| format!("无法读取 UIGF 文件：{error}"))?;
        let json = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
        let Object(RawArchive {
            info: Object(info),
            hk4e,
            hkrpg,
            nap,
            hk4e_ugc,
        }) = serde_json::from_slice(json).map_err(|error| {
            if error.is_data() {
                format!("UIGF 字段无效：{error}")
            } else {
                format!("UIGF JSON 损坏：{error}")
            }
        })?;
        let version = info
            .version
            .as_deref()
            .or(info.uigf_version.as_deref())
            .ok_or("UIGF 缺少有效的 info.version")?;
        if !matches!(version, "v4.0" | "v4.1" | "v4.2") {
            return Err(format!("不支持 UIGF {version}，请选择 v4.0–v4.2 文件"));
        }
        if info.version.is_none() {
            return Err("UIGF 缺少有效的 info.version".into());
        }
        if info
            .timestamp
            .is_none_or(|timestamp| timestamp.into_string().parse::<i64>().is_err())
            || info.app.is_none()
            || info.app_version.is_none()
        {
            return Err("UIGF 导出时间、来源或应用版本无效".into());
        }
        let skipped = [
            (hkrpg, "崩坏：星穹铁道"),
            (nap, "绝区零"),
            (hk4e_ugc, "千星奇域"),
        ]
        .into_iter()
        .filter_map(|(section, label)| section.map(|_| label))
        .collect::<Vec<_>>();
        let groups = hk4e
            .into_iter()
            .enumerate()
            .map(|(index, Object(group))| {
                read_group(group).map_err(|error| format!("原神记录组 {} 无效：{error}", index + 1))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            version: version.to_owned(),
            groups,
            skipped,
        })
    }
}

fn read_group(group: RawGroup) -> Result<Group, String> {
    if !(-23..=23).contains(&group.timezone) {
        return Err("timezone 必须是有效的整小时偏移".into());
    }
    if group.lang.as_deref().is_some_and(|lang| {
        !matches!(
            lang,
            "de-de"
                | "en-us"
                | "es-es"
                | "fr-fr"
                | "id-id"
                | "it-it"
                | "ja-jp"
                | "ko-kr"
                | "pt-pt"
                | "ru-ru"
                | "th-th"
                | "tr-tr"
                | "vi-vn"
                | "zh-cn"
                | "zh-tw"
        )
    }) {
        return Err("lang 不是 UIGF 支持的语言代码".into());
    }
    let uid = group
        .uid
        .map(TextOrInteger::into_string)
        .filter(|uid| validate_uid(uid).is_ok());
    let list = group
        .list
        .into_iter()
        .enumerate()
        .map(|(index, Object(mut wish))| {
            wish.normalize(group.timezone)
                .map_err(|error| format!("第 {} 条记录：{error}", index + 1))?;
            Ok(wish)
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Group {
        uid,
        timezone: group.timezone,
        list,
    })
}

fn is_decimal(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

/// Encodes one UID's wishes as a standalone UIGF v4.2 archive.
pub(super) fn encode(uid: &str, list: &[Wish]) -> Result<Vec<u8>, String> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_secs();
    serde_json::to_vec_pretty(&json!({
        "info": {
            "version": "v4.2",
            "export_timestamp": timestamp,
            "export_app": "Genshin-Go",
            "export_app_version": env!("CARGO_PKG_VERSION"),
        },
        "hk4e": [{ "uid": uid, "timezone": 0, "list": list }],
    }))
    .map_err(|error| format!("无法生成 UIGF 文件：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempJson(std::path::PathBuf);

    impl TempJson {
        fn new(name: &str, content: &str) -> Result<Self, String> {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos());
            let path = std::env::temp_dir().join(format!(
                "genshin-go-wish-archive-{name}-{}-{nanos}.json",
                std::process::id()
            ));
            fs::write(&path, content).map_err(|error| error.to_string())?;
            Ok(Self(path))
        }
    }

    impl Drop for TempJson {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn sample_wish(id: &str, item_id: &str, item_type: Option<&str>, name: Option<&str>) -> Wish {
        Wish {
            id: id.to_owned(),
            time: "2025-10-09 08:00:00".to_owned(),
            item_id: item_id.to_owned(),
            gacha_type: "301".to_owned(),
            uigf_gacha_type: "301".to_owned(),
            name: name.map(str::to_owned),
            rank_type: Some("5".to_owned()),
            item_type: item_type.map(str::to_owned),
            count: None,
        }
    }

    #[test]
    fn reads_uigf_v4_0_through_v4_2_and_preserves_version_timezone_and_skipped_games()
    -> Result<(), String> {
        for version in ["v4.0", "v4.1", "v4.2"] {
            let file = TempJson::new(
                version,
                &format!(
                    r#"{{
                        "info": {{
                            "version": "{version}",
                            "export_timestamp": 1760000000,
                            "export_app": "test",
                            "export_app_version": "1"
                        }},
                        "hk4e": [
                            {{
                                "uid": "123456789",
                                "timezone": 8,
                                "list": [
                                    {{
                                        "id": "1000000000000000001",
                                        "item_id": "10000002",
                                        "name": "神里绫华",
                                        "time": "2025-10-09 16:00:00",
                                        "gacha_type": "400",
                                        "uigf_gacha_type": "301",
                                        "rank_type": "5"
                                    }}
                                ]
                            }},
                            {{
                                "timezone": -5,
                                "list": [
                                    {{
                                        "id": "1000000000000000002",
                                        "item_id": "11401",
                                        "time": "2025-10-09 03:00:00",
                                        "gacha_type": "302",
                                        "uigf_gacha_type": "302",
                                        "rank_type": "4"
                                    }}
                                ]
                            }}
                        ],
                        "hkrpg": [],
                        "nap": [],
                        "hk4e_ugc": []
                    }}"#
                ),
            )?;
            let archive = Archive::read(&file.0)?;
            assert_eq!(archive.version, version);
            assert_eq!(
                archive.skipped,
                vec!["崩坏：星穹铁道", "绝区零", "千星奇域"]
            );
            assert_eq!(archive.groups.len(), 2);
            assert_eq!(archive.groups[0].uid.as_deref(), Some("123456789"));
            assert_eq!(archive.groups[0].timezone, 8);
            assert_eq!(archive.groups[0].timezone_label(), "UTC+08:00");
            assert_eq!(archive.groups[0].list[0].time, "2025-10-09 08:00:00");
            assert_eq!(archive.groups[1].uid, None);
            assert_eq!(archive.groups[1].timezone, -5);
            assert_eq!(archive.groups[1].timezone_label(), "UTC-05:00");
            assert_eq!(archive.groups[1].list[0].time, "2025-10-09 08:00:00");
        }
        Ok(())
    }

    #[test]
    fn resolves_item_kind_from_explicit_type_or_item_id_fallback() {
        assert_eq!(
            sample_wish("1", "999", Some("角色"), None).item_kind(),
            ItemKind::Character
        );
        assert_eq!(
            sample_wish("2", "999", Some("Character"), None).item_kind(),
            ItemKind::Character
        );
        assert_eq!(
            sample_wish("3", "999", Some("武器"), None).item_kind(),
            ItemKind::Weapon
        );
        assert_eq!(
            sample_wish("4", "999", Some("Weapon"), None).item_kind(),
            ItemKind::Weapon
        );
        assert_eq!(
            sample_wish("5", "10000002", None, None).item_kind(),
            ItemKind::Character
        );
        assert_eq!(
            sample_wish("6", "11401", None, None).item_kind(),
            ItemKind::Weapon
        );
        assert_eq!(
            sample_wish("7", "999", None, None).item_kind(),
            ItemKind::Unknown
        );
        assert_eq!(ItemKind::Character.label(), "角色");
        assert_eq!(ItemKind::Weapon.label(), "武器");
        assert_eq!(ItemKind::Unknown.label(), "未分类");
    }

    #[test]
    fn matches_queries_and_round_trips_v4_2_encoding() -> Result<(), String> {
        let ayaka = sample_wish(
            "1000000000000000001",
            "10000002",
            Some("Character"),
            Some("神里绫华"),
        );
        assert_eq!(ayaka.display_name(), "神里绫华");
        assert_eq!(ayaka.pool_label(), "角色活动祈愿");
        assert!(ayaka.matches_query("绫华"));
        assert!(ayaka.matches_query("10000002"));
        assert!(ayaka.matches_query("角色活动"));
        assert!(ayaka.matches_query("character"));
        assert!(ayaka.matches_query("1000000000000000001"));
        assert!(!ayaka.matches_query("西风剑"));

        let nameless = sample_wish("1000000000000000002", "11401", None, Some("   "));
        assert_eq!(nameless.display_name(), "物品 11401");

        assert_eq!(Pool::ALL.len(), 5);
        assert_eq!(Pool::Weapon.meta().five_star_limit, Some(80));
        assert_eq!(Pool::Beginner.meta().five_star_limit, None);

        let encoded = encode("123456789", std::slice::from_ref(&ayaka))?;
        let text = String::from_utf8(encoded).map_err(|error| error.to_string())?;
        let file = TempJson::new("roundtrip", &text)?;
        let decoded = Archive::read(&file.0)?;
        assert_eq!(decoded.version, "v4.2");
        assert_eq!(decoded.groups.len(), 1);
        assert_eq!(decoded.groups[0].uid.as_deref(), Some("123456789"));
        assert_eq!(decoded.groups[0].timezone, 0);
        assert_eq!(decoded.groups[0].list, vec![ayaka]);
        Ok(())
    }
}
