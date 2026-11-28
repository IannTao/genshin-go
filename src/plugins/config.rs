//! Typed view over one plugin's `config.ini` settings and in-place value writes.

use super::store::{IniSection, find_config_ini, parse_ini_sections};
use serde_json::{Map, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Every editable parameter declared by one plugin configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PluginSettings {
    config_path: PathBuf,
    pub(super) entries: Vec<SettingEntry>,
}

/// One non-`[General]` section of a plugin configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SettingEntry {
    pub(super) section: String,
    pub(super) name: String,
    pub(super) description: Option<String>,
    pub(super) kind: SettingKind,
    pub(super) value: String,
}

/// The control that best represents a setting's declared type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SettingKind {
    Bool,
    Integer,
    Number,
    Key,
    Enum(Vec<EnumOption>),
    Text,
}

/// One choice of an `enum` setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct EnumOption {
    pub(super) value: String,
    pub(super) label: String,
}

impl PluginSettings {
    /// Reads the plugin's configuration and its editable sections.
    pub(super) fn load(plugin_dir: &Path) -> Result<Self, String> {
        let config_path = find_config_ini(plugin_dir).ok_or_else(|| "未找到插件配置".to_owned())?;
        let bytes = fs::read(&config_path).map_err(|error| format!("读取插件配置失败：{error}"))?;
        let text = decode_ini_text(&bytes)?;
        Ok(Self {
            config_path,
            entries: parse_settings(&text),
        })
    }

    /// Writes one section's `Value` line, leaving every other byte-level
    /// property of the configuration untouched.
    pub(super) fn update_value(&self, section: &str, value: &str) -> Result<(), String> {
        if value.contains(['\r', '\n']) {
            return Err("参数值不能包含换行".into());
        }
        let bytes =
            fs::read(&self.config_path).map_err(|error| format!("读取插件配置失败：{error}"))?;
        let (text, encoding) = decode_ini(&bytes)?;
        let updated = replace_value(&text, section, value)?;
        if updated == text {
            return Ok(());
        }
        crate::native_environment::atomic_write(&self.config_path, &encode_ini(&updated, encoding))
    }
}

