use super::config::decode_ini_text;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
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
        crate::local_db::atomic_write(state_path, &bytes)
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
    pub(super) entry_dll: PathBuf,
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

#[cfg(test)]
pub(super) fn resolve_enabled_plugin_dlls(
    plugins_root: &Path,
    state_path: &Path,
) -> Result<Vec<PathBuf>, String> {
    let state = PluginState::load(state_path)?;
    if !state.injection_enabled {
        return Ok(Vec::new());
    }
    Ok(discover_plugins(plugins_root)?
        .into_iter()
        .filter(|meta| state.is_plugin_enabled(&meta.dir_name))
        .map(|meta| meta.entry_dll)
        .collect())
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

/// Reports the plugin directory produced by one archive installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct InstalledPlugin {
    /// Name of the installed directory under the plugins root.
    pub(super) dir_name: String,
    /// Display name declared by the installed plugin configuration.
    pub(super) name: String,
    /// Indicates whether an existing plugin directory was replaced.
    pub(super) updated: bool,
}

const MAX_ARCHIVE_ENTRIES: usize = 4096;
const MAX_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;

fn unique_suffix() -> u128 {
    static INSTALL_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let sequence = INSTALL_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    nanos.wrapping_add(u128::from(sequence))
}

/// Extracts, validates, and installs one plugin archive under the plugins root.
///
/// The archive is unpacked inside a temporary staging directory that is always
/// removed afterwards, so failed installs never pollute the plugin list. An
/// update of an existing plugin directory replaces its program files while
/// merging `config.ini`: non-`General` sections keep the user's stored values,
/// new sections keep the incoming defaults, and removed sections disappear.
pub(super) fn install_plugin_archive(
    plugins_root: &Path,
    archive: &Path,
    name_hint: Option<&str>,
) -> Result<InstalledPlugin, String> {
    ensure_plugins_root(plugins_root)?;
    let staging = plugins_root.join(format!(
        ".install-{}-{}",
        std::process::id(),
        unique_suffix()
    ));
    let result = install_from_staging(plugins_root, &staging, archive, name_hint);
    let _ = fs::remove_dir_all(&staging);
    result
}

fn install_from_staging(
    plugins_root: &Path,
    staging: &Path,
    archive: &Path,
    name_hint: Option<&str>,
) -> Result<InstalledPlugin, String> {
    let extracted = staging.join("extracted");
    extract_archive(archive, &extracted)?;
    let (source_dir, dir_name) = normalize_structure(&extracted, name_hint)?;
    let Some(meta) = inspect_plugin_dir(&source_dir, dir_name.clone()) else {
        return Err("压缩包缺少入口 .dll 或 config.ini，无法安装".into());
    };
    let target = plugins_root.join(&dir_name);
    if target.exists() && !target.is_dir() {
        return Err(format!("插件目录被同名文件占用：{dir_name}"));
    }
    let updated = target.is_dir();
    let payload = staging.join("payload");
    copy_dir(&source_dir, &payload)?;
    if updated {
        merge_config_into_payload(&target, &payload)?;
    }
    if inspect_plugin_dir(&payload, dir_name.clone()).is_none() {
        return Err("安装包校验未通过：合并配置后无法定位入口 .dll".into());
    }
    if updated {
        let backup = plugins_root.join(format!(
            ".replaced-{}-{}",
            std::process::id(),
            unique_suffix()
        ));
        fs::rename(&target, &backup).map_err(|error| format!("备份旧插件目录失败：{error}"))?;
        if let Err(error) = fs::rename(&payload, &target) {
            let _ = fs::rename(&backup, &target);
            return Err(format!("更新插件目录失败：{error}"));
        }
        let _ = fs::remove_dir_all(&backup);
    } else if let Err(error) = fs::rename(&payload, &target) {
        return Err(format!("写入插件目录失败：{error}"));
    }
    Ok(InstalledPlugin {
        dir_name,
        name: meta.name,
        updated,
    })
}

