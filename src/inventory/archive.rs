use crate::archive_json::object_list;
use chrono::{DateTime, SecondsFormat};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::{self, Write},
};

const MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Inventory {
    #[serde(deserialize_with = "object_list")]
    pub(crate) weapons: Vec<Weapon>,
    #[serde(deserialize_with = "object_list")]
    pub(crate) artifacts: Vec<Artifact>,
    pub(crate) materials: BTreeMap<String, u32>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct Weapon {
    pub(crate) key: String,
    pub(crate) level: u8,
    pub(crate) ascension: u8,
    pub(crate) refinement: u8,
    pub(crate) location: Option<String>,
    pub(crate) lock: Option<bool>,
    #[serde(default, flatten)]
    pub(crate) extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Artifact {
    pub(crate) set_key: String,
    pub(crate) slot_key: String,
    pub(crate) rarity: u8,
    pub(crate) main_stat_key: String,
    pub(crate) level: u8,
    #[serde(deserialize_with = "object_list")]
    pub(crate) substats: Vec<Substat>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "object_list"
    )]
    pub(crate) unactivated_substats: Vec<Substat>,
    pub(crate) location: Option<String>,
    pub(crate) lock: Option<bool>,
    #[serde(default, flatten)]
    pub(crate) extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Substat {
    pub(crate) key: String,
    pub(crate) value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) initial_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) rolls: Vec<f64>,
    #[serde(default, flatten)]
    pub(crate) extra: BTreeMap<String, Value>,
}

pub(super) struct CaptureTime {
    pub original: String,
    pub nanos: i64,
}

impl CaptureTime {
    pub(super) fn from_millis(millis: i64) -> Result<Self, String> {
        let time = DateTime::from_timestamp_millis(millis)
            .ok_or("内置抓包采集时间无效")?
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
        #[serde(rename_all = "camelCase")]
        struct Metadata<'a> {
            uid: &'a str,
            captured_at: &'a str,
        }

        #[derive(Serialize)]
        struct Export<'a> {
            format: &'static str,
            version: u8,
            source: &'a str,
            metadata: Metadata<'a>,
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
                metadata: Metadata { uid, captured_at },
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
