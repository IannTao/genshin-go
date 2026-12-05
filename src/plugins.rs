//! Plugin management page UI, acquisition dialog, and local plugin controls.

mod config;
#[cfg(target_os = "windows")]
pub(crate) mod remote;
pub(crate) mod state;
mod store;

use crate::game_proxy::{
    AGENT_PROTOCOL_VERSION, AGENT_VERSION, BUILTIN_AGENT_DIR, BUILTIN_AGENT_NAME, GameProxyAccess,
};
use crate::keyboard::{
    FocusHandle, register_button_with_handle, register_input, restore_focus, with_modal_scope,
};
use crate::launcher::{
    ACCENT, BORDER, CARD, DIALOG_BACKDROP, DesktopHost, INK, MUTED_INK, NAV_ACTIVE_BG,
    NAV_ACTIVE_INK, SURFACE, toggle_switch, toggle_switch_sized,
};
use crate::local_db::LocalDb;
use config::{EnumOption, PluginSettings, SettingKind, bool_text, bool_value};
use nsh_base::collapsible;
use nsh_core::element::{KeyOptions, input, on_key_with, pick_paths};
use nsh_core::file_dialog::{FileFilter, OpenDialog};
use nsh_core::keymap::When;
use nsh_core::platform::Lifecycle;
use nsh_core::{AccessibilityState, prelude::*};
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PluginAsset {
    pub(crate) name: String,
    pub(crate) download_url: String,
}

type PluginInstallOperation = Pin<Box<dyn Future<Output = Result<InstalledPlugin, String>>>>;

#[derive(Clone, Debug, PartialEq, Eq)]
enum CatalogState {
    Loading,
    Assets(Vec<PluginAsset>),
    Failed(String),
}

const RISK_BG: AdaptiveColor = AdaptiveColor::rgb(0x00fe_f7ec, 0x002a_2216);
const RISK_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x00e9_c992, 0x005c_4626);
const RISK_BADGE_BG: AdaptiveColor = AdaptiveColor::rgb(0x00f5_e2bf, 0x003d_301c);
const RISK_BADGE_INK: AdaptiveColor = AdaptiveColor::rgb(0x0086_5715, 0x00f1_c580);
const RISK_INK: AdaptiveColor = AdaptiveColor::rgb(0x006e_4811, 0x00e8_cfa3);

const VERSION_BG: AdaptiveColor = AdaptiveColor::rgb(0x00ee_f3f1, 0x0024_3440);
const DANGER_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x00e8_c5c6, 0x005c_2b2e);
const DANGER_INK: AdaptiveColor = AdaptiveColor::rgb(0x00a6_262a, 0x00f2_8b8e);
const DANGER_BTN_BG: AdaptiveColor = AdaptiveColor::rgb(0x00a6_262a, 0x0084_373a);
const DANGER_BTN_INK: AdaptiveColor = AdaptiveColor::rgb(0x00ff_f0ee, 0x00ff_f0ee);
const DIALOG_CARD: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x001b_2733);