fn extract_archive(archive: &Path, destination: &Path) -> Result<(), String> {
    let file = fs::File::open(archive).map_err(|error| format!("读取压缩包失败：{error}"))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|error| format!("压缩包已损坏或格式不受支持：{error}"))?;
    let entries = zip.len();
    if entries == 0 {
        return Err("压缩包不包含任何文件".into());
    }
    if entries > MAX_ARCHIVE_ENTRIES {
        return Err("压缩包条目过多，已拒绝安装".into());
    }
    fs::create_dir_all(destination).map_err(|error| format!("创建临时目录失败：{error}"))?;
    let mut written: u64 = 0;
    for index in 0..entries {
        let entry = zip
            .by_index(index)
            .map_err(|error| format!("读取压缩包条目失败：{error}"))?;
        if entry.is_symlink() {
            return Err("压缩包包含链接条目，已拒绝安装".into());
        }
        let name = entry
            .name()
            .map_err(|error| format!("读取压缩包条目失败：{error}"))?
            .into_owned();
        let relative = safe_entry_path(&name)?;
        let target_path = destination.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&target_path).map_err(|error| format!("解压目录失败：{error}"))?;
            continue;
        }
        let Some(parent) = target_path.parent() else {
            continue;
        };
        fs::create_dir_all(parent).map_err(|error| format!("解压目录失败：{error}"))?;
        let claimed = entry.size();
        written = written.saturating_add(claimed);
        if written > MAX_ARCHIVE_BYTES {
            return Err("压缩包解压体积超出限制，已拒绝安装".into());
        }
        let remaining = MAX_ARCHIVE_BYTES - (written - claimed);
        let mut output =
            fs::File::create(&target_path).map_err(|error| format!("解压文件失败：{error}"))?;
        let copied = io::copy(&mut entry.take(remaining), &mut output)
            .map_err(|error| format!("解压文件失败：{error}"))?;
        if copied != claimed {
            return Err("压缩包条目大小异常，已拒绝安装".into());
        }
    }
    Ok(())
}

fn safe_entry_path(name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || name.starts_with('/') || name.starts_with('\\') || name.contains(':') {
        return Err(format!("压缩包含不安全路径：{name}"));
    }
    let mut relative = PathBuf::new();
    for segment in name.trim_end_matches(['/', '\\']).split(['/', '\\']) {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(format!("压缩包含不安全路径：{name}"));
        }
        relative.push(segment);
    }
    if relative.as_os_str().is_empty() {
        return Err(format!("压缩包含不安全路径：{name}"));
    }
    Ok(relative)
}

fn normalize_structure(
    extracted: &Path,
    name_hint: Option<&str>,
) -> Result<(PathBuf, String), String> {
    let entries = fs::read_dir(extracted).map_err(|error| format!("读取解压结果失败：{error}"))?;
    let mut top_level: Vec<(String, bool)> = Vec::new();
    for entry in entries.flatten() {
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if let Some(name) = entry.file_name().to_str() {
            top_level.push((name.to_owned(), is_dir));
        }
    }
    let meaningful: Vec<&(String, bool)> = top_level
        .iter()
        .filter(|(name, _)| !name.starts_with('.') && name != "__MACOSX")
        .collect();
    if let [(wrapper, true)] = meaningful.as_slice() {
        let wrapper = wrapper.clone();
        validate_dir_name(&wrapper)?;
        return Ok((extracted.join(&wrapper), wrapper));
    }
    let hint =
        name_hint.ok_or("无法从该来源确定插件目录名称，请使用以 .zip 结尾的直链或压缩包文件名")?;
    validate_dir_name(hint)?;
    Ok((extracted.to_path_buf(), hint.to_owned()))
}

fn copy_dir(source: &Path, destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination).map_err(|error| format!("创建暂存目录失败：{error}"))?;
    let entries = fs::read_dir(source).map_err(|error| format!("读取解压文件失败：{error}"))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let target = destination.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &target)?;
        } else {
            fs::copy(&path, &target).map_err(|error| format!("复制插件文件失败：{error}"))?;
        }
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct IniSection {
    pub(super) name: String,
    entries: Vec<(String, String)>,
}

