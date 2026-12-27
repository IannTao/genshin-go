//! Plugin management page UI, acquisition dialog, and local plugin controls.

pub(crate) use genshin_go_core::plugins::*;

mod bridge;
pub use bridge::NativePlugins;
pub(crate) use bridge::{PluginsBridge, mount_notifications};

use crate::error_text::{Notice, danger};
use crate::game_proxy::{AGENT_VERSION, BUILTIN_AGENT_DIR, BUILTIN_AGENT_FILE, BUILTIN_AGENT_NAME};
use crate::launcher::DesktopHost;
use crate::local_db::LocalDb;
use config::{PluginSettings, SettingKind};
use load_log::{PluginLoadEntry, PluginLoadLog, SkippedPluginDir};
use nsh_core::element::pick_paths;
use nsh_core::file_dialog::{FileFilter, OpenDialog};
use nsh_core::prelude::*;
use source::PluginInstallSource;
use state::PluginState;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    rc::Rc,
};
use store::{InstalledPlugin, PluginMeta};

/// Narrow seam used by the game launch orchestrator to read the current injection plan.
pub(crate) trait PluginInjection {
    /// Reports whether injection is enabled and at least one compliant plugin is enabled.
    fn is_ready(&self) -> bool;
    /// Returns the enabled built-in agent first, then plugin entry DLLs in
    /// directory-name order.
    fn injectable_dlls(&self) -> Vec<PathBuf>;
}

type PluginInstallOperation = Pin<Box<dyn Future<Output = Result<InstalledPlugin, String>>>>;

#[derive(Clone, Debug, PartialEq, Eq)]
enum CatalogState {
    Loading,
    Assets(Vec<PluginAsset>),
    Failed(String),
}

/// The loaded settings of one plugin whose inline panel is expanded.
struct SettingsPanel {
    settings: PluginSettings,
    entries: Vec<SettingControl>,
}

impl SettingsPanel {
    fn new(settings: PluginSettings) -> Self {
        let entries = settings
            .entries
            .iter()
            .map(|entry| SettingControl {
                section: entry.section.clone(),
                name: entry.name.clone(),
                description: entry.description.clone(),
                kind: entry.kind.clone(),
                value: signal(entry.value.clone()),
            })
            .collect();
        Self { settings, entries }
    }
}

/// One editable setting with the value shown by its control.
struct SettingControl {
    section: String,
    name: String,
    description: Option<String>,
    kind: SettingKind,
    value: Signal<String>,
}

#[derive(Clone)]
pub(crate) struct PluginsSession {
    desktop: Rc<dyn DesktopHost>,
    plugins_root: Option<PathBuf>,
    db: Option<LocalDb>,
    owner: Owner,
    plugin_state: Signal<PluginState>,
    builtin_agent: Option<PathBuf>,
    plugins: Signal<Vec<PluginMeta>>,
    status_message: Signal<Option<Notice>>,
    acquiring: Signal<bool>,
    catalog: Signal<CatalogState>,
    acquire_url: Signal<String>,
    acquire_local: Signal<String>,
    acquire_busy: Signal<bool>,
    acquire_progress: Signal<Option<u8>>,
    acquire_notice: Signal<Option<Notice>>,
    install_sources: Signal<BTreeMap<String, String>>,
    skipped_dirs: Signal<Vec<SkippedPluginDir>>,
    load_log: Signal<Option<PluginLoadLog>>,
    settings_open: Signal<BTreeSet<String>>,
    settings_panels: Rc<RefCell<BTreeMap<String, Rc<SettingsPanel>>>>,
    settings_revision: Signal<u64>,
}

