use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
};

const STATE_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct PluginState {
    version: u32,
    pub(super) injection_enabled: bool,
    #[serde(default)]
    plugins: BTreeMap<String, bool>,
}

impl Default for PluginState {
    fn default() -> Self {
        Self {
            version: STATE_VERSION,
            injection_enabled: false,
            plugins: BTreeMap::new(),
        }
    }
}

impl PluginState {
    pub(super) fn load(state_path: &Path) -> Result<Self, String> {
        let bytes = match fs::read(state_path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(format!("读取插件状态失败：{error}")),
        };
        let state: Self =
            serde_json::from_slice(&bytes).map_err(|error| format!("插件状态文件损坏：{error}"))?;
        if state.version != STATE_VERSION {
            return Err(format!("不支持的插件状态版本：{}", state.version));
        }
        Ok(state)
    }

    pub(super) fn save(&self, state_path: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|error| format!("序列化插件状态失败：{error}"))?;
        crate::native_environment::atomic_write(state_path, &bytes)
    }

    fn find_plugin_key(&self, dir_name: &str) -> Option<String> {
        if self.plugins.contains_key(dir_name) {
            return Some(dir_name.to_owned());
        }
        self.plugins
            .keys()
            .find(|key| key.eq_ignore_ascii_case(dir_name))
            .cloned()
    }

    pub(super) fn is_plugin_enabled(&self, dir_name: &str) -> bool {
        self.plugins
            .get(dir_name)
            .or_else(|| {
                self.plugins
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(dir_name))
                    .map(|(_, enabled)| enabled)
            })
            .copied()
            .unwrap_or(true)
    }

    pub(super) fn set_plugin_enabled(&mut self, dir_name: &str, enabled: bool) {
        let key = self
            .find_plugin_key(dir_name)
            .unwrap_or_else(|| dir_name.to_owned());
        self.plugins.insert(key, enabled);
    }

    fn remove_plugin(&mut self, dir_name: &str) {
        self.plugins
            .retain(|key, _| !key.eq_ignore_ascii_case(dir_name));
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PluginMeta {
    pub(super) dir_name: String,
    pub(super) name: String,
    pub(super) version: Option<String>,
    pub(super) developer: Option<String>,
    pub(super) description: Option<String>,
}

#[derive(Default)]
struct GeneralSection {
    name: Option<String>,
    version: Option<String>,
    developer: Option<String>,
    description: Option<String>,
    file: Option<String>,
}

pub(super) fn ensure_plugins_root(plugins_root: &Path) -> Result<(), String> {
    fs::create_dir_all(plugins_root).map_err(|error| format!("创建插件目录失败：{error}"))
}

pub(super) fn discover_plugins(plugins_root: &Path) -> Result<Vec<PluginMeta>, String> {
    match fs::metadata(plugins_root) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err("插件目录路径不是文件夹".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("读取插件目录失败：{error}")),
    }

    let entries =
        fs::read_dir(plugins_root).map_err(|error| format!("扫描插件目录失败：{error}"))?;
    let mut plugins = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(dir_name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if dir_name.starts_with('.') {
            continue;
        }
        if let Some(meta) = inspect_plugin_dir(&path, dir_name) {
            plugins.push(meta);
        }
    }
    plugins.sort_by(|left, right| {
        left.dir_name
            .to_ascii_lowercase()
            .cmp(&right.dir_name.to_ascii_lowercase())
            .then_with(|| left.dir_name.cmp(&right.dir_name))
    });
    Ok(plugins)
}

pub(super) fn delete_plugin(
    plugins_root: &Path,
    state_path: &Path,
    state: &mut PluginState,
    dir_name: &str,
) -> Result<(), String> {
    validate_dir_name(dir_name)?;
    let plugin_dir = plugins_root.join(dir_name);
    if plugin_dir.exists() {
        fs::remove_dir_all(&plugin_dir).map_err(|error| format!("删除插件目录失败：{error}"))?;
    }
    state.remove_plugin(dir_name);
    state.save(state_path)
}