const SETTING_CELL_BG: AdaptiveColor = AdaptiveColor::rgb(0x00f6_faf7, 0x001f_2b35);
const SETTING_CELL_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x00de_e7e1, 0x0034_4652);
const PRIMARY_INK: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x00ff_ffff);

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
    confirming_enable: Signal<bool>,
    status_message: Signal<String>,
    master_switch_handle: Signal<Option<FocusHandle>>,
    acquiring: Signal<bool>,
    catalog: Signal<CatalogState>,
    acquire_url: Signal<String>,
    acquire_local: Signal<String>,
    acquire_busy: Signal<bool>,
    acquire_notice: Signal<String>,
    get_handle: Signal<Option<FocusHandle>>,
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
        let initial_plugins = if initial_state.injection_enabled {
            match plugins_root.as_deref() {
                Some(root) => match store::discover_plugins(root) {
                    Ok(list) => list,
                    Err(error) => {
                        initial_error = error;
                        Vec::new()
                    }
                },
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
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
            confirming_enable: signal(false),
            status_message: signal(initial_error),
            master_switch_handle: signal(None),
            acquiring: signal(false),
            catalog: signal(CatalogState::Loading),
            acquire_url: signal(String::new()),
            acquire_local: signal(String::new()),
            acquire_busy: signal(false),
            acquire_notice: signal(String::new()),
            get_handle: signal(None),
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

    fn is_plugin_enabled(&self, dir_name: &str) -> bool {
        self.plugin_state.get().is_plugin_enabled(dir_name)
    }

    fn persist_state(&self, update: impl FnOnce(&mut PluginState)) -> bool {
        let Some(db) = self.db.as_ref() else {
            self.status_message.set("当前环境不可保存插件设置".into());
            return false;
        };
        let mut next = self.plugin_state.get_untracked();
        update(&mut next);
        match next.save(db) {
            Ok(()) => {
                self.plugin_state.set(next);
                self.status_message.set(String::new());
                true
            }
            Err(error) => {
                self.status_message.set(error);
                false
            }
        }
    }

    fn refresh(&self) {
        if !self.plugin_state.get_untracked().injection_enabled {
            if !self.plugins.get_untracked().is_empty() {
                self.plugins.set(Vec::new());
            }
            self.clear_plugin_settings();
            return;
        }
        let Some(root) = self.plugins_root.as_deref() else {
            self.status_message
                .set("当前环境不可管理本机插件目录".into());
            return;
        };
        match store::discover_plugins(root) {
            Ok(discovered) => {
                self.prune_plugin_settings(&discovered);
                if self.plugins.get_untracked() != discovered {
                    self.plugins.set(discovered);
                }
                if !self.status_message.get_untracked().is_empty() {
                    self.status_message.set(String::new());
                }
            }
            Err(error) => self.status_message.set(error),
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
                .set("当前环境不可管理本机插件目录".into());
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
                self.status_message.set(String::new());
            }
            Err(error) => self.status_message.set(error),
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
                self.status_message.set(String::new());
            }
            Err(error) => self.status_message.set(error),
        }
    }

    fn plugin_settings_panel(&self, dir_name: &str) -> Option<Rc<SettingsPanel>> {
        self.settings_panels.borrow().get(dir_name).map(Rc::clone)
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

    fn toggle_master(&self) {
        if self.plugin_state.get_untracked().injection_enabled {
            if self.persist_state(|state| state.injection_enabled = false) {
                self.plugins.set(Vec::new());
            }
        } else {
            self.status_message.set(String::new());
            self.confirming_enable.set(true);
        }
    }

    fn cancel_enable(&self) {
        if self.confirming_enable.get_untracked() {
            self.confirming_enable.set(false);
        }
    }

    fn confirm_enable(&self) {
        self.confirming_enable.set(false);
        if self.persist_state(|state| state.injection_enabled = true) {
            self.refresh();
        }
    }

    fn open_folder(&self) {
        let Some(root) = self.plugins_root.as_deref() else {
            self.status_message
                .set("当前环境不可管理本机插件目录".into());
            return;
        };
        match store::ensure_plugins_root(root).and_then(|()| self.desktop.open_directory(root)) {
            Ok(()) => {
                self.status_message.set(String::new());
                self.refresh();
            }
            Err(error) => self.status_message.set(error),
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
                .set("当前环境不可管理本机插件目录".into());
            return;
        };
        let mut next = self.plugin_state.get_untracked();
        match store::delete_plugin(root, db, &mut next, dir_name) {
            Ok(()) => {
                self.plugin_state.set(next);
                self.status_message.set(String::new());
                self.refresh();
            }
            Err(error) => {
                self.refresh();
                self.status_message.set(error);
            }
        }
    }

    fn open_get_plugins(&self) {
        self.acquiring.set(true);
        self.acquire_notice.set(String::new());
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
                    Err("本期仅支持 Windows 获取预置插件仓库".into());
                match result {
                    Ok(assets) => catalog.set(CatalogState::Assets(assets)),
                    Err(error) => catalog.set(CatalogState::Failed(error)),
                }
                notice.set(String::new());
            });
        });
    }

    fn install_from_url(&self) {
        let source = self.acquire_url.get_untracked();
        let source = source.trim().to_owned();
        if source.is_empty() {
            self.acquire_notice
                .set("请输入插件压缩包的 http(s) 直链或本地路径".into());
            return;
        }
        let hint = archive_name_hint(&source);
        self.install_from_source(&source, hint);
    }

    fn install_from_local(&self) {
        let source = self.acquire_local.get_untracked();
        let source = source.trim().to_owned();
        if source.is_empty() {
            self.acquire_notice.set("请输入或选择本地插件压缩包".into());
            return;
        }
        if !Path::new(&source).is_file() {
            self.acquire_notice
                .set(format!("未找到本地压缩包文件：{source}"));
            return;
        }
        let hint = archive_name_hint(&source);
        self.install_from_source(&source, hint);
    }

    fn install_catalog_asset(&self, asset: &PluginAsset) {
        let hint = zip_stem(&asset.name);
        self.install_from_source(&asset.download_url, hint);
    }

    fn install_from_source(&self, source: &str, hint: Option<String>) {
        if self.acquire_busy.get_untracked() {
            return;
        }
        self.acquire_busy.set(true);
        self.acquire_notice
            .set(format!("正在获取并安装「{source}」…"));
        let source = source.to_owned();
        let session = self.clone();
        self.owner.run(move || {
            spawn(async move {
                #[cfg(target_os = "windows")]
                let download = remote::download_archive(source).await;
                #[cfg(not(target_os = "windows"))]
                let download: Result<PathBuf, String> = {
                    let _ = source;
                    Err("本期仅支持 Windows 下载插件压缩包".into())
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
                session.complete_install(result);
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

    fn complete_install(&self, result: Result<InstalledPlugin, String>) {
        match result {
            Ok(outcome) => {
                let message = if outcome.updated {
                    format!("已更新「{}」，本机已有配置偏好已保留", outcome.name)
                } else {
                    format!("已安装「{}」并默认启用", outcome.name)
                };
                self.acquire_notice.set(message);
                self.refresh();
            }
            Err(error) => {
                self.acquire_notice.set(error);
            }
        }
        self.acquire_busy.set(false);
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
                            notice.set(String::new());
                        }
                    }
                    Ok(None) => {}
                    Err(error) => notice.set(format!("无法选择压缩包文件：{error}")),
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

impl PluginInjection for PluginsSession {
    fn is_ready(&self) -> bool {
        self.is_injection_ready()
    }

    fn injectable_dlls(&self) -> Vec<PathBuf> {
        let state = self.plugin_state.get_untracked();
        injection_plan(
            &state,
            self.builtin_agent.as_deref(),
            &self.plugins.with_untracked(Vec::clone),
        )
    }
}

pub(crate) fn section(
    controller: &PluginsSession,
    game_proxy: &GameProxyAccess,
    active: impl Fn() -> bool + Copy + 'static,
) -> View {
    let sync = controller.clone();
    effect(move || {
        let on_page = active();
        let app_active = lifecycle() == Lifecycle::Active;
        let enabled = sync.is_injection_enabled();
        if on_page && app_active && enabled {
            sync.refresh();
        }
    });

    let manage_check = controller.clone();
    let manage_controller = controller.clone();
    let dialog_controller = controller.clone();
    let acquire_controller = controller.clone();
    let status = controller.status_message;

    view()
        .w_full()
        .min_w(px(0.0))
        .gap_3()
        .child(risk_card(controller))
        .child(builtin_agent_card(controller, game_proxy))
        .child(
            text(move || status.get())
                .w_full()
                .min_w(px(0.0))
                .text_size(px(13.0))
                .text_color(DANGER_INK)
                .style_when(move || status.get().is_empty(), Styled::hidden),
        )
        .child(when(
            move || manage_check.is_injection_enabled(),
            move || management_area(manage_controller.clone()),
        ))
        .child(when(
            move || dialog_controller.confirming_enable.get(),
            move || confirm_dialog(dialog_controller.clone()),
        ))
        .child(when(
            move || acquire_controller.acquiring.get(),
            move || get_plugins_dialog(acquire_controller.clone()),
        ))
}

fn risk_card(controller: &PluginsSession) -> View {
    let checked_controller = controller.clone();
    let toggle_controller = controller.clone();
    let (switch_view, switch_handle) = toggle_switch(
        "plugins-injection-switch",
        "启用注入",
        move || checked_controller.is_injection_enabled(),
        move || toggle_controller.toggle_master(),
    );
    controller.master_switch_handle.set(switch_handle);

    let badge = view()
        .px(px(9.0))
        .py(px(3.0))
        .rounded_full()
        .bg(RISK_BADGE_BG)
        .flex_shrink_0()
        .child(
            text("风险提示")
                .text_size(px(11.5))
                .font_weight(FontWeight::BOLD)
                .text_color(RISK_BADGE_INK),
        );

    let notice = view()
        .flex_1()
        .min_w(px(160.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(10.0))
        .child(badge)
        .child(
            text(
                "在游戏启动时注入插件需管理员权限，可能存在反作弊拦截或账号封禁风险，请谨慎开启。",
            )
            .flex_1()
            .min_w(px(120.0))
            .text_size(px(13.0))
            .text_color(RISK_INK),
        );

    let switch_group = view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .flex_shrink_0()
        .child(
            text("启用注入")
                .text_size(px(13.5))
                .font_weight(FontWeight::BOLD)
                .text_color(INK),
        )
        .child(switch_view);

    view()
        .test_id("plugins-risk-card")
        .w_full()
        .min_w(px(0.0))
        .px(px(16.0))
        .py(px(14.0))
        .rounded(px(11.0))
        .bg(RISK_BG)
        .border_1()
        .border_color(RISK_BORDER)
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .child(notice)
        .child(switch_group)
}

#[expect(
    clippy::too_many_lines,
    reason = "one built-in entry keeps its badges, status lines, guidance, and switch together"
)]
fn builtin_agent_card(controller: &PluginsSession, game_proxy: &GameProxyAccess) -> View {
    let checked = controller.clone();
    let toggled = controller.clone();
    let (switch, _) = toggle_switch(
        &format!("plugin-toggle-{BUILTIN_AGENT_DIR}"),
        format!("启用插件：{BUILTIN_AGENT_NAME}"),
        move || checked.is_builtin_agent_enabled(),
        move || toggled.toggle_plugin(BUILTIN_AGENT_DIR),
    );

    let enabled = controller.clone();
    let master_off = controller.clone();
    let agent_off = controller.clone();
    let status = game_proxy.clone();
    let detail = game_proxy.clone();

    let builtin_badge = view()
        .px(px(8.0))
        .py(px(2.0))
        .rounded_full()
        .bg(ACCENT)
        .flex_shrink_0()
        .child(
            text("内置")
                .test_id("plugins-builtin-agent-badge")
                .text_size(px(11.5))
                .font_weight(FontWeight::BOLD)
                .text_color(white()),
        );
    let version_badge = view()
        .px(px(8.0))
        .py(px(2.0))
        .rounded_full()
        .bg(VERSION_BG)
        .flex_shrink_0()
        .child(
            text(format!("v{AGENT_VERSION} · 协议 {AGENT_PROTOCOL_VERSION}"))
                .test_id("plugins-builtin-agent-version")
                .text_size(px(11.5))
                .font_weight(FontWeight::BOLD)
                .text_color(MUTED_INK),
        );

    view()
        .test_id("plugins-builtin-agent")
        .w_full()
        .min_w(px(0.0))
        .px(px(16.0))
        .py(px(14.0))
        .rounded(px(11.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .flex_col()
        .gap_1()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    text(BUILTIN_AGENT_NAME)
                        .test_id("plugins-builtin-agent-name")
                        .min_w(px(0.0))
                        .text_size(px(15.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(INK),
                )
                .child(builtin_badge)
                .child(version_badge)
                .child(
                    text("随启动器更新")
                        .test_id("plugins-builtin-agent-update")
                        .text_size(px(11.5))
                        .text_color(MUTED_INK),
                )
                .child(view().flex_1().min_w(px(0.0)))
                .child(switch),
        )
        .child(
            text(
                "随启动器分发的第一方游戏内代理，只执行角色与圣遗物读取及穿戴命令；内置条目不可卸载。",
            )
            .w_full()
            .min_w(px(0.0))
            .text_size(px(13.0))
            .text_color(MUTED_INK),
        )
        .child(
            view()
                .test_id("plugins-builtin-agent-enabled")
                .child(text(move || {
                    if !enabled.is_injection_enabled() {
                        "未启用 · 注入总开关已关闭"
                    } else if !enabled.is_builtin_agent_enabled() {
                        "未启用 · 代理已停用"
                    } else {
                        "已启用"
                    }
                }))
                .text_size(px(12.5))
                .font_weight(FontWeight::BOLD)
                .text_color(INK),
        )
        .child(
            view()
                .test_id("plugins-builtin-agent-proxy-status")
                .child(text(move || format!("代理状态：{}", status.status().label())))
                .text_size(px(12.5))
                .text_color(MUTED_INK),
        )
        .child(
            view()
                .test_id("plugins-builtin-agent-proxy-detail")
                .child(text(move || detail.status().detail()))
                .w_full()
                .min_w(px(0.0))
                .text_size(px(11.5))
                .text_color(MUTED_INK),
        )
        .child(when(
            move || !master_off.is_injection_enabled(),
            move || {
                view()
                    .test_id("plugins-builtin-agent-guide")
                    .child(text(
                        "请开启上方「启用注入」并重启游戏；关闭注入或停用本条目时，代理不会加载。",
                    ))
                    .w_full()
                    .min_w(px(0.0))
                    .text_size(px(12.0))
                    .text_color(RISK_INK)
            },
        ))
        .child(when(
            move || {
                agent_off.is_injection_enabled() && !agent_off.is_builtin_agent_enabled()
            },
            move || {
                view()
                    .test_id("plugins-builtin-agent-guide")
                    .child(text(
                        "代理已停用；重新开启上方开关并重启游戏后，代理才会随游戏加载。",
                    ))
                    .w_full()
                    .min_w(px(0.0))
                    .text_size(px(12.0))
                    .text_color(RISK_INK)
            },
        ))
}

fn management_area(controller: PluginsSession) -> View {
    let folder_controller = controller.clone();
    let open_folder_btn = toolbar_button(
        "plugins-open-folder",
        "打开文件夹",
        "打开文件夹",
        move || {
            folder_controller.open_folder();
        },
    );

    let get_controller = controller.clone();
    let (get_btn, get_handle) = toolbar_primary_button_with_handle(
        "plugins-get",
        "获取插件",
        "获取插件",
        move |_| get_controller.open_get_plugins(),
    );
    controller.get_handle.set(get_handle);

    let toolbar = view()
        .test_id("plugins-toolbar")
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(get_btn)
        .child(open_folder_btn);

    let list_controller = controller;
    let list = view()
        .test_id("plugins-list")
        .w_full()
        .min_w(px(0.0))
        .gap(px(10.0))
        .child(dynamic(move || {
            let items = list_controller.plugins.get();
            if items.is_empty() {
                vec![empty_state_card().into_element()]
            } else {
                items
                    .into_iter()
                    .map(|meta| plugin_card(&list_controller, &meta).into_element())
                    .collect()
            }
        }));

    view()
        .test_id("plugins-management-area")
        .w_full()
        .min_w(px(0.0))
        .gap_3()
        .child(toolbar)
        .child(list)
}

fn empty_state_card() -> View {
    view()
        .test_id("plugins-empty-state")
        .w_full()
        .min_w(px(0.0))
        .px(px(16.0))
        .py(px(14.0))
        .rounded(px(11.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .gap_1()
        .child(
            text("暂未发现游戏插件")
                .text_size(px(15.0))
                .font_weight(FontWeight::BOLD)
                .text_color(INK),
        )
        .child(
            text("点击「获取插件」下载或导入压缩包，或将游戏插件放入 Plugins 目录即可自动识别。")
                .w_full()
                .min_w(px(0.0))
                .text_size(px(13.0))
                .text_color(MUTED_INK),
        )
}

fn plugin_card(controller: &PluginsSession, meta: &PluginMeta) -> View {
    let dir_name = meta.dir_name.clone();
    let toggle_dir = dir_name.clone();
    let toggle_plugin_dir = dir_name.clone();
    let delete_dir = dir_name.clone();
    let settings_dir = dir_name.clone();

    let checked_controller = controller.clone();
    let toggle_controller = controller.clone();
    let toggle_id = format!("plugin-toggle-{dir_name}");
    let (switch_view, _) = toggle_switch(
        &toggle_id,
        format!("启用插件：{}", meta.name),
        move || checked_controller.is_plugin_enabled(&toggle_dir),
        move || toggle_controller.toggle_plugin(&toggle_plugin_dir),
    );

    let delete_id = format!("plugin-delete-{}", meta.dir_name);
    let delete_label = format!("删除插件：{}", meta.name);
    let delete_controller = controller.clone();
    let delete_btn = card_button(&delete_id, "删除", delete_label, true, move || {
        delete_controller.delete_plugin(&delete_dir);
    });

    let button_open = controller.settings_open;
    let button_dir = dir_name.clone();
    let settings_controller = controller.clone();
    let settings_btn = plugin_settings_button(
        &format!("plugin-settings-toggle-{dir_name}"),
        "插件设置",
        move || button_open.get().contains(&button_dir),
        move || settings_controller.toggle_plugin_settings(&settings_dir),
    );

    let panel_open = controller.settings_open;
    let panel_open_dir = dir_name.clone();
    let panel_controller = controller.clone();
    let panel_content_dir = dir_name.clone();
    let panel_content = dynamic(move || {
        let _ = panel_controller.settings_revision.get();
        panel_controller
            .plugin_settings_panel(&panel_content_dir)
            .map_or_else(view, |panel| {
                settings_panel(&panel_controller, &panel_content_dir, &panel)
            })
    });

    let header = view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .child(plugin_info(meta))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .flex_shrink_0()
                .child(settings_btn)
                .child(delete_btn)
                .child(switch_view),
        );

    let card_id = format!("plugin-card-{}", meta.dir_name);
    view()
        .test_id(&card_id)
        .w_full()
        .min_w(px(0.0))
        .px(px(16.0))
        .py(px(14.0))
        .rounded(px(11.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .flex_col()
        .child(header)
        .child(
            collapsible()
                .open(move || panel_open.get().contains(&panel_open_dir))
                .content(panel_content)
                .w_full()
                .min_w(px(0.0)),
        )
}

fn plugin_info(meta: &PluginMeta) -> View {
    let mut title_row = view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            text(meta.name.clone())
                .min_w(px(0.0))
                .text_size(px(15.0))
                .font_weight(FontWeight::BOLD)
                .text_color(INK),
        );
    if let Some(version) = &meta.version {
        title_row = title_row.child(
            view()
                .px(px(8.0))
                .py(px(2.0))
                .rounded_full()
                .bg(VERSION_BG)
                .child(
                    text(version.clone())
                        .text_size(px(11.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(MUTED_INK),
                ),
        );
    }
    if let Some(developer) = &meta.developer {
        title_row = title_row.child(
            text(developer.clone())
                .min_w(px(0.0))
                .text_size(px(12.5))
                .text_color(MUTED_INK),
        );
    }

    let mut info = view().flex_1().min_w(px(160.0)).gap_1().child(title_row);
    if let Some(description) = &meta.description {
        info = info.child(
            text(description.clone())
                .w_full()
                .min_w(px(0.0))
                .text_size(px(13.0))
                .text_color(MUTED_INK),
        );
    }
    info
}

fn plugin_settings_button(
    test_id: &str,
    label: &str,
    expanded: impl Fn() -> bool + 'static,
    action: impl Fn() + 'static,
) -> View {
    let expanded: Rc<dyn Fn() -> bool> = Rc::new(expanded);
    let expanded_state = expanded.clone();
    let expanded_bg = expanded.clone();
    let expanded_border = expanded.clone();
    let expanded_label = expanded.clone();
    let collapsed_label = expanded.clone();
    let frame = view()
        .test_id(test_id)
        .h(px(32.0))
        .px(px(11.0))
        .rounded(px(7.0))
        .flex_row()
        .items_center()
        .justify_center()
        .bg(move || if expanded_bg() { NAV_ACTIVE_BG } else { CARD })
        .border_1()
        .border_color(move || {
            if expanded_border() {
                NAV_ACTIVE_BG
            } else {
                BORDER
            }
        })
        .role(AccessibilityRole::Button)
        .label(label.to_owned())
        .accessibility_state(move || AccessibilityState {
            expanded: Some(expanded_state()),
            ..Default::default()
        })
        .child(when(
            move || expanded_label(),
            || {
                text("插件设置 ▴")
                    .text_size(px(12.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(NAV_ACTIVE_INK)
                    .min_w(px(0.0))
            },
        ))
        .child(when(
            move || !collapsed_label(),
            || {
                text("插件设置 ▾")
                    .text_size(px(12.5))
                    .text_color(INK)
                    .min_w(px(0.0))
            },
        ));
    register_button_with_handle(frame, move |_| action(), None).0
}

fn settings_panel(controller: &PluginsSession, dir: &str, panel: &SettingsPanel) -> View {
    let mut grid = view()
        .test_id(&format!("plugin-settings-grid-{dir}"))
        .w_full()
        .min_w(px(0.0))
        .grid()
        .grid_template_columns("repeat(auto-fit, minmax(320px, 1fr))")
        .gap(px(8.0));
    if panel.entries.is_empty() {
        grid = grid.child(
            text("暂无可调整的参数")
                .text_size(px(12.5))
                .text_color(MUTED_INK),
        );
    } else {
        for (index, entry) in panel.entries.iter().enumerate() {
            grid = grid.child(setting_cell(controller, dir, index, entry));
        }
    }
    let inner = view()
        .test_id(&format!("plugin-settings-panel-{dir}"))
        .w_full()
        .min_w(px(0.0))
        .p(px(10.0))
        .rounded(px(8.0))
        .bg(SURFACE)
        .border_1()
        .border_color(BORDER)
        .child(grid);
    view().w_full().min_w(px(0.0)).pt(px(12.0)).child(inner)
}

fn setting_cell(
    controller: &PluginsSession,
    dir: &str,
    index: usize,
    entry: &SettingControl,
) -> View {
    view()
        .test_id(&format!("plugin-setting-{dir}-{index}"))
        .w_full()
        .min_w(px(0.0))
        .min_h(px(36.0))
        .px(px(10.0))
        .rounded(px(6.0))
        .bg(CARD)
        .border_1()
        .border_color(BORDER)
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(setting_name(entry))
        .child(setting_control(controller, dir, index, entry))
}

fn setting_name(entry: &SettingControl) -> nsh_core::element::Text {
    text(entry.name.clone())
        .flex_1()
        .min_w(px(0.0))
        .text_size(px(12.5))
        .text_color(INK)
}

fn setting_accessibility_label(entry: &SettingControl) -> String {
    match &entry.description {
        Some(description) if !description.is_empty() => {
            format!("{}：{description}", entry.name)
        }
        _ => entry.name.clone(),
    }
}

fn setting_control(
    controller: &PluginsSession,
    dir: &str,
    index: usize,
    entry: &SettingControl,
) -> View {
    match &entry.kind {
        SettingKind::Bool => bool_setting_switch(controller, dir, index, entry),
        SettingKind::Integer => numeric_setting_input(controller, dir, index, entry, true),
        SettingKind::Number => numeric_setting_input(controller, dir, index, entry, false),
        SettingKind::Enum(options) => enum_setting_control(controller, dir, index, entry, options),
        SettingKind::Key => text_setting_input(controller, dir, index, entry, "如 F1、Space、Num0"),
        SettingKind::Text => text_setting_input(controller, dir, index, entry, "文本"),
    }
}

fn setting_field(
    input: nsh_core::element::Input,
    id: &str,
    label: String,
) -> nsh_core::element::Input {
    input
        .test_id(id)
        .label(label)
        .h(px(26.0))
        .w_full()
        .px(px(8.0))
        .rounded(px(5.0))
        .bg(SETTING_CELL_BG)
        .border_1()
        .border_color(SETTING_CELL_BORDER)
        .text_size(px(12.5))
}

fn text_setting_input(
    controller: &PluginsSession,
    dir: &str,
    index: usize,
    entry: &SettingControl,
    placeholder: &str,
) -> View {
    let value = entry.value;
    let change_controller = controller.clone();
    let change_dir = dir.to_owned();
    let change_section = entry.section.clone();
    let id = format!("plugin-setting-input-{dir}-{index}");
    view()
        .w(px(96.0))
        .min_w(px(0.0))
        .flex_shrink_0()
        .child(register_input(setting_field(
            input()
                .placeholder(placeholder)
                .value(move || value.get())
                .on_change(move |text: &str| {
                    change_controller.update_plugin_setting(&change_dir, &change_section, text);
                }),
            &id,
            setting_accessibility_label(entry),
        )))
}

fn numeric_setting_input(
    controller: &PluginsSession,
    dir: &str,
    index: usize,
    entry: &SettingControl,
    integer: bool,
) -> View {
    let value = entry.value;
    let change_controller = controller.clone();
    let change_dir = dir.to_owned();
    let change_section = entry.section.clone();
    let id = format!("plugin-setting-input-{dir}-{index}");
    view()
        .w(px(68.0))
        .min_w(px(0.0))
        .flex_shrink_0()
        .child(register_input(setting_field(
            input()
                .placeholder(if integer { "整数" } else { "数值" })
                .value(move || value.get())
                .on_change(move |text: &str| {
                    let next = if integer {
                        sanitize_integer(text)
                    } else {
                        sanitize_number(text)
                    };
                    value.set(next.clone());
                    let valid = if integer {
                        next.parse::<i64>().is_ok()
                    } else {
                        next.parse::<f64>().is_ok()
                    };
                    if valid {
                        change_controller.update_plugin_setting(
                            &change_dir,
                            &change_section,
                            &next,
                        );
                    }
                }),
            &id,
            setting_accessibility_label(entry),
        )))
}

fn bool_setting_switch(
    controller: &PluginsSession,
    dir: &str,
    index: usize,
    entry: &SettingControl,
) -> View {
    let value = entry.value;
    let checked = value;
    let change_controller = controller.clone();
    let change_dir = dir.to_owned();
    let change_section = entry.section.clone();
    let (view, _) = toggle_switch_sized(
        &format!("plugin-setting-switch-{dir}-{index}"),
        setting_accessibility_label(entry),
        move || bool_value(&checked.get()),
        move || {
            let next = bool_text(!bool_value(&value.get_untracked()));
            change_controller.update_plugin_setting(&change_dir, &change_section, next);
        },
        (36.0, 20.0, 2.0, 16.0),
    );
    view.flex_shrink_0()
}

fn enum_setting_control(
    controller: &PluginsSession,
    dir: &str,
    index: usize,
    entry: &SettingControl,
    options: &[EnumOption],
) -> View {
    let open = signal(false);
    view()
        .w(px(84.0))
        .min_w(px(0.0))
        .flex_shrink_0()
        .gap(px(4.0))
        .child(enum_trigger(dir, index, entry, options, open))
        .child(enum_option_list(
            controller,
            dir,
            index,
            &entry.section,
            options,
            entry.value,
            open,
        ))
}

fn enum_trigger(
    dir: &str,
    index: usize,
    entry: &SettingControl,
    options: &[EnumOption],
    open: Signal<bool>,
) -> View {
    let selected = entry.value;
    let trigger_open = open;
    let trigger_options = options.to_vec();
    let trigger = view()
        .test_id(&format!("plugin-setting-select-{dir}-{index}"))
        .w_full()
        .min_w(px(0.0))
        .h(px(26.0))
        .px(px(8.0))
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .rounded(px(5.0))
        .bg(SETTING_CELL_BG)
        .border_1()
        .border_color(SETTING_CELL_BORDER)
        .role(AccessibilityRole::Button)
        .label(setting_accessibility_label(entry))
        .accessibility_state(move || AccessibilityState {
            expanded: Some(trigger_open.get()),
            has_popup: true,
            ..Default::default()
        })
        .child(
            text(move || {
                let current = selected.get();
                trigger_options
                    .iter()
                    .find(|option| option.value == current)
                    .map_or_else(|| current.clone(), |option| option.label.clone())
            })
            .min_w(px(0.0))
            .text_size(px(12.5))
            .text_color(INK)
            .text_overflow(nsh_core::EllipsizeMode::Tail),
        )
        .child(
            text("▾")
                .text_size(px(11.0))
                .text_color(MUTED_INK)
                .flex_shrink_0(),
        );
    let press_open = open;
    register_button_with_handle(
        trigger,
        move |_| press_open.update(|open| *open = !*open),
        None,
    )
    .0
}

fn enum_option_list(
    controller: &PluginsSession,
    dir: &str,
    index: usize,
    section: &str,
    options: &[EnumOption],
    selected: Signal<String>,
    open: Signal<bool>,
) -> View {
    let list_controller = controller.clone();
    let list_dir = dir.to_owned();
    let list_section = section.to_owned();
    let list_options = options.to_vec();
    let option_id_prefix = format!("plugin-setting-option-{dir}-{index}-");
    let list = dynamic(move || {
        if !open.get() {
            return Vec::new();
        }
        list_options
            .iter()
            .enumerate()
            .map(|(option_index, option)| {
                let selected_value = option.value.clone();
                let row = view()
                    .test_id(&format!("{option_id_prefix}{option_index}"))
                    .w_full()
                    .min_w(px(0.0))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(6.0))
                    .bg(move || {
                        if selected.get() == selected_value {
                            VERSION_BG
                        } else {
                            CARD
                        }
                    })
                    .border_1()
                    .border_color(BORDER)
                    .role(AccessibilityRole::Button)
                    .label(option.label.clone())
                    .child(
                        text(option.label.clone())
                            .min_w(px(0.0))
                            .text_size(px(12.0))
                            .text_color(INK),
                    );
                let select_controller = list_controller.clone();
                let select_dir = list_dir.clone();
                let select_section = list_section.clone();
                let select_open = open;
                let option_value = option.value.clone();
                let (row, _) = register_button_with_handle(
                    row,
                    move |_| {
                        select_open.set(false);
                        select_controller.update_plugin_setting(
                            &select_dir,
                            &select_section,
                            &option_value,
                        );
                    },
                    None,
                );
                row.into_element()
            })
            .collect()
    });
    view().w_full().min_w(px(0.0)).child(list)
}

fn sanitize_integer(text: &str) -> String {
    let mut output = String::new();
    for character in text.chars() {
        if character.is_ascii_digit() || (character == '-' && output.is_empty()) {
            output.push(character);
        }
    }
    output
}

fn sanitize_number(text: &str) -> String {
    let mut output = String::new();
    let mut seen_dot = false;
    for character in text.chars() {
        match character {
            '-' if output.is_empty() => output.push('-'),
            '.' if !seen_dot => {
                seen_dot = true;
                output.push('.');
            }
            '0'..='9' => output.push(character),
            _ => {}
        }
    }
    output
}

fn confirm_dialog(controller: PluginsSession) -> nsh_core::element::Modal {
    with_modal_scope(controller.master_switch_handle.get_untracked(), move || {
        let escape_controller = controller.clone();
        on_key_with(
            "escape",
            KeyOptions {
                when: When::Always,
                ..KeyOptions::default()
            },
            move |_| escape_controller.cancel_enable(),
        );

        let cancel_controller = controller.clone();
        let (cancel_btn, cancel_handle) =
            dialog_button("plugins-confirm-cancel", "取消", false, move || {
                cancel_controller.cancel_enable();
            });
        restore_focus(cancel_handle);

        let accept_controller = controller.clone();
        let (accept_btn, _) =
            dialog_button("plugins-confirm-accept", "开启注入", true, move || {
                accept_controller.confirm_enable();
            });

        let backdrop_color = DIALOG_BACKDROP.opacity(0.45);
        let cancel_modal = controller;
        nsh_base::dialog()
            .test_id("plugins-confirm-dialog")
            .role(AccessibilityRole::AlertDialog)
            .label("开启插件注入？")
            .close_on_escape(true)
            .close_on_backdrop_press(false)
            .on_cancel(move || cancel_modal.cancel_enable())
            .flex_1()
            .w_full()
            .h_full()
            .bg(backdrop_color)
            .items_center()
            .justify_center()
            .p_4()
            .child(
                view()
                    .test_id("plugins-confirm-card")
                    .w_full()
                    .max_w(px(440.0))
                    .p(px(24.0))
                    .gap(px(14.0))
                    .rounded(px(12.0))
                    .bg(DIALOG_CARD)
                    .border_1()
                    .border_color(BORDER)
                    .child(
                        text("开启插件注入？")
                            .w_full()
                            .min_w(px(0.0))
                            .text_size(px(19.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(INK),
                    )
                    .child(
                        text("注入第三方插件需要管理员权限，可能触发反作弊检测或带来账号风险。确认在游戏启动时注入插件吗？")
                            .w_full()
                            .min_w(px(0.0))
                            .text_size(px(13.5))
                            .text_color(MUTED_INK),
                    )
                    .child(
                        view()
                            .w_full()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_end()
                            .gap(px(10.0))
                            .child(cancel_btn)
                            .child(accept_btn),
                    ),
            )
    })
}

fn get_plugins_dialog(controller: PluginsSession) -> nsh_core::element::Modal {
    with_modal_scope(controller.get_handle.get_untracked(), move || {
        let escape_controller = controller.clone();
        on_key_with(
            "escape",
            KeyOptions {
                when: When::Always,
                ..KeyOptions::default()
            },
            move |_| escape_controller.close_get_plugins(),
        );

        let close_controller = controller.clone();
        let (close_btn, close_handle) =
            dialog_button("plugins-get-close", "关闭", false, move || {
                close_controller.close_get_plugins();
            });
        restore_focus(close_handle);

        let catalog_controller = controller.clone();
        let url_controller = controller.clone();
        let local_controller = controller.clone();
        let status_controller = controller;

        let backdrop_color = DIALOG_BACKDROP.opacity(0.45);
        let cancel_modal = status_controller.clone();
        nsh_base::dialog()
            .test_id("plugins-get-dialog")
            .role(AccessibilityRole::AlertDialog)
            .label("获取插件")
            .close_on_escape(true)
            .close_on_backdrop_press(false)
            .on_cancel(move || cancel_modal.close_get_plugins())
            .flex_1()
            .w_full()
            .h_full()
            .bg(backdrop_color)
            .items_center()
            .justify_center()
            .p_4()
            .child(
                view()
                    .test_id("plugins-get-card")
                    .w_full()
                    .max_w(px(560.0))
                    .p(px(24.0))
                    .gap(px(14.0))
                    .rounded(px(12.0))
                    .bg(DIALOG_CARD)
                    .border_1()
                    .border_color(BORDER)
                    .child(
                        text("获取插件")
                            .w_full()
                            .min_w(px(0.0))
                            .text_size(px(19.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(INK),
                    )
                    .child(
                        text("从预置插件仓库下载，或通过直链与本地压缩包导入游戏插件。")
                            .w_full()
                            .min_w(px(0.0))
                            .text_size(px(13.0))
                            .text_color(MUTED_INK),
                    )
                    .child(catalog_area(&catalog_controller))
                    .child(direct_link_area(&url_controller))
                    .child(local_import_area(&local_controller))
                    .child(acquire_status(&status_controller))
                    .child(
                        view()
                            .w_full()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_end()
                            .gap(px(10.0))
                            .child(close_btn),
                    ),
            )
    })
}

fn catalog_area(controller: &PluginsSession) -> View {
    let retry_controller = controller.clone();
    let title = view().w_full().min_w(px(0.0)).child(
        text("预置插件仓库")
            .text_size(px(14.0))
            .font_weight(FontWeight::BOLD)
            .text_color(INK),
    );
    view()
        .test_id("plugins-catalog-area")
        .w_full()
        .min_w(px(0.0))
        .gap(px(6.0))
        .child(title)
        .child(dynamic(move || {
            let state = retry_controller.catalog.get();
            match state {
                CatalogState::Loading => vec![
                    text("正在获取插件仓库…")
                        .text_size(px(13.0))
                        .text_color(MUTED_INK)
                        .into_element(),
                ],
                CatalogState::Failed(error) => {
                    let reload_controller = retry_controller.clone();
                    vec![
                        text(format!("获取插件仓库失败：{error}"))
                            .w_full()
                            .min_w(px(0.0))
                            .text_size(px(13.0))
                            .text_color(DANGER_INK)
                            .into_element(),
                        dialog_button("plugins-catalog-retry", "重新获取", false, move || {
                            reload_controller.load_catalog();
                        })
                        .0
                        .into_element(),
                    ]
                }
                CatalogState::Assets(assets) if assets.is_empty() => vec![
                    text("预置插件仓库暂无可用压缩包")
                        .text_size(px(13.0))
                        .text_color(MUTED_INK)
                        .into_element(),
                ],
                CatalogState::Assets(assets) => assets
                    .into_iter()
                    .enumerate()
                    .map(|(index, asset)| {
                        catalog_asset_row(&retry_controller, index, asset).into_element()
                    })
                    .collect(),
            }
        }))
}

fn catalog_asset_row(controller: &PluginsSession, index: usize, asset: PluginAsset) -> View {
    let name = asset.name.clone();
    let install_controller = controller.clone();
    let install_id = format!("plugins-asset-install-{index}");
    let (install_btn, _) = dialog_button(&install_id, "下载安装", false, move || {
        install_controller.install_catalog_asset(&asset);
    });
    let row_id = format!("plugins-asset-{index}");
    view()
        .test_id(&row_id)
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            text(name)
                .min_w(px(0.0))
                .text_size(px(13.5))
                .text_color(INK),
        )
        .child(install_btn)
}

fn direct_link_area(controller: &PluginsSession) -> View {
    let value_controller = controller.clone();
    let install_controller = controller.clone();
    let (install_btn, _) = dialog_button(
        "plugins-url-install",
        "安装直链压缩包",
        false,
        move || {
            install_controller.install_from_url();
        },
    );
    let url = controller.acquire_url;
    view()
        .test_id("plugins-url-area")
        .w_full()
        .min_w(px(0.0))
        .gap(px(6.0))
        .child(
            text("直链导入")
                .text_size(px(14.0))
                .font_weight(FontWeight::BOLD)
                .text_color(INK),
        )
        .child(register_input(
            input()
                .test_id("plugins-url-input")
                .label("插件压缩包直链或本地路径")
                .placeholder("https://…/plugin.zip 或本地 .zip 路径")
                .h_10()
                .px_3()
                .bg(DIALOG_CARD)
                .value(move || url.get())
                .on_change(move |value: &str| value_controller.acquire_url.set(value.to_owned())),
        ))
        .child(install_btn)
}

fn local_import_area(controller: &PluginsSession) -> View {
    let value_controller = controller.clone();
    let install_controller = controller.clone();
    let pick_controller = controller.clone();
    let (install_btn, _) = dialog_button(
        "plugins-local-install",
        "安装本地压缩包",
        false,
        move || {
            install_controller.install_from_local();
        },
    );
    let (pick_btn, _) = dialog_button(
        "plugins-local-pick",
        "选择 ZIP 文件",
        false,
        move || {
            pick_controller.pick_local_archive();
        },
    );
    let local = controller.acquire_local;
    view()
        .test_id("plugins-local-area")
        .w_full()
        .min_w(px(0.0))
        .gap(px(6.0))
        .child(
            text("本地导入")
                .text_size(px(14.0))
                .font_weight(FontWeight::BOLD)
                .text_color(INK),
        )
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    register_input(
                        input()
                            .test_id("plugins-local-input")
                            .label("本地插件压缩包路径")
                            .placeholder("本地 .zip 压缩包路径")
                            .h_10()
                            .px_3()
                            .bg(DIALOG_CARD)
                            .value(move || local.get())
                            .on_change(move |value: &str| {
                                value_controller.acquire_local.set(value.to_owned());
                            }),
                    )
                    .flex_1()
                    .min_w(px(160.0)),
                )
                .child(pick_btn),
        )
        .child(install_btn)
}

fn acquire_status(controller: &PluginsSession) -> View {
    let notice = controller.acquire_notice;
    let busy = controller.acquire_busy;
    view()
        .test_id("plugins-get-status")
        .w_full()
        .min_w(px(0.0))
        .gap(px(4.0))
        .child(when(
            move || busy.get(),
            move || {
                text("正在处理，请稍候…")
                    .test_id("plugins-get-busy")
                    .text_size(px(13.0))
                    .text_color(MUTED_INK)
            },
        ))
        .child(
            text(move || notice.get())
                .test_id("plugins-get-notice")
                .w_full()
                .min_w(px(0.0))
                .text_size(px(13.0))
                .text_color(INK)
                .style_when(move || notice.get().is_empty(), Styled::hidden),
        )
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
pub(super) fn zip_stem(name: &str) -> Option<String> {
    if !name.to_ascii_lowercase().ends_with(".zip") {
        return None;
    }
    let stem = name[..name.len() - 4].to_owned();
    (!stem.is_empty()).then_some(stem)
}

/// Decodes `%XX` escapes in a URL path segment.
pub(super) fn percent_decode(value: &str) -> Option<String> {
    if !value.contains('%') {
        return Some(value.to_owned());
    }
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok()?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

fn card_button(
    test_id: &str,
    visible_label: impl Into<String>,
    accessibility_label: impl Into<String>,
    destructive: bool,
    action: impl Fn() + 'static,
) -> View {
    card_button_with_handle(
        test_id,
        visible_label,
        accessibility_label,
        destructive,
        move |_| action(),
    )
    .0
}

fn card_button_with_handle(
    test_id: &str,
    visible_label: impl Into<String>,
    accessibility_label: impl Into<String>,
    destructive: bool,
    action: impl Fn(Option<FocusHandle>) + 'static,
) -> (View, Option<FocusHandle>) {
    let frame = view()
        .test_id(test_id)
        .h(px(32.0))
        .px(px(11.0))
        .rounded(px(7.0))
        .flex_row()
        .items_center()
        .justify_center()
        .bg(CARD)
        .border_1()
        .border_color(if destructive { DANGER_BORDER } else { BORDER })
        .role(AccessibilityRole::Button)
        .label(accessibility_label.into())
        .child(
            text(visible_label.into())
                .text_size(px(12.5))
                .text_color(if destructive { DANGER_INK } else { INK })
                .min_w(px(0.0)),
        );
    register_button_with_handle(frame, action, None)
}

fn toolbar_button(
    test_id: &str,
    visible_label: impl Into<String>,
    accessibility_label: impl Into<String>,
    action: impl Fn() + 'static,
) -> View {
    toolbar_button_with_handle(
        test_id,
        visible_label,
        accessibility_label,
        false,
        move |_| action(),
    )
    .0
}

fn toolbar_primary_button_with_handle(
    test_id: &str,
    visible_label: impl Into<String>,
    accessibility_label: impl Into<String>,
    action: impl Fn(Option<FocusHandle>) + 'static,
) -> (View, Option<FocusHandle>) {
    toolbar_button_with_handle(test_id, visible_label, accessibility_label, true, action)
}

fn toolbar_button_with_handle(
    test_id: &str,
    visible_label: impl Into<String>,
    accessibility_label: impl Into<String>,
    primary: bool,
    action: impl Fn(Option<FocusHandle>) + 'static,
) -> (View, Option<FocusHandle>) {
    let mut frame = view()
        .test_id(test_id)
        .h(px(36.0))
        .px(px(15.0))
        .rounded(px(7.0))
        .flex_row()
        .items_center()
        .justify_center()
        .bg(if primary { ACCENT } else { CARD })
        .role(AccessibilityRole::Button)
        .label(accessibility_label.into())
        .child(
            text(visible_label.into())
                .text_size(px(13.5))
                .font_weight(if primary {
                    FontWeight::BOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if primary { PRIMARY_INK } else { INK })
                .min_w(px(0.0)),
        );
    if !primary {
        frame = frame.border_1().border_color(BORDER);
    }
    register_button_with_handle(frame, action, None)
}

fn dialog_button(
    test_id: &str,
    label: impl Into<String>,
    destructive: bool,
    action: impl Fn() + 'static,
) -> (View, Option<FocusHandle>) {
    let label = label.into();
    let bg = if destructive {
        DANGER_BTN_BG
    } else {
        DIALOG_CARD
    };
    let ink = if destructive { DANGER_BTN_INK } else { INK };
    let mut frame = view()
        .test_id(test_id)
        .px(px(16.0))
        .py(px(7.0))
        .rounded(px(7.0))
        .bg(bg)
        .role(AccessibilityRole::Button)
        .label(label.clone())
        .child(
            text(label)
                .text_size(px(13.5))
                .font_weight(FontWeight::BOLD)
                .text_color(ink)
                .min_w(px(0.0)),
        );
    if !destructive {
        frame = frame.border_1().border_color(BORDER);
    }
    register_button_with_handle(frame, move |_| action(), None)
}

#[cfg(test)]
mod tests {
    use super::{
        BUILTIN_AGENT_DIR, Path, PathBuf, PluginMeta, PluginState, injection_plan, injection_ready,
        sanitize_integer, sanitize_number,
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
    fn numeric_inputs_keep_only_their_own_characters() {
        assert_eq!(sanitize_integer("-12x3"), "-123");
        assert_eq!(sanitize_integer("12-3"), "123");
        assert_eq!(sanitize_number("-1.2.3x"), "-1.23");
        assert_eq!(sanitize_number("4"), "4");
        assert_eq!(sanitize_integer(""), "");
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