/// Reports the boolean form requested by the plugin configuration.
pub(super) fn bool_value(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

/// Reports the `config.ini` spelling of a boolean.
pub(super) fn bool_text(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

fn parse_settings(text: &str) -> Vec<SettingEntry> {
    parse_ini_sections(text)
        .into_iter()
        .filter(|section| !section.matches("General"))
        .map(|section| SettingEntry {
            section: section.name.clone(),
            name: section
                .get("Name")
                .filter(|name| !name.is_empty())
                .map_or_else(|| section.name.clone(), str::to_owned),
            description: section
                .get("Description")
                .filter(|description| !description.is_empty())
                .map(str::to_owned),
            kind: parse_kind(&section),
            value: section.get("Value").unwrap_or_default().to_owned(),
        })
        .collect()
}

fn parse_kind(section: &IniSection) -> SettingKind {
    match section
        .get("Type")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "bool" | "boolean" => SettingKind::Bool,
        "int" | "integer" => SettingKind::Integer,
        "number" | "float" | "double" | "decimal" => SettingKind::Number,
        "key" => SettingKind::Key,
        "enum" => enum_options(section).map_or(SettingKind::Text, SettingKind::Enum),
        _ => SettingKind::Text,
    }
}

fn enum_options(section: &IniSection) -> Option<Vec<EnumOption>> {
    if let Some(options) = section.get("Options").and_then(parse_options) {
        return Some(options);
    }
    section
        .get("OptionsSource")
        .is_some_and(|source| source.trim().eq_ignore_ascii_case("gamepad"))
        .then(gamepad_options)
}

fn parse_options(raw: &str) -> Option<Vec<EnumOption>> {
    let values: Vec<Value> = serde_json::from_str(raw).ok()?;
    if values.is_empty() {
        return None;
    }
    values
        .into_iter()
        .map(|item| {
            let object = item.as_object()?;
            let value = field(object, "Value")?;
            let label = field(object, "Label").unwrap_or_else(|| value.clone());
            Some(EnumOption { value, label })
        })
        .collect()
}

fn field(object: &Map<String, Value>, name: &str) -> Option<String> {
    object
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .and_then(|(_, value)| scalar(value))
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => (!text.trim().is_empty()).then(|| text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

fn gamepad_options() -> Vec<EnumOption> {
    [
        ("A", "A 键"),
        ("B", "B 键"),
        ("X", "X 键"),
        ("Y", "Y 键"),
        ("LB", "左肩键"),
        ("RB", "右肩键"),
        ("LT", "左扳机"),
        ("RT", "右扳机"),
        ("LS", "左摇杆按下"),
        ("RS", "右摇杆按下"),
        ("DPadUp", "方向键上"),
        ("DPadDown", "方向键下"),
        ("DPadLeft", "方向键左"),
        ("DPadRight", "方向键右"),
        ("Start", "开始键"),
        ("Back", "返回键"),
    ]
    .into_iter()
    .map(|(value, label)| EnumOption {
        value: value.to_owned(),
        label: label.to_owned(),
    })
    .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

fn decode_ini(bytes: &[u8]) -> Result<(String, TextEncoding), String> {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return std::str::from_utf8(rest)
            .map(|text| (text.to_owned(), TextEncoding::Utf8Bom))
            .map_err(|error| error.to_string());
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(rest, false).map(|text| (text, TextEncoding::Utf16Le));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(rest, true).map(|text| (text, TextEncoding::Utf16Be));
    }
    std::str::from_utf8(bytes)
        .map(|text| (text.to_owned(), TextEncoding::Utf8))
        .map_err(|error| error.to_string())
}

/// Decodes a plugin configuration while preserving its BOM and line endings.
pub(super) fn decode_ini_text(bytes: &[u8]) -> Result<String, String> {
    decode_ini(bytes).map(|(text, _)| text)
}

fn decode_utf16(bytes: &[u8], big_endian: bool) -> Result<String, String> {
    let (chunks, remainder) = bytes.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err("UTF-16 配置文件字节长度无效".into());
    }
    let units: Vec<u16> = chunks
        .iter()
        .map(|&pair| {
            if big_endian {
                u16::from_be_bytes(pair)
            } else {
                u16::from_le_bytes(pair)
            }
        })
        .collect();
    String::from_utf16(&units).map_err(|error| error.to_string())
}

fn encode_ini(text: &str, encoding: TextEncoding) -> Vec<u8> {
    let utf16 = |big_endian: bool, bom: &[u8]| {
        let mut bytes = bom.to_vec();
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&if big_endian {
                unit.to_be_bytes()
            } else {
                unit.to_le_bytes()
            });
        }
        bytes
    };
    match encoding {
        TextEncoding::Utf8 => text.as_bytes().to_vec(),
        TextEncoding::Utf8Bom => {
            let mut bytes = vec![0xEF, 0xBB, 0xBF];
            bytes.extend_from_slice(text.as_bytes());
            bytes
        }
        TextEncoding::Utf16Le => utf16(false, &[0xFF, 0xFE]),
        TextEncoding::Utf16Be => utf16(true, &[0xFE, 0xFF]),
    }
}

fn replace_value(text: &str, target: &str, new_value: &str) -> Result<String, String> {
    let mut current: Option<&str> = None;
    let mut offset = 0;
    for segment in text.split_inclusive('\n') {
        let (content, line_break) = split_line(segment);
        let line = content.trim();
        if line.starts_with('[') && line.ends_with(']') {
            current = Some(line[1..line.len() - 1].trim());
        } else if current.is_some_and(|name| name.eq_ignore_ascii_case(target))
            && !line.is_empty()
            && !line.starts_with(';')
            && !line.starts_with('#')
            && let Some((key, _)) = content.split_once('=')
            && key.trim().eq_ignore_ascii_case("Value")
        {
            let mut updated = String::with_capacity(text.len() + new_value.len());
            updated.push_str(&text[..offset]);
            updated.push_str(&replace_line_value(content, new_value));
            updated.push_str(line_break);
            updated.push_str(&text[offset + segment.len()..]);
            return Ok(updated);
        }
        offset += segment.len();
    }
    Err(format!("未找到配置节「{target}」的参数值"))
}

fn split_line(segment: &str) -> (&str, &str) {
    let mut end = segment.len();
    if segment[..end].ends_with('\n') {
        end -= 1;
        if segment[..end].ends_with('\r') {
            end -= 1;
        }
    }
    segment.split_at(end)
}