fn validate_dir_name(dir_name: &str) -> Result<(), String> {
    let mut components = Path::new(dir_name).components();
    let valid = !dir_name.is_empty()
        && !dir_name.contains('/')
        && !dir_name.contains('\\')
        && !dir_name.contains(':')
        && matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none();
    if !valid {
        return Err(format!("插件目录名称不合法：{dir_name}"));
    }
    Ok(())
}

fn inspect_plugin_dir(plugin_dir: &Path, dir_name: String) -> Option<PluginMeta> {
    let config_path = find_config_ini(plugin_dir)?;
    let bytes = fs::read(&config_path).ok()?;
    let contents = decode_ini_text(&bytes).ok()?;
    let general = parse_general_section(&contents);
    resolve_entry_dll(plugin_dir, general.file.as_deref())?;
    Some(PluginMeta {
        name: general.name.unwrap_or_else(|| dir_name.clone()),
        dir_name,
        version: general.version,
        developer: general.developer,
        description: general.description,
    })
}

fn find_config_ini(plugin_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(plugin_dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.eq_ignore_ascii_case("config.ini"))
        {
            return Some(path);
        }
    }
    None
}

fn decode_ini_text(bytes: &[u8]) -> Result<String, String> {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return std::str::from_utf8(rest)
            .map(str::to_owned)
            .map_err(|error| error.to_string());
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(rest, false);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(rest, true);
    }
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|error| error.to_string())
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

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn parse_general_section(contents: &str) -> GeneralSection {
    let mut general = GeneralSection::default();
    let mut current_section = "";
    for line in contents
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
    {
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            current_section = line[1..line.len() - 1].trim();
            continue;
        }
        if current_section.eq_ignore_ascii_case("General")
            && let Some((raw_key, raw_value)) = line.split_once('=')
        {
            let key = raw_key.trim();
            let value = non_empty(raw_value);
            if key.eq_ignore_ascii_case("Name") {
                general.name = value;
            } else if key.eq_ignore_ascii_case("Version") {
                general.version = value;
            } else if key.eq_ignore_ascii_case("Developer") {
                general.developer = value;
            } else if key.eq_ignore_ascii_case("Description") {
                general.description = value;
            } else if key.eq_ignore_ascii_case("File") {
                general.file = value;
            }
        }
    }
    general
}

fn resolve_entry_dll(plugin_dir: &Path, configured_file: Option<&str>) -> Option<PathBuf> {
    if let Some(spec) = configured_file {
        let relative = safe_relative_dll_path(spec)?;
        let candidate = plugin_dir.join(relative);
        return candidate.is_file().then_some(candidate);
    }
    find_unique_dll(plugin_dir)
}

fn safe_relative_dll_path(spec: &str) -> Option<PathBuf> {
    let trimmed = spec.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || trimmed.ends_with('/')
        || trimmed.ends_with('\\')
        || trimmed.contains(':')
    {
        return None;
    }
    let mut relative = PathBuf::new();
    for segment in trimmed.split(['/', '\\']) {
        if segment.is_empty() || segment == ".." {
            return None;
        }
        if segment == "." {
            continue;
        }
        relative.push(segment);
    }
    if relative.as_os_str().is_empty() || !has_dll_extension(&relative) {
        return None;
    }
    Some(relative)
}

fn has_dll_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
}

