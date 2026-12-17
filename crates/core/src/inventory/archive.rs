use crate::{
    archive_json::{Object, object_list},
    model::validate_uid,
};
use chrono::{DateTime, NaiveDateTime, SecondsFormat};
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fmt,
    fs::File,
    io::{self, Read, Write},
    path::Path,
};

const MAX_BYTES: u64 = 16 * 1024 * 1024;

/// One readable GOOD v1–v3 file together with its declared identity.
#[derive(Debug)]
pub struct Archive {
    /// GOOD schema version.
    pub version: u8,
    /// Emitting tool recorded in the file.
    pub source: String,
    /// Game UID declared by the file, when present.
    pub uid: Option<String>,
    /// Original capture time with its time zone, when declared.
    pub captured_at: Option<String>,
    /// Parsed inventory records.
    pub inventory: Inventory,
    /// Categories the file actually supplied.
    pub coverage: u8,
    /// Categories an Inventory Kamera export omitted entirely.
    pub omitted_categories: Vec<&'static str>,
}

#[derive(Deserialize)]
struct Good {
    format: String,
    version: u8,
    source: String,
    metadata: Option<Object<Metadata>>,
    timestamp: Option<i64>,
    gi_player: Option<Object<LeylinePlayer>>,
    #[serde(default)]
    gi_off: Vec<String>,
    weapons: Option<Vec<Object<Weapon>>>,
    artifacts: Option<Vec<Object<Artifact>>>,
    materials: Option<MaterialCounts>,
}

#[derive(Deserialize)]
struct LeylinePlayer {
    uid: Option<u64>,
}

struct MaterialCounts(BTreeMap<String, u32>);

impl<'de> Deserialize<'de> for MaterialCounts {
    fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        struct MaterialVisitor;

        impl<'de> Visitor<'de> for MaterialVisitor {
            type Value = MaterialCounts;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object of material quantities")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut entries: M) -> Result<Self::Value, M::Error> {
                let mut materials = BTreeMap::new();
                while let Some((key, quantity)) = entries.next_entry::<String, u32>()? {
                    match materials.entry(key) {
                        std::collections::btree_map::Entry::Vacant(entry) => {
                            entry.insert(quantity);
                        }
                        std::collections::btree_map::Entry::Occupied(entry) => {
                            return Err(serde::de::Error::custom(format!(
                                "材料标识重复：{}",
                                entry.key()
                            )));
                        }
                    }
                }
                Ok(MaterialCounts(materials))
            }
        }

        decoder.deserialize_map(MaterialVisitor)
    }
}

fn material_map<'de, D: serde::Deserializer<'de>>(
    decoder: D,
) -> Result<BTreeMap<String, u32>, D::Error> {
    MaterialCounts::deserialize(decoder).map(|counts| counts.0)
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captured_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    #[serde(deserialize_with = "object_list")]
    pub weapons: Vec<Weapon>,
    #[serde(deserialize_with = "object_list")]
    pub artifacts: Vec<Artifact>,
    #[serde(deserialize_with = "material_map")]
    pub materials: BTreeMap<String, u32>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Weapon {
    pub key: String,
    pub level: u8,
    pub ascension: u8,
    pub refinement: u8,
    pub location: Option<String>,
    pub lock: Option<bool>,
    #[serde(default, flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    pub set_key: String,
    pub slot_key: String,
    pub rarity: u8,
    pub main_stat_key: String,
    pub level: u8,
    #[serde(deserialize_with = "object_list")]
    pub substats: Vec<Substat>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "object_list"
    )]
    pub unactivated_substats: Vec<Substat>,
    pub location: Option<String>,
    pub lock: Option<bool>,
    #[serde(default, flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Substat {
    pub key: String,
    pub value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rolls: Vec<f64>,
    #[serde(default, flatten)]
    pub extra: BTreeMap<String, Value>,
}

pub struct CaptureTime {
    pub original: String,
    pub nanos: i64,
}

impl CaptureTime {
    pub fn from_millis(millis: i64) -> Result<Self, String> {
        let time = DateTime::from_timestamp_millis(millis)
            .ok_or("内置抓包采集时间无效")?
            .to_rfc3339_opts(SecondsFormat::Millis, true);
        Self::parse(&time)
    }