fn replace_line_value(content: &str, new_value: &str) -> String {
    let Some(equals) = content.find('=') else {
        return content.to_owned();
    };
    let after = &content[equals + 1..];
    let value_start = after.len() - after.trim_start().len();
    let value_end = after.trim_end().len();
    let prefix = &content[..=equals];
    if value_start >= value_end {
        return format!("{prefix}{after}{new_value}");
    }
    format!(
        "{prefix}{}{new_value}{}",
        &after[..value_start],
        &after[value_end..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_workspace(name: &str) -> Result<PathBuf, String> {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "genshin-go-plugin-config-{}-{}-{id}",
            std::process::id(),
            name
        ));
        fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        Ok(dir)
    }

    fn decode_utf16_bytes(bytes: &[u8], big_endian: bool) -> Result<String, String> {
        let bom: &[u8] = if big_endian {
            &[0xFE, 0xFF]
        } else {
            &[0xFF, 0xFE]
        };
        let rest = bytes
            .strip_prefix(bom)
            .ok_or_else(|| "缺少 UTF-16 BOM".to_owned())?;
        decode_utf16(rest, big_endian)
    }

    const TYPED_CONFIG: &str = concat!(
        "; 顶部注释\r\n",
        "[general]\r\n",
        "name=AlphaTool\r\n",
        "[fps]\r\n",
        "Name=帧率上限\r\n",
        "Description=解锁后的最高帧率\r\n",
        "Type=INT\r\n",
        "Value=60\r\n",
        "[boost]\r\n",
        "name=性能模式\r\n",
        "type=boolean\r\n",
        "value=yes\r\n",
        "[rate]\r\n",
        "Name=渲染倍率\r\n",
        "Type=decimal\r\n",
        "Value=1.5\r\n",
        "[hotkey]\r\n",
        "Name=快捷按键\r\n",
        "Type=key\r\n",
        "Value=F8\r\n",
        "[mode]\r\n",
        "Name=运行模式\r\n",
        "Type=enum\r\n",
        "Options=[{\"Value\":\"fast\",\"Label\":\"极速\"},{\"value\":\"stable\",\"label\":\"稳定\"}]\r\n",
        "Value=fast\r\n",
        "[pad]\r\n",
        "Name=手柄按键\r\n",
        "Type=enum\r\n",
        "OptionsSource=GAMEPAD\r\n",
        "Value=A\r\n",
        "[note]\r\n",
        "Name=备注\r\n",
        "Type=string\r\n",
        "Value=默认文本\r\n",
        "[broken]\r\n",
        "Name=损坏选项\r\n",
        "Type=enum\r\n",
        "Options=[not-json]\r\n",
        "Value=x\r\n",
        "[unknown]\r\n",
        "Name=未知类型\r\n",
        "Type=custom\r\n",
        "Value=abc\r\n",
    );

    #[test]
    fn reads_typed_sections_case_insensitively_and_ignores_general() -> Result<(), String> {
        let root = temp_workspace("read")?;
        fs::write(root.join("Config.ini"), TYPED_CONFIG.as_bytes())
            .map_err(|error| error.to_string())?;

        let settings = PluginSettings::load(&root)?;
        let sections: Vec<&str> = settings
            .entries
            .iter()
            .map(|entry| entry.section.as_str())
            .collect();
        assert_eq!(
            sections,
            vec![
                "fps", "boost", "rate", "hotkey", "mode", "pad", "note", "broken", "unknown"
            ]
        );

        let fps = &settings.entries[0];
        assert_eq!(fps.name, "帧率上限");
        assert_eq!(fps.description.as_deref(), Some("解锁后的最高帧率"));
        assert_eq!(fps.kind, SettingKind::Integer);
        assert_eq!(fps.value, "60");

        let boost = &settings.entries[1];
        assert_eq!(boost.name, "性能模式");
        assert_eq!(boost.kind, SettingKind::Bool);
        assert!(bool_value(&boost.value));

        assert_eq!(settings.entries[2].kind, SettingKind::Number);
        assert_eq!(settings.entries[3].kind, SettingKind::Key);
        assert_eq!(
            settings.entries[4].kind,
            SettingKind::Enum(vec![
                EnumOption {
                    value: "fast".into(),
                    label: "极速".into(),
                },
                EnumOption {
                    value: "stable".into(),
                    label: "稳定".into(),
                },
            ])
        );
        let pad = &settings.entries[5];
        let SettingKind::Enum(pad_options) = &pad.kind else {
            return Err(format!("expected gamepad enum, got {:?}", pad.kind));
        };
        assert_eq!(
            pad_options.first().map(|option| option.label.as_str()),
            Some("A 键")
        );
        assert_eq!(settings.entries[6].kind, SettingKind::Text);
        assert_eq!(settings.entries[7].kind, SettingKind::Text);
        assert_eq!(settings.entries[8].kind, SettingKind::Text);

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn saves_only_the_target_value_and_keeps_utf8_bom_comments_and_crlf() -> Result<(), String> {
        let root = temp_workspace("utf8")?;
        let path = root.join("config.ini");
        let original = TYPED_CONFIG.replace("[fps]", "[General]\r\nVersion=2.0\r\n[fps]");
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(original.as_bytes());
        fs::write(&path, &bytes).map_err(|error| error.to_string())?;

        let settings = PluginSettings::load(&root)?;
        settings.update_value("FPS", "144")?;

        let written = fs::read(&path).map_err(|error| error.to_string())?;
        assert!(written.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = decode_ini_text(&written)?;
        let expected = original.replace(
            "[fps]\r\nName=帧率上限\r\nDescription=解锁后的最高帧率\r\nType=INT\r\nValue=60",
            "[fps]\r\nName=帧率上限\r\nDescription=解锁后的最高帧率\r\nType=INT\r\nValue=144",
        );
        assert_eq!(text, expected);
        assert!(text.contains("; 顶部注释\r\n"));
        assert!(text.contains("[note]\r\nName=备注\r\nType=string\r\nValue=默认文本\r\n"));
        assert!(!text.contains('\u{feff}'));

        settings.update_value("boost", "0")?;
        let text = decode_ini_text(&fs::read(&path).map_err(|error| error.to_string())?)?;
        assert!(text.contains("[boost]\r\nname=性能模式\r\ntype=boolean\r\nvalue=0\r\n"));

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn saves_utf16_le_and_be_without_changing_their_encoding() -> Result<(), String> {
        for (name, big_endian) in [("le", false), ("be", true)] {
            let root = temp_workspace(name)?;
            let mut bytes = if big_endian {
                vec![0xFE, 0xFF]
            } else {
                vec![0xFF, 0xFE]
            };
            for unit in TYPED_CONFIG.encode_utf16() {
                bytes.extend_from_slice(&if big_endian {
                    unit.to_be_bytes()
                } else {
                    unit.to_le_bytes()
                });
            }
            fs::write(root.join("config.ini"), &bytes).map_err(|error| error.to_string())?;

            let settings = PluginSettings::load(&root)?;
            settings.update_value("mode", "stable")?;

            let written = fs::read(root.join("config.ini")).map_err(|error| error.to_string())?;
            let text = decode_utf16_bytes(&written, big_endian)?;
            assert!(text.contains("[mode]\r\nName=运行模式\r\nType=enum\r\n"));
            assert!(text.contains("Value=stable\r\n"));
            assert!(text.contains("; 顶部注释\r\n"));
            assert!(text.contains("Value=默认文本\r\n"));
            assert!(!written.starts_with(&[0xEF, 0xBB, 0xBF]));
            let _ = fs::remove_dir_all(&root);
        }
        Ok(())
    }

    #[test]
    fn keeps_spacing_around_equals_and_ignores_lookalike_keys() -> Result<(), String> {
        let root = temp_workspace("spacing")?;
        let text = "[General]\r\nValue=do-not-touch\r\n[settings]\r\n  Value  =   old  \r\nValueExtra=other\r\n";
        fs::write(root.join("config.ini"), text.as_bytes()).map_err(|error| error.to_string())?;

        let settings = PluginSettings::load(&root)?;
        settings.update_value("SETTINGS", "new")?;
        let written =
            fs::read_to_string(root.join("config.ini")).map_err(|error| error.to_string())?;
        assert_eq!(
            written,
            "[General]\r\nValue=do-not-touch\r\n[settings]\r\n  Value  =   new  \r\nValueExtra=other\r\n"
        );

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn rejects_unknown_sections_and_multiline_values() -> Result<(), String> {
        let root = temp_workspace("errors")?;
        fs::write(root.join("config.ini"), b"[settings]\r\nValue=1\r\n")
            .map_err(|error| error.to_string())?;
        let settings = PluginSettings::load(&root)?;

        let Err(error) = settings.update_value("missing", "2") else {
            return Err("unknown section must be rejected".into());
        };
        assert!(error.contains("未找到配置节"));

        let Err(error) = settings.update_value("settings", "1\r\n2") else {
            return Err("multiline value must be rejected".into());
        };
        assert!(error.contains("不能包含换行"));

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn recognizes_bool_spellings_and_writes_canonical_values() {
        for raw in ["1", "true", "TRUE", "yes", "On"] {
            assert!(bool_value(raw), "{raw}");
        }
        for raw in ["0", "false", "no", "off", ""] {
            assert!(!bool_value(raw), "{raw}");
        }
        assert_eq!(bool_text(true), "1");
        assert_eq!(bool_text(false), "0");
    }
}