impl PluginsSession {
    pub(crate) fn new(local_db: Option<&LocalDb>, desktop: Rc<dyn DesktopHost>) -> Self {
        let db = local_db.cloned();
        let plugins_root = db.as_ref().map(|db| db.app_data().plugins_root());
        let (initial_state, mut initial_error) = match db.as_ref() {
            Some(db) => match PluginState::load(db, &db.app_data().legacy_plugin_state_path()) {
                Ok(state) => (state, String::new()),
                Err(error) => (PluginState::default(), error),
            },
            None => (
                PluginState::default(),
                "当前环境不可管理本机插件状态".into(),
            ),
        };
        let (initial_plugins, initial_skipped) = match plugins_root.as_deref() {
            Some(root) => match store::scan_plugins(root) {
                Ok(scan) => (scan.plugins, scan.skipped),
                Err(error) => {
                    initial_error = error;
                    (Vec::new(), Vec::new())
                }
            },
            None => (Vec::new(), Vec::new()),
        };
        let initial_sources = db
            .as_ref()
            .and_then(|db| source::load_sources(db).ok())
            .unwrap_or_default();
        let initial_load_log = db
            .as_ref()
            .and_then(|db| load_log::load_log(db).ok())
            .flatten();
        let builtin_agent = crate::game_proxy::launcher_install_dir()
            .and_then(|directory| crate::game_proxy::resolve_builtin_agent_dll(&directory))
            .ok();
        Self {
            desktop,
            plugins_root,
            db,
            owner: Owner::current(),
            plugin_state: signal(initial_state),
            builtin_agent,
            plugins: signal(initial_plugins),
            status_message: signal((!initial_error.is_empty()).then(|| danger(initial_error))),
            acquiring: signal(false),
            catalog: signal(CatalogState::Loading),
            acquire_url: signal(String::new()),
            acquire_local: signal(String::new()),
            acquire_busy: signal(false),
            acquire_progress: signal(None),
            acquire_notice: signal(None),
            install_sources: signal(initial_sources),
            skipped_dirs: signal(initial_skipped),
            load_log: signal(initial_load_log),
            settings_open: signal(BTreeSet::new()),
            settings_panels: Rc::new(RefCell::new(BTreeMap::new())),
            settings_revision: signal(0),
        }
    }

    pub(crate) fn is_injection_enabled(&self) -> bool {
        self.plugin_state.get().injection_enabled
    }

    pub(crate) fn is_builtin_agent_enabled(&self) -> bool {
        self.is_plugin_enabled(BUILTIN_AGENT_DIR)
    }

    pub(crate) fn is_injection_ready(&self) -> bool {
        let state = self.plugin_state.get();
        injection_ready(
            &state,
            self.builtin_agent.as_deref(),
            &self.plugins.with(Vec::clone),
        )
    }

    pub(crate) fn is_plugin_enabled(&self, dir_name: &str) -> bool {
        self.plugin_state.get().is_plugin_enabled(dir_name)
    }

    /// Enables or disables the master injection switch for the native bridge.
    pub(crate) fn set_injection_enabled(&self, enabled: bool) {
        if enabled {
            if self.persist_state(|state| state.injection_enabled = true) {
                self.refresh();
            }
        } else if self.persist_state(|state| state.injection_enabled = false) {
            // Keep the discovered plugin list for the read-only management view.
            self.clear_plugin_settings();
        }
    }

    /// Mirrors the direct-link archive draft for the native bridge.
    pub(crate) fn set_acquire_url(&self, value: String) {
        self.acquire_url.set(value);
    }

    /// Mirrors the local archive path draft for the native bridge.
    pub(crate) fn set_acquire_local(&self, value: String) {
        self.acquire_local.set(value);
    }

    fn persist_state(&self, update: impl FnOnce(&mut PluginState)) -> bool {
        let Some(db) = self.db.as_ref() else {
            self.status_message
                .set(Some(Notice::danger("当前环境不可保存插件设置")));
            return false;
        };
        let mut next = self.plugin_state.get_untracked();
        update(&mut next);
        match next.save(db) {
            Ok(()) => {
                self.plugin_state.set(next);
                self.status_message.set(None);
                true
            }
            Err(error) => {
                self.status_message.set(Some(danger(error)));
                false
            }
        }
    }

    fn refresh(&self) {
        let enabled = self.plugin_state.get_untracked().injection_enabled;
        let Some(root) = self.plugins_root.as_deref() else {
            if enabled {
                self.status_message
                    .set(Some(Notice::danger("当前环境不可管理本机插件目录")));
            }
            return;
        };
        match store::scan_plugins(root) {
            Ok(scan) => {
                if enabled {
                    self.prune_plugin_settings(&scan.plugins);
                }
                if self.plugins.get_untracked() != scan.plugins {
                    self.plugins.set(scan.plugins);
                }
                if self.skipped_dirs.get_untracked() != scan.skipped {
                    self.skipped_dirs.set(scan.skipped);
                }
                if enabled && self.status_message.get_untracked().is_some() {
                    self.status_message.set(None);
                }
            }
            Err(error) => self.status_message.set(Some(danger(error))),
        }
        if let Some(db) = self.db.as_ref() {
            match source::load_sources(db) {
                Ok(sources) => self.install_sources.set(sources),
                Err(error) => log::warn!("读取插件安装来源失败：{error}"),
            }
        }
        if !enabled {
            self.clear_plugin_settings();
        }
    }