impl IniSection {
    pub(super) fn matches(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    pub(super) fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.as_str())
    }

    fn set(&mut self, key: &str, value: String) {
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
        {
            existing.1 = value;
        } else {
            self.entries.push((key.to_owned(), value));
        }
    }
}

pub(super) fn parse_ini_sections(contents: &str) -> Vec<IniSection> {
    let mut sections: Vec<IniSection> = Vec::new();
    for line in contents
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
    {
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let name = line[1..line.len() - 1].trim().to_owned();
            if !name.is_empty() && !sections.iter().any(|section| section.matches(&name)) {
                sections.push(IniSection {
                    name,
                    entries: Vec::new(),
                });
            }
            continue;
        }
        let Some(section) = sections.last_mut() else {
            continue;
        };
        if let Some((raw_key, raw_value)) = line.split_once('=') {
            let key = raw_key.trim().to_owned();
            if !key.is_empty() {
                section.set(&key, raw_value.trim().to_owned());
            }
        }
    }
    sections
}

/// Merges an incoming plugin config into the user's stored config.
///
/// `[General]` metadata follows the incoming file, shared non-`General`
/// sections keep the user's values verbatim, brand-new sections keep the
/// incoming defaults, and sections removed upstream disappear.
fn merge_config_ini(existing: &str, incoming: &str) -> String {
    let user_sections = parse_ini_sections(existing);
    let incoming_sections = parse_ini_sections(incoming);
    let mut output = String::new();
    for section in &incoming_sections {
        let source = if section.matches("General") {
            section
        } else if let Some(user) = user_sections
            .iter()
            .find(|user| user.matches(&section.name))
        {
            user
        } else {
            section
        };
        if !output.is_empty() {
            output.push_str("\r\n");
        }
        output.push('[');
        output.push_str(&source.name);
        output.push_str("]\r\n");
        for (key, value) in &source.entries {
            output.push_str(key);
            output.push_str(" = ");
            output.push_str(value);
            output.push_str("\r\n");
        }
    }
    output
}

fn merge_config_into_payload(existing_dir: &Path, payload: &Path) -> Result<(), String> {
    let Some(incoming_config) = find_config_ini(payload) else {
        return Ok(());
    };
    let Some(user_config) = find_config_ini(existing_dir) else {
        return Ok(());
    };
    let existing = read_ini_text(&user_config).unwrap_or_default();
    let incoming = read_ini_text(&incoming_config)?;
    let merged = merge_config_ini(&existing, &incoming);
    crate::local_db::atomic_write(&incoming_config, merged.as_bytes())
}

fn read_ini_text(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|error| format!("读取配置失败：{error}"))?;
    decode_ini_text(&bytes)
}

fn inspect_plugin_dir(plugin_dir: &Path, dir_name: String) -> Option<PluginMeta> {
    let config_path = find_config_ini(plugin_dir)?;
    let bytes = fs::read(&config_path).ok()?;
    let contents = decode_ini_text(&bytes).ok()?;
    let general = parse_general_section(&contents);
    let entry_dll = resolve_entry_dll(plugin_dir, general.file.as_deref())?;
    Some(PluginMeta {
        name: general.name.unwrap_or_else(|| dir_name.clone()),
        dir_name,
        version: general.version,
        developer: general.developer,
        description: general.description,
        entry_dll,
    })
}

