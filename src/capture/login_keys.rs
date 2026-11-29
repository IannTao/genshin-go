//! Loads the login dispatch key table used to decrypt captured game traffic.

use std::{
    collections::{BTreeMap, HashMap},
    fmt, fs,
    path::{Path, PathBuf},
};

use auto_artifactarium::EMBEDDED_INITIAL_KEYS;
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde::{
    Deserialize,
    de::{MapAccess, Visitor},
};

const DISPATCH_KEY_BYTES: usize = 4096;

/// Dispatch keys indexed by game protocol version.
pub(crate) type KeyMap = HashMap<u16, Vec<u8>>;

/// The validated key table and how it was assembled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DispatchKeys {
    keys: KeyMap,
    report: KeyLoadReport,
}

/// Describes whether application-side keys were applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KeyLoadReport {
    external_path: Option<PathBuf>,
    external_versions: usize,
    warnings: Vec<String>,
}

impl KeyLoadReport {
    /// Returns the application-side key file that was considered.
    #[must_use]
    pub(crate) fn external_path(&self) -> Option<&Path> {
        self.external_path.as_deref()
    }

    /// Returns how many versions the application-side file supplied.
    #[must_use]
    pub(crate) const fn external_versions(&self) -> usize {
        self.external_versions
    }

    /// Returns readable fallback and validation notices for the caller to surface.
    #[must_use]
    pub(crate) fn warnings(&self) -> &[String] {
        &self.warnings
    }
}

impl DispatchKeys {
    /// Loads the library's embedded keys, then applies `<launcher dir>/keys/gi.json` overrides.
    pub(crate) fn load_default() -> Result<Self, KeyTableError> {
        let Some(path) = default_key_file_path() else {
            let mut loaded = Self::load(None)?;
            loaded
                .report
                .warnings
                .push("无法定位启动器目录，应用旁密钥文件不可用；使用内置密钥".to_owned());
            return Ok(Self::finish(loaded.keys, loaded.report));
        };
        Self::load(Some(&path))
    }

    /// Loads embedded keys and overlays an explicit application-side key file.
    ///
    /// Matching versions are replaced and new versions are added, so a key rotation
    /// does not require a new launcher release.
    pub(crate) fn load(external_path: Option<&Path>) -> Result<Self, KeyTableError> {
        let mut keys = parse_key_table(EMBEDDED_INITIAL_KEYS)?;
        let mut report = KeyLoadReport {
            external_path: external_path.map(Path::to_path_buf),
            external_versions: 0,
            warnings: Vec::new(),
        };
        let Some(path) = external_path else {
            return Ok(Self::finish(keys, report));
        };

        let external = match read_external(path) {
            Ok(external) => external,
            Err(reason) => {
                report.warnings.push(format!(
                    "应用旁密钥文件 {} {reason}；已回退内置密钥",
                    path.display()
                ));
                return Ok(Self::finish(keys, report));
            }
        };

        report.external_versions = external.len();
        keys.extend(external);
        Ok(Self::finish(keys, report))
    }

    /// Returns the merged key table.
    #[must_use]
    pub(crate) const fn keys(&self) -> &KeyMap {
        &self.keys
    }

    /// Returns how the table was assembled.
    #[must_use]
    pub(crate) const fn report(&self) -> &KeyLoadReport {
        &self.report
    }

    fn finish(keys: KeyMap, report: KeyLoadReport) -> Self {
        for warning in &report.warnings {
            log::warn!("{warning}");
        }
        Self { keys, report }
    }
}

/// Returns `<launcher dir>/keys/gi.json` next to the running executable.
#[must_use]
pub(crate) fn default_key_file_path() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|executable| executable.parent().map(Path::to_path_buf))
        .map(|directory| directory.join("keys").join("gi.json"))
}