    fn load_plugin_settings(&self, dir_name: &str) {
        let Some(root) = self.plugins_root.as_deref() else {
            self.status_message
                .set(Some(Notice::danger("当前环境不可管理本机插件目录")));
            return;
        };
        match PluginSettings::load(&root.join(dir_name)) {
            Ok(settings) => {
                self.settings_panels
                    .borrow_mut()
                    .insert(dir_name.to_owned(), Rc::new(SettingsPanel::new(settings)));
                let mut open = self.settings_open.get_untracked();
                if open.insert(dir_name.to_owned()) {
                    self.settings_open.set(open);
                }
                self.settings_revision
                    .update(|revision| *revision = revision.wrapping_add(1));
                self.status_message.set(None);
            }
            Err(error) => self.status_message.set(Some(danger(error))),
        }
    }

    fn toggle_plugin_settings(&self, dir_name: &str) {
        let mut open = self.settings_open.get_untracked();
        if open.remove(dir_name) {
            self.settings_open.set(open);
            return;
        }
        let Some(root) = self.plugins_root.as_deref() else {
            self.status_message
                .set(Some(Notice::danger("当前环境不可管理本机插件目录")));
            return;
        };
        match PluginSettings::load(&root.join(dir_name)) {
            Ok(settings) => {
                self.settings_panels
                    .borrow_mut()
                    .insert(dir_name.to_owned(), Rc::new(SettingsPanel::new(settings)));
                open.insert(dir_name.to_owned());
                self.settings_open.set(open);
                self.settings_revision
                    .update(|revision| *revision = revision.wrapping_add(1));
                self.status_message.set(None);
            }
            Err(error) => self.status_message.set(Some(danger(error))),
        }
    }

    fn update_plugin_setting(&self, dir_name: &str, section: &str, value: &str) {
        let panel = self.settings_panels.borrow().get(dir_name).map(Rc::clone);
        let Some(panel) = panel else {
            return;
        };
        match panel.settings.update_value(section, value) {
            Ok(()) => {
                if let Some(entry) = panel
                    .entries
                    .iter()
                    .find(|entry| entry.section.eq_ignore_ascii_case(section))
                {
                    entry.value.set(value.to_owned());
                }
                self.status_message.set(None);
            }
            Err(error) => self.status_message.set(Some(danger(error))),
        }
    }

    fn clear_plugin_settings(&self) {
        if !self.settings_open.get_untracked().is_empty() {
            self.settings_open.set(BTreeSet::new());
        }
        self.settings_panels.borrow_mut().clear();
    }

    fn prune_plugin_settings(&self, plugins: &[PluginMeta]) {
        let mut open = self.settings_open.get_untracked();
        let before = open.len();
        open.retain(|dir_name| {
            plugins
                .iter()
                .any(|plugin| plugin.dir_name.eq_ignore_ascii_case(dir_name))
        });
        if open.len() != before {
            self.settings_open.set(open);
        }
        self.settings_panels.borrow_mut().retain(|dir_name, _| {
            plugins
                .iter()
                .any(|plugin| plugin.dir_name.eq_ignore_ascii_case(dir_name))
        });
    }

    fn open_folder(&self) {
        let Some(root) = self.plugins_root.as_deref() else {
            self.status_message
                .set(Some(Notice::danger("当前环境不可管理本机插件目录")));
            return;
        };
        match store::ensure_plugins_root(root).and_then(|()| self.desktop.open_directory(root)) {
            Ok(()) => {
                self.status_message.set(None);
                self.refresh();
            }
            Err(error) => self.status_message.set(Some(danger(error))),
        }
    }

    fn toggle_plugin(&self, dir_name: &str) {
        let next_enabled = !self
            .plugin_state
            .get_untracked()
            .is_plugin_enabled(dir_name);
        self.persist_state(|state| state.set_plugin_enabled(dir_name, next_enabled));
    }

    fn delete_plugin(&self, dir_name: &str) {
        let (Some(root), Some(db)) = (self.plugins_root.as_deref(), self.db.as_ref()) else {
            self.status_message
                .set(Some(Notice::danger("当前环境不可管理本机插件目录")));
            return;
        };
        let mut next = self.plugin_state.get_untracked();
        match store::delete_plugin(root, db, &mut next, dir_name) {
            Ok(()) => {
                self.plugin_state.set(next);
                self.status_message.set(None);
                self.refresh();
            }
            Err(error) => {
                self.refresh();
                self.status_message.set(Some(danger(error)));
            }
        }
    }