pub(super) fn find_config_ini(plugin_dir: &Path) -> Option<PathBuf> {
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

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) -> Result<(), String> {
        let file = fs::File::create(path).map_err(|e| e.to_string())?;
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, bytes) in entries {
            writer
                .start_file(*name, options)
                .map_err(|e| e.to_string())?;
            std::io::Write::write_all(&mut writer, bytes).map_err(|e| e.to_string())?;
        }
        writer.finish().map_err(|e| e.to_string())?;
        Ok(())
    }

    fn assert_no_staging_residue(plugins_root: &Path) {
        let entries = match fs::read_dir(plugins_root) {
            Ok(entries) => entries
                .flatten()
                .filter(|entry| {
                    entry.file_name().to_str().is_some_and(|name| {
                        name.starts_with(".install-") || name.starts_with(".replaced-")
                    })
                })
                .count(),
            Err(_) => 0,
        };
        assert!(
            entries == 0,
            "expected no staging residue under the plugins root"
        );
    }

    #[test]
    fn installs_flat_and_wrapped_archives_with_default_enabled_toggles() -> Result<(), String> {
        let root = temp_workspace("install")?;
        let plugins_root = root.join("Plugins");

        // 平铺结构：以压缩包名称提示作为插件目录名。
        let flat = root.join("v1.zip");
        write_zip(
            &flat,
            &[
                (
                    "config.ini",
                    b"[General]\r\nName=UnlockerIsland\r\nVersion=1.0.0\r\nFile=FufuLauncher.UnlockerIsland.dll\r\n[Settings]\r\nfps=120\r\n[Legacy]\r\nhide_watermark=1\r\n",
                ),
                ("FufuLauncher.UnlockerIsland.dll", b"fufu-dll-v1"),
                ("assets/ui.png", b"png-bytes"),
            ],
        )?;
        let outcome = install_plugin_archive(&plugins_root, &flat, Some("FufuUnlockerIsland"))?;
        assert!(!outcome.updated);
        assert_eq!(outcome.dir_name, "FufuUnlockerIsland");
        assert_eq!(outcome.name, "UnlockerIsland");
        let installed = plugins_root.join("FufuUnlockerIsland");
        assert_eq!(
            fs::read(installed.join("FufuLauncher.UnlockerIsland.dll"))
                .map_err(|e| e.to_string())?,
            b"fufu-dll-v1"
        );
        assert_eq!(
            fs::read(installed.join("assets").join("ui.png")).map_err(|e| e.to_string())?,
            b"png-bytes"
        );
        // 新装插件的独立开关缺省开启，无需写入状态文件。
        let state = PluginState::load(&root.join("plugins-state.json"))?;
        assert!(state.is_plugin_enabled("FufuUnlockerIsland"));
        assert_no_staging_residue(&plugins_root);

        // 单层外置目录：目录名来自外置文件夹。
        let wrapped = root.join("wrapped.zip");
        write_zip(
            &wrapped,
            &[
                (
                    "FufuWrappedPlugin/config.ini",
                    b"[General]\r\nName=WrappedTool\r\nFile=tool.dll\r\n",
                ),
                ("FufuWrappedPlugin/tool.dll", b"wrapped-dll"),
            ],
        )?;
        let outcome = install_plugin_archive(&plugins_root, &wrapped, None)?;
        assert!(!outcome.updated);
        assert_eq!(outcome.dir_name, "FufuWrappedPlugin");
        assert!(
            plugins_root
                .join("FufuWrappedPlugin")
                .join("tool.dll")
                .is_file()
        );
        assert_eq!(
            discover_plugins(&plugins_root)?
                .into_iter()
                .map(|meta| meta.dir_name)
                .collect::<Vec<_>>(),
            vec!["FufuUnlockerIsland", "FufuWrappedPlugin"]
        );
        assert_no_staging_residue(&plugins_root);

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn updates_same_name_plugin_replacing_files_and_merging_user_config() -> Result<(), String> {
        let root = temp_workspace("update")?;
        let plugins_root = root.join("Plugins");
        let v1_config = b"[General]\r\nName=UnlockerIsland\r\nVersion=1.0.0\r\nFile=FufuLauncher.UnlockerIsland.dll\r\n[Settings]\r\nfps=120\r\n[Legacy]\r\nhide_watermark=1\r\n";
        let v2_config = b"[General]\r\nName=UnlockerIsland\r\nVersion=2.0.0\r\nFile=FufuLauncher.UnlockerIsland.dll\r\n[Settings]\r\nfps=240\r\n[Shortcuts]\r\nshow_map=F2\r\n";

        let first = root.join("v1.zip");
        write_zip(
            &first,
            &[
                ("config.ini", v1_config),
                ("FufuLauncher.UnlockerIsland.dll", b"fufu-dll-v1"),
            ],
        )?;
        install_plugin_archive(&plugins_root, &first, Some("FufuUnlockerIsland"))?;
        let installed = plugins_root.join("FufuUnlockerIsland");

        let update = root.join("v2.zip");
        write_zip(
            &update,
            &[
                ("FufuUnlockerIsland/config.ini", v2_config),
                (
                    "FufuUnlockerIsland/FufuLauncher.UnlockerIsland.dll",
                    b"fufu-dll-v2",
                ),
            ],
        )?;
        let outcome = install_plugin_archive(&plugins_root, &update, Some("ignored-hint"))?;
        assert!(outcome.updated);
        assert_eq!(outcome.dir_name, "FufuUnlockerIsland");
        // 程序文件替换为新版本。
        assert_eq!(
            fs::read(installed.join("FufuLauncher.UnlockerIsland.dll"))
                .map_err(|e| e.to_string())?,
            b"fufu-dll-v2"
        );
        // [General] 采用新包元数据，共有的 [Settings] 保留用户值，
        // 新增的 [Shortcuts] 保留插件默认值，淘汰的 [Legacy] 随新包移除。
        let merged = fs::read_to_string(installed.join("config.ini")).map_err(|e| e.to_string())?;
        assert!(merged.contains("Version = 2.0.0"), "merged: {merged}");
        assert!(merged.contains("fps = 120"), "merged: {merged}");
        assert!(merged.contains("show_map = F2"), "merged: {merged}");
        assert!(!merged.contains("hide_watermark"), "merged: {merged}");
        assert_eq!(discover_plugins(&plugins_root)?.len(), 1);
        assert_no_staging_residue(&plugins_root);

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn rejects_unsafe_or_broken_archives_without_polluting_installed_plugins() -> Result<(), String>
    {
        let root = temp_workspace("reject")?;
        let plugins_root = root.join("Plugins");
        let good = root.join("good.zip");
        write_zip(
            &good,
            &[
                (
                    "config.ini",
                    b"[General]\r\nName=GoodTool\r\nFile=good.dll\r\n",
                ),
                ("good.dll", b"good-bytes"),
            ],
        )?;
        install_plugin_archive(&plugins_root, &good, Some("GoodTool"))?;

        // 缺少入口 .dll：明确报错且不安装。
        let broken = root.join("broken.zip");
        write_zip(&broken, &[("config.ini", b"[General]\r\nName=Broken\r\n")])?;
        let Err(error) = install_plugin_archive(&plugins_root, &broken, Some("BrokenPlugin"))
        else {
            panic!("broken package must be rejected");
        };
        assert!(error.contains("缺少入口"), "error: {error}");

        // 路径穿越条目：整包拒绝，解压临时目录随后清理。
        let traversal = root.join("traversal.zip");
        write_zip(
            &traversal,
            &[
                ("config.ini", b"[General]\r\nName=Evil\r\nFile=evil.dll\r\n"),
                ("evil.dll", b"evil"),
                ("../evil.txt", b"escaped"),
            ],
        )?;
        let Err(error) = install_plugin_archive(&plugins_root, &traversal, Some("EvilPlugin"))
        else {
            panic!("traversal package must be rejected");
        };
        assert!(error.contains("不安全路径"), "error: {error}");
        assert!(!root.join("evil.txt").exists());

        // 损坏压缩包：无法解析时明确报错。
        let corrupt = root.join("corrupt.zip");
        fs::write(&corrupt, b"this is not a zip archive").map_err(|e| e.to_string())?;
        let Err(error) = install_plugin_archive(&plugins_root, &corrupt, Some("CorruptPlugin"))
        else {
            panic!("corrupt package must be rejected");
        };
        assert!(error.contains("损坏"), "error: {error}");

        // 平铺且无名称提示：无法确定插件目录名。
        let hintless = root.join("hintless.zip");
        write_zip(
            &hintless,
            &[
                (
                    "config.ini",
                    b"[General]\r\nName=Hintless\r\nFile=hint.dll\r\n",
                ),
                ("hint.dll", b"hint"),
            ],
        )?;
        let Err(error) = install_plugin_archive(&plugins_root, &hintless, None) else {
            panic!("hintless flat package must be rejected");
        };
        assert!(
            error.contains("无法从该来源确定插件目录名称"),
            "error: {error}"
        );

        // 已安装插件保持原样，列表未被污染。
        assert_eq!(
            discover_plugins(&plugins_root)?
                .into_iter()
                .map(|meta| meta.dir_name)
                .collect::<Vec<_>>(),
            vec!["GoodTool"]
        );
        assert_no_staging_residue(&plugins_root);

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn resolves_enabled_plugin_entry_dlls_in_case_insensitive_dir_order() -> Result<(), String> {
        let root = temp_workspace("resolve-dlls")?;
        let plugins_root = root.join("Plugins");
        let state_path = root.join("plugins-state.json");

        let zed = plugins_root.join("ZedPlugin");
        fs::create_dir_all(&zed).map_err(|e| e.to_string())?;
        fs::write(zed.join("Config.ini"), b"[General]\nFile=Entry.DLL\n")
            .map_err(|e| e.to_string())?;
        fs::write(zed.join("Entry.DLL"), b"z").map_err(|e| e.to_string())?;
        fs::write(zed.join("helper.dll"), b"h").map_err(|e| e.to_string())?;

        let alpha = plugins_root.join("alpha_tool");
        fs::create_dir_all(&alpha).map_err(|e| e.to_string())?;
        fs::write(alpha.join("config.ini"), b"[General]\nName=Alpha\n")
            .map_err(|e| e.to_string())?;
        fs::write(alpha.join("only.dll"), b"a").map_err(|e| e.to_string())?;

        let beta = plugins_root.join("Beta_Sub");
        fs::create_dir_all(beta.join("bin")).map_err(|e| e.to_string())?;
        fs::write(
            beta.join("config.ini"),
            b"[General]\nName=Beta\nFile=bin\\main.dll\n",
        )
        .map_err(|e| e.to_string())?;
        fs::write(beta.join("bin").join("main.dll"), b"b").map_err(|e| e.to_string())?;

        let gamma = plugins_root.join("gamma_disabled");
        fs::create_dir_all(&gamma).map_err(|e| e.to_string())?;
        fs::write(gamma.join("config.ini"), b"[General]\nName=Gamma\n")
            .map_err(|e| e.to_string())?;
        fs::write(gamma.join("gamma.dll"), b"g").map_err(|e| e.to_string())?;

        let invalid = plugins_root.join("bad_missing_dll");
        fs::create_dir_all(&invalid).map_err(|e| e.to_string())?;
        fs::write(invalid.join("config.ini"), b"[General]\nName=Bad\n")
            .map_err(|e| e.to_string())?;

        // 总开关关闭时即使存在合规且默认开启的插件，也返回空列表。
        assert_eq!(
            resolve_enabled_plugin_dlls(&plugins_root, &state_path)?,
            Vec::<PathBuf>::new()
        );

        let mut state = PluginState::load(&state_path)?;
        state.injection_enabled = true;
        state.set_plugin_enabled("gamma_disabled", false);
        state.save(&state_path)?;

        assert_eq!(
            resolve_enabled_plugin_dlls(&plugins_root, &state_path)?,
            vec![
                alpha.join("only.dll"),
                beta.join("bin").join("main.dll"),
                zed.join("Entry.DLL"),
            ]
        );

        // 所有合规插件全部独立关闭时返回空列表。
        state.set_plugin_enabled("alpha_tool", false);
        state.set_plugin_enabled("Beta_Sub", false);
        state.set_plugin_enabled("ZedPlugin", false);
        state.save(&state_path)?;
        assert_eq!(
            resolve_enabled_plugin_dlls(&plugins_root, &state_path)?,
            Vec::<PathBuf>::new()
        );

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