    pub fn parse(original: &str) -> Result<Self, String> {
        let original = original.trim();
        let nanos = DateTime::parse_from_rfc3339(original)
            .ok()
            .and_then(|time| time.timestamp_nanos_opt())
            .ok_or("请输入含时区的原始采集时间，例如 2026-10-09T08:00:00+08:00")?;
        Ok(Self {
            original: original.to_owned(),
            nanos,
        })
    }

    /// Returns the explicit UTC offset recorded in the original capture time.
    pub fn timezone(&self) -> String {
        DateTime::parse_from_rfc3339(&self.original)
            .map_or_else(|_| "未知".into(), |time| time.format("%:z").to_string())
    }

    /// Formats a stored RFC3339 capture time as `YYYY-MM-DD HH:mm` for player display.
    #[must_use]
    pub fn format_display(raw: &str) -> String {
        DateTime::parse_from_rfc3339(raw.trim()).map_or_else(
            |_| raw.trim().to_owned(),
            |time| time.format("%Y-%m-%d %H:%M").to_string(),
        )
    }
}

impl Archive {
    /// Reads one GOOD v1–v3 file and validates its identity and inventory.
    pub fn read(path: &Path) -> Result<Self, String> {
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
            .map_err(|error| {
                format!("无法读取背包快照文件：{}", crate::player_error::io(&error))
            })?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("背包快照文件超过 16 MB".into());
        }
        let Object(good): Object<Good> = serde_json::from_slice(
            bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes),
        )
        .map_err(|error| {
            format!(
                "背包快照文件无法读取：{}",
                crate::player_error::json(&error)
            )
        })?;
        if good.format != "GOOD" || !valid_good_source(good.version, &good.source) {
            return Err("无法识别该背包快照文件，请使用扫描工具重新导出".into());
        }
        if good.gi_off.iter().any(|category| {
            matches!(
                category.as_str(),
                "weapons" | "artifacts" | "materials" | "gi_player.numbers" | "gi_teapot"
            )
        }) {
            return Err("文件包含未完整共享的背包数据，请导出完整的武器、圣遗物和材料。".into());
        }
        let omitted_categories = [
            (good.weapons.is_none(), "武器"),
            (good.artifacts.is_none(), "圣遗物"),
            (good.materials.is_none(), "材料"),
        ]
        .into_iter()
        .filter_map(|(omitted, name)| omitted.then_some(name))
        .collect::<Vec<_>>();
        let supplied = (u8::from(good.weapons.is_some()) * super::WEAPONS)
            | (u8::from(good.artifacts.is_some()) * super::ARTIFACTS)
            | (u8::from(good.materials.is_some()) * super::MATERIALS);
        if supplied == 0 {
            return Err("背包快照文件未包含武器、圣遗物或材料。请检查导出范围。".into());
        }
        // Only Inventory Kamera v2 omits zero-count categories without claiming
        // that the player owns none; other exports must provide every category.
        let omitted_categories = if good.version == 2 && good.source == "Inventory_Kamera" {
            omitted_categories
        } else {
            Vec::new()
        };
        let (uid, captured_at) = good.identity()?;
        let inventory = Inventory {
            weapons: good
                .weapons
                .unwrap_or_default()
                .into_iter()
                .map(|Object(weapon)| weapon)
                .collect(),
            artifacts: good
                .artifacts
                .unwrap_or_default()
                .into_iter()
                .map(|Object(artifact)| artifact)
                .collect(),
            materials: good
                .materials
                .map_or_else(BTreeMap::new, |MaterialCounts(materials)| materials),
        };
        inventory.validate_coverage(supplied)?;
        Ok(Self {
            version: good.version,
            source: good.source,
            uid,
            captured_at,
            inventory,
            coverage: supplied,
            omitted_categories,
        })
    }

    /// Reads the capture time implied by the source tool's original file name.
    pub fn suggested_time(&self, path: &Path) -> String {
        if let Some(time) = &self.captured_at {
            return time.clone();
        }
        let (prefix, format) = match self.source.as_str() {
            "Inventory_Kamera" => ("genshinData_GOOD_", "%Y_%m_%d_%H_%M"),
            "yas-GOODScanner" => ("genshin_export_", "%Y-%m-%d_%H-%M-%S"),
            _ => return String::new(),
        };
        path.file_stem()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix(prefix))
            .and_then(|time| NaiveDateTime::parse_from_str(time, format).ok())
            .map_or_else(String::new, |time| {
                time.format("%Y-%m-%dT%H:%M:%S").to_string()
            })
    }
}