    fn open_get_plugins(&self) {
        self.acquiring.set(true);
        self.acquire_progress.set(None);
        self.acquire_notice.set(None);
        if !matches!(self.catalog.get_untracked(), CatalogState::Assets(_)) {
            self.load_catalog();
        }
    }

    fn close_get_plugins(&self) {
        if self.acquiring.get_untracked() {
            self.acquiring.set(false);
        }
    }

    fn load_catalog(&self) {
        self.catalog.set(CatalogState::Loading);
        let catalog = self.catalog;
        let notice = self.acquire_notice;
        self.owner.run(move || {
            spawn(async move {
                #[cfg(target_os = "windows")]
                let result = remote::fetch_catalog().await;
                #[cfg(not(target_os = "windows"))]
                let result: Result<Vec<PluginAsset>, String> =
                    Err("当前仅支持 Windows 获取预置插件仓库".into());
                match result {
                    Ok(assets) => catalog.set(CatalogState::Assets(assets)),
                    Err(error) => catalog.set(CatalogState::Failed(error)),
                }
                notice.set(None);
            });
        });
    }

    fn install_from_url(&self) {
        let source = self.acquire_url.get_untracked();
        let source = source.trim().to_owned();
        if source.is_empty() {
            self.acquire_notice
                .set(Some(Notice::warning("请输入插件压缩包 http(s) 直链")));
            return;
        }
        let is_http = url::Url::parse(&source)
            .is_ok_and(|parsed| matches!(parsed.scheme(), "http" | "https"));
        if !is_http {
            self.acquire_notice.set(Some(Notice::warning(
                "请输入 http(s) 直链；本地压缩包请在本地导入中安装",
            )));
            return;
        }
        let hint = archive_name_hint(&source);
        self.install_from_source(&source, hint, PluginInstallSource::Url);
    }

    fn install_from_local(&self) {
        let source = self.acquire_local.get_untracked();
        let source = source.trim().to_owned();
        if source.is_empty() {
            self.acquire_notice
                .set(Some(Notice::warning("请输入或选择本地插件压缩包")));
            return;
        }
        let is_http = url::Url::parse(&source)
            .is_ok_and(|parsed| matches!(parsed.scheme(), "http" | "https"));
        if is_http {
            self.acquire_notice.set(Some(Notice::warning(
                "本地导入仅支持本地 .zip 路径；直链地址请在直链导入中安装",
            )));
            return;
        }
        if !Path::new(&source).is_file() {
            self.acquire_notice.set(Some(Notice::warning(format!(
                "未找到本地压缩包文件：{source}"
            ))));
            return;
        }
        let hint = archive_name_hint(&source);
        self.install_from_source(&source, hint, PluginInstallSource::Local);
    }

    fn install_catalog_asset(&self, asset: &PluginAsset) {
        let hint = zip_stem(&asset.name);
        self.install_from_source(&asset.download_url, hint, PluginInstallSource::Catalog);
    }

    fn install_from_source(&self, source: &str, hint: Option<String>, kind: PluginInstallSource) {
        if self.acquire_busy.get_untracked() {
            return;
        }
        self.acquire_busy.set(true);
        self.acquire_progress.set(None);
        self.acquire_notice
            .set(Some(Notice::info(format!("正在获取并安装「{source}」…"))));
        let source = source.to_owned();
        let progress = self.acquire_progress;
        let session = self.clone();
        self.owner.run(move || {
            spawn(async move {
                #[cfg(target_os = "windows")]
                let download = remote::download_archive_with_progress(source, move |percent| {
                    progress.set(percent);
                })
                .await;
                #[cfg(not(target_os = "windows"))]
                let download: Result<PathBuf, String> = {
                    let _ = source;
                    Err("当前仅支持 Windows 下载插件压缩包".into())
                };
                let result = match download {
                    Ok(archive) => {
                        let install = session.begin_install(archive.clone(), hint.clone());
                        let outcome = install.await;
                        let _ = std::fs::remove_file(&archive);
                        outcome
                    }
                    Err(error) => Err(error),
                };
                session.complete_install(result, kind);
            });
        });
    }