fn find_unique_dll(plugin_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(plugin_dir).ok()?;
    let mut dlls = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && has_dll_extension(&path) {
            dlls.push(path);
        }
    }
    if dlls.len() == 1 {
        dlls.into_iter().next()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_workspace(name: &str) -> Result<PathBuf, String> {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "genshin-go-plugin-test-{}-{}-{id}",
            std::process::id(),
            name
        ));
        fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        Ok(dir)
    }

    fn utf16_bom(text: &str, big_endian: bool) -> Vec<u8> {
        let mut out = if big_endian {
            vec![0xFE, 0xFF]
        } else {
            vec![0xFF, 0xFE]
        };
        for unit in text.encode_utf16() {
            let bytes = if big_endian {
                unit.to_be_bytes()
            } else {
                unit.to_le_bytes()
            };
            out.extend_from_slice(&bytes);
        }
        out
    }

    #[test]
    fn state_defaults_off_persists_across_reloads_and_defaults_new_plugins_on() -> Result<(), String>
    {
        let root = temp_workspace("state")?;
        let state_path = root.join("plugins-state.json");

        let initial = PluginState::load(&state_path)?;
        assert!(!initial.injection_enabled);
        assert!(initial.is_plugin_enabled("alpha"));

        let mut updated = initial;
        updated.injection_enabled = true;
        updated.set_plugin_enabled("alpha", false);
        updated.set_plugin_enabled("beta", true);
        updated.save(&state_path)?;

        let reloaded = PluginState::load(&state_path)?;
        assert!(reloaded.injection_enabled);
        assert!(!reloaded.is_plugin_enabled("alpha"));
        assert!(!reloaded.is_plugin_enabled("ALPHA"));
        assert!(reloaded.is_plugin_enabled("beta"));
        assert!(reloaded.is_plugin_enabled("gamma"));

        fs::write(&state_path, b"{broken").map_err(|e| e.to_string())?;
        assert!(PluginState::load(&state_path).is_err());

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn discovers_compliant_plugins_resolves_entry_dll_and_rejects_invalid_dirs()
    -> Result<(), String> {
        let root = temp_workspace("discover")?;
        let plugins_root = root.join("Plugins");

        assert_eq!(discover_plugins(&plugins_root)?, Vec::new());
        ensure_plugins_root(&plugins_root)?;
        assert!(plugins_root.is_dir());

        let zed = plugins_root.join("ZedPlugin");
        fs::create_dir_all(&zed).map_err(|e| e.to_string())?;
        let mut zed_ini = vec![0xEF, 0xBB, 0xBF];
        zed_ini.extend_from_slice(
            b"; header\r\n[general]\r\nname = \xE4\xB8\xBB\xE7\x95\x8C\xE9\x9D\xA2UI\xE8\x87\xAA\xE5\xAE\x9A\xE4\xB9\x89\r\nversion=v1.2.0\r\ndeveloper=\xE9\xA3\x8E\xE9\x97\xB4\xE5\x8D\x83\xE9\x9B\xAA\r\ndescription=\xE9\x9A\x90\xE8\x97\x8F\xE7\x95\x8C\xE9\x9D\xA2\xE5\x85\x83\xE7\xB4\xA0\r\nfile=Entry.DLL\r\n",
        );
        fs::write(zed.join("Config.ini"), zed_ini).map_err(|e| e.to_string())?;
        fs::write(zed.join("Entry.DLL"), b"entry-bytes").map_err(|e| e.to_string())?;
        fs::write(zed.join("helper.dll"), b"helper-bytes").map_err(|e| e.to_string())?;

        let alpha = plugins_root.join("alpha_plugin");
        fs::create_dir_all(&alpha).map_err(|e| e.to_string())?;
        let alpha_ini =
            "# comment\n[General]\nVersion = 2.0\nDeveloper = Dev\nDescription = Fallback name\n";
        fs::write(alpha.join("config.ini"), utf16_bom(alpha_ini, false))
            .map_err(|e| e.to_string())?;
        fs::write(alpha.join("only.dll"), b"alpha-bytes").map_err(|e| e.to_string())?;

        let sub_entry = plugins_root.join("beta_sub");
        fs::create_dir_all(sub_entry.join("bin")).map_err(|e| e.to_string())?;
        let beta_ini = "[General]\r\nName = Beta\r\nFile = bin\\main.dll\r\n";
        fs::write(sub_entry.join("config.ini"), utf16_bom(beta_ini, true))
            .map_err(|e| e.to_string())?;
        fs::write(sub_entry.join("bin").join("main.dll"), b"beta-bytes")
            .map_err(|e| e.to_string())?;

        let no_dll = plugins_root.join("missing_dll");
        fs::create_dir_all(&no_dll).map_err(|e| e.to_string())?;
        fs::write(no_dll.join("config.ini"), b"[General]\nName=NoDll\n")
            .map_err(|e| e.to_string())?;

        let no_ini = plugins_root.join("missing_ini");
        fs::create_dir_all(&no_ini).map_err(|e| e.to_string())?;
        fs::write(no_ini.join("only.dll"), b"orphan").map_err(|e| e.to_string())?;

        let ambiguous = plugins_root.join("multi_dll_no_file");
        fs::create_dir_all(&ambiguous).map_err(|e| e.to_string())?;
        fs::write(ambiguous.join("config.ini"), b"[General]\nName=Multi\n")
            .map_err(|e| e.to_string())?;
        fs::write(ambiguous.join("a.dll"), b"a").map_err(|e| e.to_string())?;
        fs::write(ambiguous.join("b.dll"), b"b").map_err(|e| e.to_string())?;

        let traversal = plugins_root.join("bad_traversal");
        fs::create_dir_all(&traversal).map_err(|e| e.to_string())?;
        fs::write(
            traversal.join("config.ini"),
            b"[General]\nName=Traversal\nFile=../alpha_plugin/only.dll\n",
        )
        .map_err(|e| e.to_string())?;
        fs::write(traversal.join("fallback.dll"), b"x").map_err(|e| e.to_string())?;

        let hidden = plugins_root.join(".staging");
        fs::create_dir_all(&hidden).map_err(|e| e.to_string())?;
        fs::write(hidden.join("config.ini"), b"[General]\nName=Hidden\n")
            .map_err(|e| e.to_string())?;
        fs::write(hidden.join("hidden.dll"), b"h").map_err(|e| e.to_string())?;

        let discovered = discover_plugins(&plugins_root)?;
        let dirs: Vec<&str> = discovered
            .iter()
            .map(|plugin| plugin.dir_name.as_str())
            .collect();
        assert_eq!(dirs, vec!["alpha_plugin", "beta_sub", "ZedPlugin"]);

        assert_eq!(discovered[0].name, "alpha_plugin");
        assert_eq!(discovered[0].version.as_deref(), Some("2.0"));
        assert_eq!(discovered[0].developer.as_deref(), Some("Dev"));
        assert_eq!(discovered[0].description.as_deref(), Some("Fallback name"));

        assert_eq!(discovered[1].name, "Beta");
        assert_eq!(
            resolve_entry_dll(&sub_entry, Some(r"bin\main.dll")),
            Some(sub_entry.join("bin").join("main.dll"))
        );

        assert_eq!(discovered[2].name, "主界面UI自定义");
        assert_eq!(discovered[2].version.as_deref(), Some("v1.2.0"));
        assert_eq!(discovered[2].developer.as_deref(), Some("风间千雪"));
        assert_eq!(discovered[2].description.as_deref(), Some("隐藏界面元素"));
        assert_eq!(
            resolve_entry_dll(&zed, Some("Entry.DLL")),
            Some(zed.join("Entry.DLL"))
        );
        assert_eq!(resolve_entry_dll(&traversal, Some(r"C:\evil.dll")), None);
        assert_eq!(
            resolve_entry_dll(&traversal, Some("../alpha_plugin/only.dll")),
            None
        );

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn toggle_preserves_dll_bytes_and_delete_clears_dir_and_state() -> Result<(), String> {
        let root = temp_workspace("delete")?;
        let plugins_root = root.join("Plugins");
        let state_path = root.join("plugins-state.json");
        let plugin_dir = plugins_root.join("fps_plugin");
        fs::create_dir_all(&plugin_dir).map_err(|e| e.to_string())?;
        let dll_path = plugin_dir.join("fps.dll");
        fs::write(&dll_path, b"dll-binary-v1").map_err(|e| e.to_string())?;
        fs::write(plugin_dir.join("config.ini"), b"[General]\nName=FPS\n")
            .map_err(|e| e.to_string())?;

        let mut state = PluginState::load(&state_path)?;
        state.injection_enabled = true;
        state.set_plugin_enabled("fps_plugin", false);
        state.save(&state_path)?;

        assert_eq!(
            fs::read(&dll_path).map_err(|e| e.to_string())?,
            b"dll-binary-v1"
        );
        assert!(dll_path.is_file());

        delete_plugin(&plugins_root, &state_path, &mut state, "fps_plugin")?;
        assert!(!plugin_dir.exists());
        let reloaded = PluginState::load(&state_path)?;
        assert!(reloaded.injection_enabled);
        assert!(reloaded.is_plugin_enabled("fps_plugin"));

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