/// Reports whether one GOOD source declaration is complete enough to import.
pub fn valid_good_source(version: u8, source: &str) -> bool {
    matches!(version, 1..=3) && !source.trim().is_empty()
}

impl Good {
    fn identity(&self) -> Result<(Option<String>, Option<String>), String> {
        let (metadata_uid, metadata_time) = self
            .metadata
            .as_ref()
            .map_or((None, None), |Object(metadata)| {
                (metadata.uid.as_deref(), metadata.captured_at.as_deref())
            });
        let leyline_uid = self
            .gi_player
            .as_ref()
            .and_then(|Object(player)| player.uid)
            .map(|uid| uid.to_string());
        if let (Some(metadata_uid), Some(leyline_uid)) = (metadata_uid, &leyline_uid)
            && metadata_uid != leyline_uid
        {
            return Err("背包快照文件中的游戏 UID 相互冲突".into());
        }
        let uid = metadata_uid.map(str::to_owned).or(leyline_uid);
        if let Some(uid) = &uid {
            validate_uid(uid).map_err(|_| "背包快照文件中的游戏 UID 无效")?;
        }
        let metadata_time = metadata_time.map(CaptureTime::parse).transpose()?;
        let good_time = self.timestamp.map(CaptureTime::from_millis).transpose()?;
        if let (Some(metadata_time), Some(good_time)) = (&metadata_time, &good_time)
            && metadata_time.nanos != good_time.nanos
        {
            return Err("背包快照文件中的采集时间相互冲突".into());
        }
        Ok((uid, metadata_time.or(good_time).map(|time| time.original)))
    }
}

impl Inventory {
    pub fn validate_coverage(&self, coverage: u8) -> Result<(), String> {
        if !(1..=super::ALL).contains(&coverage)
            || (coverage & super::WEAPONS == 0 && !self.weapons.is_empty())
            || (coverage & super::ARTIFACTS == 0 && !self.artifacts.is_empty())
            || (coverage & super::MATERIALS == 0 && !self.materials.is_empty())
        {
            return Err("背包快照的类别标记与内容不一致".into());
        }
        self.validate()
    }

    pub fn validate(&self) -> Result<(), String> {
        for (index, weapon) in self.weapons.iter().enumerate() {
            if weapon.key.trim().is_empty()
                || !(1..=100).contains(&weapon.level)
                || weapon.ascension > 6
                || !(1..=5).contains(&weapon.refinement)
            {
                return Err(format!("第 {} 件武器的记录无效", index + 1));
            }
        }
        for (index, artifact) in self.artifacts.iter().enumerate() {
            if artifact.set_key.trim().is_empty()
                || artifact.slot_key.trim().is_empty()
                || artifact.main_stat_key.trim().is_empty()
                || !(1..=5).contains(&artifact.rarity)
                || artifact.level > 20
                || artifact
                    .substats
                    .iter()
                    .chain(&artifact.unactivated_substats)
                    .any(|stat| {
                        stat.value < 0.0 || (stat.key.trim().is_empty() && stat.value != 0.0)
                    })
            {
                return Err(format!("第 {} 件圣遗物的记录无效", index + 1));
            }
        }
        if self.materials.keys().any(|key| key.trim().is_empty()) {
            return Err("材料记录缺少有效的材料标识".into());
        }
        Ok(())
    }

    pub fn encode(
        &self,
        version: u8,
        source: &str,
        uid: &str,
        captured_at: &str,
        coverage: u8,
    ) -> Result<Vec<u8>, String> {
        let mut writer = LimitedWriter::new(Vec::new());
        self.write_good(&mut writer, version, source, uid, captured_at, coverage)?;
        Ok(writer.inner)
    }

