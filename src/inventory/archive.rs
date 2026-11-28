use crate::{
    archive_json::{Object, object_list},
    profile::validate_uid,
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

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Metadata {
    uid: Option<String>,
    captured_at: Option<String>,
}

pub(super) struct Archive {
    pub version: u8,
    pub source: String,
    pub uid: Option<String>,
    pub captured_at: Option<String>,
    pub inventory: Inventory,
    pub coverage: u8,
    pub omitted_categories: Vec<&'static str>,
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Inventory {
    #[serde(deserialize_with = "object_list")]
    pub weapons: Vec<Weapon>,
    #[serde(deserialize_with = "object_list")]
    pub artifacts: Vec<Artifact>,
    #[serde(deserialize_with = "material_map")]
    pub materials: BTreeMap<String, u32>,
}

fn material_map<'de, D: serde::Deserializer<'de>>(
    decoder: D,
) -> Result<BTreeMap<String, u32>, D::Error> {
    MaterialCounts::deserialize(decoder).map(|counts| counts.0)
}

#[derive(Deserialize, PartialEq, Serialize)]
pub(super) struct Weapon {
    key: String,
    level: u8,
    ascension: u8,
    refinement: u8,
    location: Option<String>,
    lock: Option<bool>,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Artifact {
    set_key: String,
    slot_key: String,
    rarity: u8,
    main_stat_key: String,
    level: u8,
    #[serde(deserialize_with = "object_list")]
    substats: Vec<Substat>,
    location: Option<String>,
    lock: Option<bool>,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

#[derive(Deserialize, PartialEq, Serialize)]
struct Substat {
    key: String,
    value: f64,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

pub(super) struct CaptureTime {
    pub original: String,
    pub nanos: i64,
}

impl CaptureTime {
    pub(super) fn from_millis(millis: i64) -> Result<Self, String> {
        let time = DateTime::from_timestamp_millis(millis)
            .ok_or("GOOD 文件中的采集时间无效")?
            .to_rfc3339_opts(SecondsFormat::Millis, true);
        Self::parse(&time)
    }

    pub(super) fn parse(original: &str) -> Result<Self, String> {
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
}

impl Archive {
    pub(super) fn read(path: &Path) -> Result<Self, String> {
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
            .map_err(|error| format!("无法读取 GOOD 文件：{error}"))?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("GOOD 文件超过 16 MB".into());
        }
        let Object(good): Object<Good> =
            serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
                .map_err(|error| format!("GOOD 文件格式无效：{error}"))?;
        if good.format != "GOOD" || !valid_good_source(good.version, &good.source) {
            return Err("请选择包含来源信息的 GOOD v1、v2 或 v3 文件".into());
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
            return Err("GOOD 文件未包含武器、圣遗物或材料。请检查导出范围。".into());
        }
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
        inventory.validate()?;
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

    pub(super) fn suggested_time(&self, path: &Path) -> String {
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

pub(super) fn valid_good_source(version: u8, source: &str) -> bool {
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
            return Err("GOOD 文件中的游戏 UID 相互冲突".into());
        }
        let uid = metadata_uid.map(str::to_owned).or(leyline_uid);
        if let Some(uid) = &uid {
            validate_uid(uid).map_err(|_| "GOOD 文件中的游戏 UID 无效")?;
        }
        let metadata_time = metadata_time.map(CaptureTime::parse).transpose()?;
        let good_time = self.timestamp.map(CaptureTime::from_millis).transpose()?;
        if let (Some(metadata_time), Some(good_time)) = (&metadata_time, &good_time)
            && metadata_time.nanos != good_time.nanos
        {
            return Err("GOOD 文件中的采集时间相互冲突".into());
        }
        Ok((uid, metadata_time.or(good_time).map(|time| time.original)))
    }
}

impl Inventory {
    pub(super) fn validate_coverage(&self, coverage: u8) -> Result<(), String> {
        if !(1..=super::ALL).contains(&coverage)
            || (coverage & super::WEAPONS == 0 && !self.weapons.is_empty())
            || (coverage & super::ARTIFACTS == 0 && !self.artifacts.is_empty())
            || (coverage & super::MATERIALS == 0 && !self.materials.is_empty())
        {
            return Err("背包快照的类别标记与内容不一致".into());
        }
        self.validate()
    }

    pub(super) fn validate(&self) -> Result<(), String> {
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
                || artifact.substats.iter().any(|stat| {
                    stat.value < 0.0 || (stat.key.trim().is_empty() && stat.value != 0.0)
                })
            {
                return Err(format!("第 {} 件圣遗物的记录无效", index + 1));
            }
        }
        if self.materials.keys().any(|key| key.trim().is_empty()) {
            return Err("材料记录须包含有效的 GOOD 标识".into());
        }
        Ok(())
    }

    pub(super) fn encode(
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

    pub(super) fn ensure_encoded_within_limit(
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

impl Weapon {
    pub(super) fn label(&self) -> String {
        format!(
            "{} · 等级 {} · 突破 {} · 精炼 {}{}",
            self.key,
            self.level,
            self.ascension,
            self.refinement,
            equipment_status(self.location.as_deref(), self.lock),
        )
    }
}

impl Artifact {
    pub(super) fn label(&self) -> String {
        let slot = match self.slot_key.as_str() {
            "flower" => "生之花",
            "plume" => "死之羽",
            "sands" => "时之沙",
            "goblet" => "空之杯",
            "circlet" => "理之冠",
            other => other,
        };
        let mut label = format!(
            "{} · {slot} · {} 星 · +{} · 主词条 {}{}",
            self.set_key,
            self.rarity,
            self.level,
            self.main_stat_key,
            equipment_status(self.location.as_deref(), self.lock),
        );
        let stats = self
            .substats
            .iter()
            .filter(|stat| !stat.key.trim().is_empty() && stat.value > 0.0)
            .map(|stat| {
                let unit = if stat.key.ends_with('_') { "%" } else { "" };
                format!("{} {}{unit}", stat.key, stat.value)
            })
            .collect::<Vec<_>>()
            .join("、");
        if !stats.is_empty() {
            label.push_str(" · 副词条 ");
            label.push_str(&stats);
        }
        label
    }
}

fn equipment_status(location: Option<&str>, locked: Option<bool>) -> String {
    let mut status = String::new();
    if let Some(owner) = location.filter(|owner| !owner.is_empty()) {
        status.push_str(" · 装备于 ");
        status.push_str(owner);
    }
    if locked == Some(true) {
        status.push_str(" · 已锁定");
    }
    status
}