    fn begin_install(&self, archive: PathBuf, hint: Option<String>) -> PluginInstallOperation {
        let Some(plugins_root) = self.plugins_root.clone() else {
            return Box::pin(async { Err("当前环境不可管理本机插件目录".into()) });
        };
        #[cfg(target_os = "windows")]
        {
            Box::pin(crate::plugins::remote::install_offscreen(
                plugins_root,
                archive,
                hint,
            ))
        }
        #[cfg(not(target_os = "windows"))]
        {
            Box::pin(async move {
                store::install_plugin_archive(&plugins_root, &archive, hint.as_deref())
            })
        }
    }

    fn complete_install(&self, result: Result<InstalledPlugin, String>, kind: PluginInstallSource) {
        match result {
            Ok(outcome) => {
                if let Some(db) = self.db.as_ref()
                    && let Err(error) = source::set_plugin_source(db, &outcome.dir_name, kind)
                {
                    log::warn!("保存插件安装来源失败：{error}");
                }
                let message = if outcome.updated {
                    format!("已更新「{}」", outcome.name)
                } else {
                    format!("已安装「{}」并默认启用", outcome.name)
                };
                self.acquire_notice.set(Some(Notice::success(message)));
                self.refresh();
            }
            Err(error) => {
                self.acquire_notice.set(Some(danger(error)));
            }
        }
        self.acquire_progress.set(None);
        self.acquire_busy.set(false);
    }

    /// Records the current startup load plan and skipped invalid directories as
    /// the most recent launch log projected to the plugin inspector.
    pub(crate) fn record_launch_log(&self) {
        let state = self.plugin_state.get_untracked();
        let sources = self.install_sources.get_untracked();
        let plugins = self.plugins.get_untracked();
        let mut entries = Vec::new();
        let mut order = 0_u32;
        if state.injection_enabled {
            if state.is_plugin_enabled(BUILTIN_AGENT_DIR) {
                order = order.saturating_add(1);
                entries.push(PluginLoadEntry {
                    order,
                    dir_name: BUILTIN_AGENT_DIR.to_owned(),
                    name: BUILTIN_AGENT_NAME.to_owned(),
                    version: Some(AGENT_VERSION.to_owned()),
                    entry_file: BUILTIN_AGENT_FILE.to_owned(),
                    source: "builtin".to_owned(),
                    builtin: true,
                });
            }
            for meta in plugins
                .iter()
                .filter(|meta| state.is_plugin_enabled(&meta.dir_name))
            {
                order = order.saturating_add(1);
                entries.push(PluginLoadEntry {
                    order,
                    dir_name: meta.dir_name.clone(),
                    name: meta.name.clone(),
                    version: meta.version.clone(),
                    entry_file: meta
                        .entry_dll
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or_default()
                        .to_owned(),
                    source: sources
                        .get(&meta.dir_name)
                        .cloned()
                        .unwrap_or_else(|| PluginInstallSource::Local.key().to_owned()),
                    builtin: false,
                });
            }
        }
        let log = PluginLoadLog {
            recorded_at: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
            entries,
            skipped: self.skipped_dirs.get_untracked(),
        };
        if let Some(db) = self.db.as_ref()
            && let Err(error) = load_log::save_log(db, &log)
        {
            log::warn!("保存插件加载日志失败：{error}");
        }
        self.load_log.set(Some(log));
    }

    fn pick_local_archive(&self) {
        let field = self.acquire_local;
        let notice = self.acquire_notice;
        let owner = self.owner;
        owner.run(move || {
            let request = pick_paths(
                OpenDialog::files()
                    .title("选择插件 ZIP 压缩包")
                    .filter(FileFilter::new("ZIP 压缩包", ["zip"])),
            );
            spawn(async move {
                match request.await {
                    Ok(Some(paths)) => {
                        if let Some(path) = paths.into_iter().next() {
                            field.set(path.to_string_lossy().into_owned());
                            notice.set(None);
                        }
                    }
                    Ok(None) => {}
                    Err(error) => {
                        log::warn!("选择插件压缩包失败：{error}");
                        notice.set(Some(Notice::danger("无法打开文件选择窗口，请稍后重试。")));
                    }
                }
            });
        });
    }
}

/// Reports whether injection can load the built-in agent or any user plugin.
fn injection_ready(
    state: &PluginState,
    builtin_agent: Option<&Path>,
    plugins: &[PluginMeta],
) -> bool {
    state.injection_enabled
        && (builtin_agent.is_some() && state.is_plugin_enabled(BUILTIN_AGENT_DIR)
            || plugins
                .iter()
                .any(|meta| state.is_plugin_enabled(&meta.dir_name)))
}