    pub fn ensure_encoded_within_limit(
        &self,
        version: u8,
        source: &str,
        uid: &str,
        captured_at: &str,
        coverage: u8,
    ) -> Result<(), String> {
        let mut writer = LimitedWriter::new(io::sink());
        self.write_good(&mut writer, version, source, uid, captured_at, coverage)
    }

    fn write_good<W: Write>(
        &self,
        writer: &mut LimitedWriter<W>,
        version: u8,
        source: &str,
        uid: &str,
        captured_at: &str,
        coverage: u8,
    ) -> Result<(), String> {
        #[derive(Serialize)]
        struct Export<'a> {
            format: &'static str,
            version: u8,
            source: &'a str,
            metadata: Metadata,
            #[serde(skip_serializing_if = "Option::is_none")]
            weapons: Option<&'a [Weapon]>,
            #[serde(skip_serializing_if = "Option::is_none")]
            artifacts: Option<&'a [Artifact]>,
            #[serde(skip_serializing_if = "Option::is_none")]
            materials: Option<&'a BTreeMap<String, u32>>,
        }
        serde_json::to_writer(
            &mut *writer,
            &Export {
                format: "GOOD",
                version,
                source,
                metadata: Metadata {
                    uid: Some(uid.to_owned()),
                    captured_at: Some(captured_at.to_owned()),
                },
                weapons: (coverage & super::WEAPONS != 0).then_some(&self.weapons),
                artifacts: (coverage & super::ARTIFACTS != 0).then_some(&self.artifacts),
                materials: (coverage & super::MATERIALS != 0).then_some(&self.materials),
            },
        )
        .map_err(|error| {
            if writer.exceeded {
                "背包记录编码后超过 16 MB".into()
            } else {
                format!("无法编码背包备份：{error}")
            }
        })
    }
}

struct LimitedWriter<W> {
    inner: W,
    written: u64,
    exceeded: bool,
}

impl<W> LimitedWriter<W> {
    fn new(inner: W) -> Self {
        Self {
            inner,
            written: 0,
            exceeded: false,
        }
    }
}