/// A key table that cannot be used for decryption.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum KeyTableError {
    /// The table has no entries.
    Empty,
    /// The JSON document is not an object of version strings to base64 strings.
    InvalidJson(String),
    /// A version key is not a decimal `u16`.
    InvalidVersion {
        /// The offending JSON key.
        version: String,
    },
    /// A key is not valid standard base64.
    InvalidBase64 {
        /// The version whose key is malformed.
        version: u16,
        /// The decoder error.
        reason: String,
    },
    /// A decoded key is not 4096 bytes long.
    InvalidLength {
        /// The version whose key is malformed.
        version: u16,
        /// The decoded byte length.
        length: usize,
    },
    /// Two textual versions resolve to the same numeric version.
    DuplicateVersion {
        /// The version that appeared twice.
        version: u16,
    },
}

impl fmt::Display for KeyTableError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(formatter, "密钥表为空"),
            Self::InvalidJson(reason) => write!(formatter, "密钥表不是有效的 JSON：{reason}"),
            Self::InvalidVersion { version } => {
                write!(formatter, "密钥版本“{version}”不是 0..=65535 的整数")
            }
            Self::InvalidBase64 { version, reason } => {
                write!(formatter, "版本 {version} 的密钥不是有效 Base64：{reason}")
            }
            Self::InvalidLength { version, length } => write!(
                formatter,
                "版本 {version} 的密钥长度为 {length} 字节，应为 {DISPATCH_KEY_BYTES} 字节"
            ),
            Self::DuplicateVersion { version } => {
                write!(formatter, "版本 {version} 在密钥表中重复出现")
            }
        }
    }
}

impl std::error::Error for KeyTableError {}

struct RawKeyTable(BTreeMap<String, String>);

impl<'de> Deserialize<'de> for RawKeyTable {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct KeyTableVisitor;

        impl<'de> Visitor<'de> for KeyTableVisitor {
            type Value = RawKeyTable;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("以协议版本为键的登录密钥 JSON 对象")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut entries = BTreeMap::new();
                while let Some((key, value)) = map.next_entry::<String, String>()? {
                    if entries.insert(key.clone(), value).is_some() {
                        return Err(serde::de::Error::custom(format!("密钥版本 {key} 重复")));
                    }
                }
                Ok(RawKeyTable(entries))
            }
        }

        deserializer.deserialize_map(KeyTableVisitor)
    }
}