/// Builds the ordered injection list: built-in agent first, then user plugins.
fn injection_plan(
    state: &PluginState,
    builtin_agent: Option<&Path>,
    plugins: &[PluginMeta],
) -> Vec<PathBuf> {
    if !state.injection_enabled {
        return Vec::new();
    }
    let mut dlls = Vec::new();
    if state.is_plugin_enabled(BUILTIN_AGENT_DIR)
        && let Some(agent) = builtin_agent
    {
        dlls.push(agent.to_path_buf());
    }
    dlls.extend(
        plugins
            .iter()
            .filter(|meta| state.is_plugin_enabled(&meta.dir_name))
            .map(|meta| meta.entry_dll.clone()),
    );
    dlls
}

fn archive_name_hint(source: &str) -> Option<String> {
    let trimmed = source.trim();
    if let Ok(parsed) = url::Url::parse(trimmed)
        && matches!(parsed.scheme(), "http" | "https" | "file")
    {
        let segment = parsed
            .path_segments()
            .and_then(|segments| segments.rev().find(|segment| !segment.is_empty()));
        return segment
            .and_then(percent_decode)
            .and_then(|name| zip_stem(&name));
    }
    Path::new(trimmed)
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(zip_stem)
}

/// Removes a case-insensitive `.zip` suffix and reports the remaining stem.
fn zip_stem(name: &str) -> Option<String> {
    if !name.to_ascii_lowercase().ends_with(".zip") {
        return None;
    }
    let stem = name[..name.len() - 4].to_owned();
    (!stem.is_empty()).then_some(stem)
}

impl PluginInjection for PluginsSession {
    fn is_ready(&self) -> bool {
        self.is_injection_ready()
    }

    fn injectable_dlls(&self) -> Vec<PathBuf> {
        self.record_launch_log();
        let state = self.plugin_state.get_untracked();
        injection_plan(
            &state,
            self.builtin_agent.as_deref(),
            &self.plugins.with_untracked(Vec::clone),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BUILTIN_AGENT_DIR, Path, PathBuf, PluginMeta, PluginState, injection_plan, injection_ready,
    };

    fn plugin(dir: &str) -> PluginMeta {
        PluginMeta {
            dir_name: dir.to_owned(),
            name: dir.to_owned(),
            version: None,
            developer: None,
            description: None,
            entry_dll: PathBuf::from(dir).join("entry.dll"),
        }
    }

    #[test]
    fn builtin_agent_and_plugins_share_the_injection_switches() {
        let mut state = PluginState::default();
        let agent = Path::new(r"C:\Launcher\GenshinGoAgent\GenshinGoAgent.dll");
        let plugins = vec![plugin("AlphaTool")];
        assert!(!injection_ready(&state, Some(agent), &plugins));
        assert_eq!(
            injection_plan(&state, Some(agent), &plugins),
            Vec::<PathBuf>::new()
        );

        state.injection_enabled = true;
        assert!(injection_ready(&state, Some(agent), &plugins));
        assert_eq!(
            injection_plan(&state, Some(agent), &plugins),
            vec![agent.to_path_buf(), plugins[0].entry_dll.clone()]
        );

        state.set_plugin_enabled(BUILTIN_AGENT_DIR, false);
        assert_eq!(
            injection_plan(&state, Some(agent), &plugins),
            vec![plugins[0].entry_dll.clone()]
        );

        state.set_plugin_enabled("AlphaTool", false);
        assert!(!injection_ready(&state, Some(agent), &plugins));
        assert_eq!(
            injection_plan(&state, Some(agent), &plugins),
            Vec::<PathBuf>::new()
        );

        state.injection_enabled = false;
        state.set_plugin_enabled(BUILTIN_AGENT_DIR, true);
        state.set_plugin_enabled("AlphaTool", true);
        assert!(!injection_ready(&state, Some(agent), &plugins));
        assert_eq!(
            injection_plan(&state, Some(agent), &plugins),
            Vec::<PathBuf>::new()
        );
    }

    #[test]
    fn a_missing_builtin_binary_does_not_count_as_ready() {
        let mut state = PluginState::default();
        state.injection_enabled = true;
        assert!(!injection_ready(&state, None, &[]));
        assert_eq!(injection_plan(&state, None, &[]), Vec::<PathBuf>::new());
    }
}