impl<W: Write> Write for LimitedWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.written = self.written.saturating_add(buf.len() as u64);
        if self.written > MAX_BYTES {
            self.exceeded = true;
            return Err(io::Error::other("背包记录编码后超过 16 MB"));
        }
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "fixture setup and assertions fail fast with their context"
)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};

    static FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    fn temp_file(contents: impl AsRef<[u8]>, suffix: &str) -> std::path::PathBuf {
        let sequence = FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "genshin-go-good-{}-{sequence}-{suffix}.json",
            std::process::id()
        ));
        std::fs::write(&path, contents).expect("write GOOD fixture");
        path
    }

    fn good(version: u8, source: &str) -> Value {
        json!({
            "format": "GOOD",
            "version": version,
            "source": source,
            "metadata": {
                "uid": "123456789",
                "capturedAt": "2026-10-09T08:00:00+08:00"
            },
            "weapons": [{
                "key": "DullBlade",
                "level": 20,
                "ascension": 1,
                "refinement": 1,
                "location": "",
                "lock": false
            }],
            "artifacts": [{
                "setKey": "GladiatorsFinale",
                "slotKey": "flower",
                "rarity": 5,
                "mainStatKey": "hp",
                "level": 20,
                "substats": [{ "key": "critRate_", "value": 6.6 }],
                "location": "",
                "lock": false
            }],
            "materials": { "Mora": 500, "Wolfhook": 12 }
        })
    }

    #[test]
    fn reads_good_v1_through_v3_with_identity_timezone_and_coverage() {
        for version in 1..=3 {
            let path = temp_file(
                serde_json::to_vec(&good(version, "Test-Export")).expect("encode"),
                &format!("v{version}"),
            );
            let archive = Archive::read(&path).expect("valid GOOD");
            assert_eq!(archive.version, version);
            assert_eq!(archive.source, "Test-Export");
            assert_eq!(archive.uid.as_deref(), Some("123456789"));
            assert_eq!(
                archive.captured_at.as_deref(),
                Some("2026-10-09T08:00:00+08:00")
            );
            assert_eq!(archive.coverage, super::super::ALL);
            assert_eq!(archive.inventory.materials.get("Mora"), Some(&500));
            let timezone =
                match CaptureTime::parse(archive.captured_at.as_deref().unwrap_or_default()) {
                    Ok(time) => time.timezone(),
                    Err(_) => String::new(),
                };
            assert_eq!(timezone, "+08:00");
            std::fs::remove_file(path).expect("remove fixture");
        }
    }

    #[test]
    fn inventory_kamera_v2_marks_omitted_categories_for_explicit_empty_confirmation() {
        let mut value = good(2, "Inventory_Kamera");
        value.as_object_mut().expect("object").remove("materials");
        let path = temp_file(serde_json::to_vec(&value).expect("encode"), "kamera");
        let archive = Archive::read(&path).expect("valid Inventory Kamera");
        assert_eq!(archive.omitted_categories, vec!["材料"]);
        assert_eq!(
            archive.coverage,
            super::super::WEAPONS | super::super::ARTIFACTS
        );
        std::fs::remove_file(path).expect("remove fixture");
    }

    #[test]
    fn rejects_conflicting_identity_incomplete_sharing_and_invalid_records() {
        let mut conflict = good(3, "Test-Export");
        conflict["gi_player"] = json!({ "uid": 987_654_321 });
        let path = temp_file(serde_json::to_vec(&conflict).expect("encode"), "uid");
        assert!(
            Archive::read(&path)
                .expect_err("uid conflict")
                .contains("相互冲突")
        );
        std::fs::remove_file(path).expect("remove fixture");

        let mut conflict = good(3, "Test-Export");
        conflict["timestamp"] = json!(1_760_000_000_000_i64);
        let path = temp_file(serde_json::to_vec(&conflict).expect("encode"), "time");
        assert!(
            Archive::read(&path)
                .expect_err("time conflict")
                .contains("相互冲突")
        );
        std::fs::remove_file(path).expect("remove fixture");

        let mut hidden = good(3, "Leyline");
        hidden["gi_off"] = json!(["materials"]);
        let path = temp_file(serde_json::to_vec(&hidden).expect("encode"), "off");
        assert!(
            Archive::read(&path)
                .expect_err("gi_off")
                .contains("未完整共享")
        );
        std::fs::remove_file(path).expect("remove fixture");

        let mut invalid = good(3, "Test-Export");
        invalid["weapons"][0]["level"] = json!(0);
        let path = temp_file(serde_json::to_vec(&invalid).expect("encode"), "invalid");
        assert!(
            Archive::read(&path)
                .expect_err("invalid weapon")
                .contains("武器")
        );
        std::fs::remove_file(path).expect("remove fixture");

        let duplicate = br#"{
            "format": "GOOD", "version": 3, "source": "Test-Export",
            "metadata": { "uid": "123456789", "capturedAt": "2026-10-09T08:00:00+08:00" },
            "materials": { "Mora": 1, "Mora": 2 }
        }"#;
        let path = temp_file(duplicate, "duplicate");
        assert!(
            Archive::read(&path)
                .expect_err("duplicate material")
                .contains("无法读取")
        );
        std::fs::remove_file(path).expect("remove fixture");
    }

    #[test]
    fn suggests_capture_time_from_the_source_file_name_when_metadata_is_missing() {
        let mut value = good(2, "Inventory_Kamera");
        value.as_object_mut().expect("object").remove("metadata");
        let path = temp_file(serde_json::to_vec(&value).expect("encode"), "time");
        let named = path.with_file_name("genshinData_GOOD_2026_10_09_08_00.json");
        std::fs::rename(&path, &named).expect("rename fixture");
        let archive = Archive::read(&named).expect("valid GOOD");
        assert_eq!(archive.suggested_time(&named), "2026-10-09T08:00:00");
        std::fs::remove_file(named).expect("remove fixture");
    }

    #[test]
    fn formats_display_capture_times_for_players() {
        assert_eq!(
            CaptureTime::format_display("2025-10-09T08:53:20.200Z"),
            "2025-10-09 08:53"
        );
        assert_eq!(
            CaptureTime::format_display("2026-10-09T08:00:00+08:00"),
            "2026-10-09 08:00"
        );
        assert_eq!(CaptureTime::format_display("  raw-value "), "raw-value");
    }
}