fn read_external(path: &Path) -> Result<KeyMap, String> {
    match fs::read_to_string(path) {
        Ok(text) => parse_key_table(&text).map_err(|error| error.to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err("文件不存在".to_owned()),
        Err(error) => Err(format!("无法读取：{error}")),
    }
}

fn parse_key_table(text: &str) -> Result<KeyMap, KeyTableError> {
    let RawKeyTable(raw) = serde_json::from_str(text)
        .map_err(|error| KeyTableError::InvalidJson(error.to_string()))?;
    if raw.is_empty() {
        return Err(KeyTableError::Empty);
    }

    let mut keys = KeyMap::with_capacity(raw.len());
    for (raw_version, encoded) in raw {
        let version = raw_version
            .parse::<u16>()
            .map_err(|_| KeyTableError::InvalidVersion {
                version: raw_version,
            })?;
        let bytes = BASE64_STANDARD
            .decode(encoded.as_bytes())
            .map_err(|error| KeyTableError::InvalidBase64 {
                version,
                reason: error.to_string(),
            })?;
        if bytes.len() != DISPATCH_KEY_BYTES {
            return Err(KeyTableError::InvalidLength {
                version,
                length: bytes.len(),
            });
        }
        if keys.insert(version, bytes).is_some() {
            return Err(KeyTableError::DuplicateVersion { version });
        }
    }
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn key(byte: u8) -> String {
        BASE64_STANDARD.encode(vec![byte; DISPATCH_KEY_BYTES])
    }

    fn unique_temp_path(stem: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        std::env::temp_dir().join(format!(
            "genshin-go-{stem}-{}-{nanos}.json",
            std::process::id()
        ))
    }

    fn temp_key_file(contents: &str) -> PathBuf {
        let path = unique_temp_path("keys");
        let Ok(()) = fs::write(&path, contents) else {
            panic!("无法写入临时密钥文件");
        };
        path
    }

    #[test]
    fn embedded_keys_are_present_and_well_formed() -> Result<(), KeyTableError> {
        let loaded = DispatchKeys::load(None)?;
        assert_ne!(loaded.keys().len(), 0);
        assert!(
            loaded
                .keys()
                .values()
                .all(|key| key.len() == DISPATCH_KEY_BYTES)
        );
        assert_eq!(loaded.report().warnings().len(), 0);
        Ok(())
    }

    #[test]
    fn external_file_overrides_same_version_and_keeps_others() -> Result<(), KeyTableError> {
        let embedded = parse_key_table(EMBEDDED_INITIAL_KEYS)?;
        let overridden = embedded
            .keys()
            .next()
            .copied()
            .ok_or(KeyTableError::Empty)?;
        let replacement = key(0x5a);
        let body = format!(r#"{{"{overridden}":"{replacement}","1":"{}"}}"#, key(0x33));
        let path = temp_key_file(&body);
        let loaded = DispatchKeys::load(Some(&path))?;
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.report().external_versions(), 2);
        assert_eq!(
            loaded.keys().get(&overridden).map(Vec::as_slice),
            Some([0x5a_u8; DISPATCH_KEY_BYTES].as_slice())
        );
        assert_eq!(
            loaded.keys().get(&1).map(Vec::as_slice),
            Some([0x33_u8; DISPATCH_KEY_BYTES].as_slice())
        );
        assert_eq!(loaded.report().warnings().len(), 0);
        Ok(())
    }

    #[test]
    fn missing_or_corrupt_external_file_falls_back_with_notice() -> Result<(), KeyTableError> {
        let missing = unique_temp_path("missing-keys");
        let loaded = DispatchKeys::load(Some(&missing))?;
        assert_ne!(loaded.report().warnings().len(), 0);
        assert!(loaded.report().warnings()[0].contains("文件不存在"));

        let path = temp_key_file("{not json");
        let loaded = DispatchKeys::load(Some(&path))?;
        let _ = fs::remove_file(&path);
        assert_ne!(loaded.report().warnings().len(), 0);
        assert!(loaded.report().warnings()[0].contains("回退内置密钥"));
        Ok(())
    }

    #[test]
    fn malformed_entries_report_readable_errors() {
        let cases = [
            (
                r#"{"70000":"AAAA"}"#,
                KeyTableError::InvalidVersion {
                    version: "70000".to_owned(),
                },
            ),
            (r"{}", KeyTableError::Empty),
            (
                r#"{"1":"not base64!"}"#,
                KeyTableError::InvalidBase64 {
                    version: 1,
                    reason: String::new(),
                },
            ),
            (
                r#"{"1":"AAAA"}"#,
                KeyTableError::InvalidLength {
                    version: 1,
                    length: 3,
                },
            ),
        ];
        for (body, expected) in cases {
            let Err(error) = parse_key_table(body) else {
                panic!("密钥表应被拒绝：{body}");
            };
            assert_eq!(
                std::mem::discriminant(&error),
                std::mem::discriminant(&expected),
                "{body}"
            );
            assert_ne!(error.to_string().len(), 0);
        }
    }

    #[test]
    fn duplicate_numeric_and_json_versions_are_rejected() {
        let body = format!(r#"{{"1":"{0}","01":"{0}"}}"#, key(0x22));
        let Err(error) = parse_key_table(&body) else {
            panic!("重复版本应被拒绝");
        };
        assert_eq!(error, KeyTableError::DuplicateVersion { version: 1 });

        let body = format!(r#"{{"1":"{0}","1":"{0}"}}"#, key(0x22));
        let Err(error) = parse_key_table(&body) else {
            panic!("重复 JSON 键应被拒绝");
        };
        assert!(matches!(error, KeyTableError::InvalidJson(reason) if reason.contains("重复")));
    }

    #[test]
    fn default_key_file_is_next_to_the_executable() {
        let Some(path) = default_key_file_path() else {
            panic!("应能定位启动器路径");
        };
        assert!(path.ends_with(Path::new("keys").join("gi.json")));
    }
}
