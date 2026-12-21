//! Plugin management page UI, acquisition dialog, and local plugin controls.

pub(crate) use genshin_go_core::plugins::*;

#[cfg(test)]
#[path = "plugins/tests.rs"]
mod ui_tests;

mod bridge;
pub use bridge::NativePlugins;
pub(crate) use bridge::{PluginsBridge, mount_notifications};

use crate::error_text::{Notice, danger, notice_banner_with_id, status_notice_with_id};
use crate::game_proxy::{
    AGENT_VERSION, BUILTIN_AGENT_DIR, BUILTIN_AGENT_NAME, DisabledReason, GameProxyAccess,
    GameProxyStatus,
};
use crate::launcher::DesktopHost;
use crate::local_db::LocalDb;
use config::{EnumOption, PluginSettings, SettingKind, bool_text, bool_value};
use genshin_go_ui::components::{
    BadgeTone, ConfirmDialogProps, IconSize, InputSize, InputWidth, StyledInputProps,
    StyledTooltipProps, SwitchSize, action_button_with, action_row, card_surface,
    confirm_dialog as shared_confirm_dialog, danger_button_with, empty_state, focusable_button,
    icon_svg, path_input, pill_badge, pill_badge_with_text_id, primary_button,
    primary_focusable_button, styled_input_sized_with, styled_tooltip, toggle_switch,
    toggle_switch_sized, toggle_switch_with,
};
use genshin_go_ui::icons;
use genshin_go_ui::keyboard::{
    FocusHandle, register_button_with_handle, restore_focus, with_modal_scope,
};
use genshin_go_ui::tokens::{
    BORDER, CARD, DANGER_BORDER, DANGER_INK, DIALOG_BACKDROP, DIALOG_SURFACE, INK, NAV_ACTIVE_BG,
    NAV_ACTIVE_INK, SUBTLE_BADGE_BG, SUBTLE_CELL_BG, SUBTLE_CELL_BORDER, SURFACE, WARNING_BG,
    WARNING_BORDER, WARNING_INK,
};
use genshin_go_ui::typography::{
    body_text, card_heading, control_text, item_title, meta_text, muted_text,
};
use nsh_base::collapsible;
use nsh_core::element::{KeyOptions, on_key_with, pick_paths};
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
    confirming_enable: Signal<bool>,
    confirming_delete: Signal<Option<PluginMeta>>,
    delete_handle: Signal<Option<FocusHandle>>,
    status_message: Signal<Option<Notice>>,
    master_switch_handle: Signal<Option<FocusHandle>>,
    acquiring: Signal<bool>,
    catalog: Signal<CatalogState>,
    acquire_url: Signal<String>,
    acquire_local: Signal<String>,
    acquire_busy: Signal<bool>,
    acquire_notice: Signal<Option<Notice>>,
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
            confirming_delete: signal(None),
            delete_handle: signal(None),
            status_message: signal((!initial_error.is_empty()).then(|| danger(initial_error))),
            master_switch_handle: signal(None),
            acquiring: signal(false),
            catalog: signal(CatalogState::Loading),
            acquire_url: signal(String::new()),
            acquire_local: signal(String::new()),
            acquire_busy: signal(false),
            acquire_notice: signal(None),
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
            if !self.plugins.get_untracked().is_empty() {
                self.plugins.set(Vec::new());
            }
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
        if !self.plugin_state.get_untracked().injection_enabled {
            if !self.plugins.get_untracked().is_empty() {
                self.plugins.set(Vec::new());
            }
            self.clear_plugin_settings();
            return;
        }
        let Some(root) = self.plugins_root.as_deref() else {
            self.status_message
                .set(Some(Notice::danger("当前环境不可管理本机插件目录")));
            return;
        };
        match store::discover_plugins(root) {
            Ok(discovered) => {
                self.prune_plugin_settings(&discovered);
                if self.plugins.get_untracked() != discovered {
                    self.plugins.set(discovered);
                }
                if self.status_message.get_untracked().is_some() {
                    self.status_message.set(None);
                }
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
            self.status_message.set(None);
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

    fn request_delete_plugin(&self, meta: PluginMeta) {
        if self.confirming_delete.get_untracked().is_some() {
            return;
        }
        self.confirming_delete.set(Some(meta));
    }

    fn cancel_delete_plugin(&self) {
        if self.confirming_delete.get_untracked().is_some() {
            self.confirming_delete.set(None);
        }
    }

    fn confirm_delete_plugin(&self) {
        let Some(meta) = self.confirming_delete.get_untracked() else {
            return;
        };
        self.confirming_delete.set(None);
        self.delete_plugin(&meta.dir_name);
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
            self.acquire_notice.set(Some(Notice::warning(
                "请输入插件压缩包的 http(s) 直链或本地路径",
            )));
            return;
        }
        let hint = archive_name_hint(&source);
        self.install_from_source(&source, hint);
    }

    fn install_from_local(&self) {
        let source = self.acquire_local.get_untracked();
        let source = source.trim().to_owned();
        if source.is_empty() {
            self.acquire_notice
                .set(Some(Notice::warning("请输入或选择本地插件压缩包")));
            return;
        }
        if !Path::new(&source).is_file() {
            self.acquire_notice.set(Some(Notice::warning(format!(
                "未找到本地压缩包文件：{source}"
            ))));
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
            .set(Some(Notice::info(format!("正在获取并安装「{source}」…"))));
        let source = source.to_owned();
        let session = self.clone();
        self.owner.run(move || {
            spawn(async move {
                #[cfg(target_os = "windows")]
                let download = remote::download_archive(source).await;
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
                self.acquire_notice.set(Some(Notice::success(message)));
                self.refresh();
            }
            Err(error) => {
                self.acquire_notice.set(Some(danger(error)));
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
    let delete_dialog_controller = controller.clone();
    let delete_dialog_check = controller.clone();
    let acquire_controller = controller.clone();
    let status = controller.status_message;

    view()
        .w_full()
        .min_w(px(0.0))
        .gap_3()
        .child(risk_card(controller))
        .child(builtin_agent_card(controller, game_proxy))
        .child(dynamic(move || {
            status
                .get()
                .as_ref()
                .map(|notice| notice_banner_with_id("plugins-status", notice))
        }))
        .child(when(
            move || manage_check.is_injection_enabled(),
            move || management_area(manage_controller.clone()),
        ))
        .child(when(
            move || dialog_controller.confirming_enable.get(),
            move || confirm_dialog(&dialog_controller),
        ))
        .child(when(
            move || delete_dialog_check.confirming_delete.get().is_some(),
            move || delete_confirm_dialog(&delete_dialog_controller),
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

    let badge = pill_badge("风险提示", BadgeTone::Warning);

    let notice = view()
        .flex_1()
        .min_w(px(160.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .child(badge)
        .child(
            body_text(
                "在游戏启动时注入插件需管理员权限，可能存在反作弊拦截或账号封禁风险，请谨慎开启。",
            )
            .flex_1()
            .min_w(px(120.0))
            .text_color(WARNING_INK),
        );

    let switch_group = view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .flex_shrink_0()
        .child(control_text("启用注入").text_color(INK))
        .child(switch_view);

    view()
        .test_id("plugins-risk-card")
        .w_full()
        .min_w(px(0.0))
        .px(px(16.0))
        .py(px(12.0))
        .rounded(px(6.0))
        .bg(WARNING_BG)
        .border_1()
        .border_color(WARNING_BORDER)
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .child(notice)
        .child(switch_group)
}

fn builtin_agent_status_text(status: &GameProxyStatus) -> &'static str {
    match status {
        GameProxyStatus::InjectionDisabled(DisabledReason::MasterOff) => {
            "注入总开关已关闭，代理未加载"
        }
        GameProxyStatus::InjectionDisabled(DisabledReason::AgentStopped) => {
            "代理已停用，未随游戏加载"
        }
        GameProxyStatus::GameNotRunning => "已启用，启动游戏后自动连接",
        GameProxyStatus::Disconnected => "已启用，等待游戏内代理连接",
        GameProxyStatus::Connected(_) => "已启用，游戏内代理已连接",
        GameProxyStatus::VersionMismatch(_) => "已启用，代理版本不匹配",
    }
}

fn builtin_agent_card(controller: &PluginsSession, game_proxy: &GameProxyAccess) -> View {
    let checked = controller.clone();
    let toggled = controller.clone();
    let switch_enabled = controller.clone();
    let (switch, _) = toggle_switch_with(
        &format!("plugin-toggle-{BUILTIN_AGENT_DIR}"),
        format!("启用插件：{BUILTIN_AGENT_NAME}"),
        move || checked.is_builtin_agent_enabled(),
        move || toggled.toggle_plugin(BUILTIN_AGENT_DIR),
        move || switch_enabled.is_injection_enabled(),
    );

    let status_proxy = game_proxy.clone();
    let guide_controller = controller.clone();

    let builtin_badge =
        pill_badge_with_text_id("plugins-builtin-agent-badge", "内置", BadgeTone::Accent);
    let version_text = format!("v{AGENT_VERSION}");

    card_surface()
        .test_id("plugins-builtin-agent")
        .px(px(16.0))
        .py(px(12.0))
        .flex_col()
        .gap_1()
        .child(
            view()
                .test_id("plugins-builtin-agent-header")
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    card_heading(BUILTIN_AGENT_NAME)
                        .test_id("plugins-builtin-agent-name")
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .tooltip(styled_tooltip(
                            StyledTooltipProps::new(Placement::Top),
                            BUILTIN_AGENT_NAME,
                        )),
                )
                .child(view().flex_shrink_0().child(switch)),
        )
        .child(
            view()
                .test_id("plugins-builtin-agent-meta")
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(builtin_badge)
                .child(
                    meta_text(version_text)
                        .test_id("plugins-builtin-agent-version")
                        .tabular_nums(),
                ),
        )
        .child(
            view()
                .test_id("plugins-builtin-agent-status")
                .w_full()
                .min_w(px(0.0))
                .child(
                    body_text(move || builtin_agent_status_text(&status_proxy.status()))
                        .text_color(INK),
                ),
        )
        .child(
            muted_text("随启动器分发的游戏内代理，只执行角色与圣遗物读取及穿戴命令，不可卸载。")
                .test_id("plugins-builtin-agent-description")
                .w_full()
                .min_w(px(0.0)),
        )
        .child(when(
            move || !guide_controller.is_injection_enabled(),
            move || {
                view()
                    .test_id("plugins-builtin-agent-guide")
                    .child(
                        meta_text("开启上方「启用注入」并重启游戏后，代理才会加载。")
                            .text_color(WARNING_INK),
                    )
                    .w_full()
                    .min_w(px(0.0))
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
    let get_handle = controller.get_handle;
    let get_btn = dynamic(move || {
        let primary = !get_controller.plugins.get().is_empty();
        let action_controller = get_controller.clone();
        let (frame, handle) = toolbar_button_with_handle(
            "plugins-get",
            "获取插件",
            "获取插件",
            primary,
            move |_| action_controller.open_get_plugins(),
        );
        get_handle.set(handle);
        vec![frame.into_element()]
    });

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
        .gap(px(8.0))
        .child(dynamic(move || {
            let items = list_controller.plugins.get();
            if items.is_empty() {
                vec![empty_state_card(&list_controller).into_element()]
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

fn empty_state_card(controller: &PluginsSession) -> View {
    let get_controller = controller.clone();
    empty_state(
        "暂未发现游戏插件",
        "下载或导入压缩包，或把插件放入 Plugins 目录即可自动识别。",
        Some(
            primary_button("获取插件", move || get_controller.open_get_plugins())
                .test_id("plugins-empty-cta"),
        ),
    )
    .test_id("plugins-empty-state")
}

fn plugin_card(controller: &PluginsSession, meta: &PluginMeta) -> View {
    let dir_name = meta.dir_name.clone();
    let toggle_dir = dir_name.clone();
    let toggle_plugin_dir = dir_name.clone();
    let settings_dir = dir_name.clone();

    let checked_controller = controller.clone();
    let toggle_controller = controller.clone();
    let enabled_controller = controller.clone();
    let toggle_id = format!("plugin-toggle-{dir_name}");
    let (switch_view, _) = toggle_switch_with(
        &toggle_id,
        format!("启用插件：{}", meta.name),
        move || checked_controller.is_plugin_enabled(&toggle_dir),
        move || toggle_controller.toggle_plugin(&toggle_plugin_dir),
        move || enabled_controller.is_injection_enabled(),
    );

    let delete_id = format!("plugin-delete-{}", meta.dir_name);
    let delete_label = format!("删除插件：{}", meta.name);
    let delete_controller = controller.clone();
    let delete_handle = controller.delete_handle;
    let delete_meta = meta.clone();
    let (delete_btn, _) =
        card_button_with_handle(&delete_id, "删除", delete_label, true, move |handle| {
            delete_handle.set(handle);
            delete_controller.request_delete_plugin(delete_meta.clone());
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
    card_surface()
        .test_id(&card_id)
        .px(px(16.0))
        .py(px(12.0))
        .gap(px(0.0))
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
    let title_id = format!("plugin-title-{}", meta.dir_name);
    let tooltip_name = meta.name.clone();
    let mut info = view().flex_1().min_w(px(160.0)).gap_1().child(
        view()
            .w_full()
            .min_w(px(0.0))
            .child(
                item_title(meta.name.clone())
                    .test_id(&title_id)
                    .w_full()
                    .min_w(px(0.0))
                    .truncate(),
            )
            .tooltip(styled_tooltip(
                StyledTooltipProps::new(Placement::Top),
                tooltip_name,
            )),
    );
    let mut meta_row = view()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2();
    let mut has_meta = false;
    if let Some(version) = &meta.version {
        meta_row = meta_row.child(pill_badge(version.clone(), BadgeTone::Subtle));
        has_meta = true;
    }
    if let Some(developer) = &meta.developer {
        meta_row = meta_row.child(muted_text(developer.clone()).min_w(px(0.0)));
        has_meta = true;
    }
    if has_meta {
        info = info.child(meta_row);
    }
    if let Some(description) = &meta.description {
        info = info.child(muted_text(description.clone()).w_full().min_w(px(0.0)));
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
    let expanded_icon = expanded_label.clone();
    let collapsed_label = expanded.clone();
    let collapsed_icon = collapsed_label.clone();
    let frame = view()
        .test_id(test_id)
        .h(px(32.0))
        .px(px(12.0))
        .rounded(px(6.0))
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
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .min_w(px(0.0))
                .child(when(
                    move || expanded_label(),
                    || {
                        item_title("插件设置")
                            .text_color(NAV_ACTIVE_INK)
                            .min_w(px(0.0))
                    },
                ))
                .child(when(
                    move || !collapsed_label(),
                    || control_text("插件设置").text_color(INK).min_w(px(0.0)),
                ))
                .child(when(
                    move || expanded_icon(),
                    || {
                        icon_svg(icons::CHEVRON_UP, IconSize::Small)
                            .flex_shrink_0()
                            .text_color(NAV_ACTIVE_INK)
                    },
                ))
                .child(when(
                    move || !collapsed_icon(),
                    || {
                        icon_svg(icons::CHEVRON_DOWN, IconSize::Small)
                            .flex_shrink_0()
                            .text_color(INK)
                    },
                )),
        );
    register_button_with_handle(frame, move |_| action(), None).0
}

fn settings_panel(controller: &PluginsSession, dir: &str, panel: &SettingsPanel) -> View {
    let mut grid = view()
        .test_id(&format!("plugin-settings-grid-{dir}"))
        .w_full()
        .min_w(px(0.0))
        .grid()
        .grid_template_columns(move || {
            if window().width.0 < 640.0 {
                "minmax(0, 1fr)".to_owned()
            } else {
                "repeat(auto-fit, minmax(320px, 1fr))".to_owned()
            }
        })
        .gap(px(8.0));
    if panel.entries.is_empty() {
        grid = grid.child(muted_text("暂无可调整的参数"));
    } else {
        for (index, entry) in panel.entries.iter().enumerate() {
            grid = grid.child(setting_cell(controller, dir, index, entry));
        }
    }
    let inner = view()
        .test_id(&format!("plugin-settings-panel-{dir}"))
        .w_full()
        .min_w(px(0.0))
        .p(px(12.0))
        .rounded(px(6.0))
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
    card_surface()
        .test_id(&format!("plugin-setting-{dir}-{index}"))
        .min_h(px(36.0))
        .px(px(12.0))
        .py(px(0.0))
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(setting_name(entry))
        .child(setting_control(controller, dir, index, entry))
}

fn setting_name(entry: &SettingControl) -> nsh_core::element::Text {
    body_text(entry.name.clone())
        .flex_1()
        .min_w(px(0.0))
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
    view().w(px(96.0)).min_w(px(0.0)).flex_shrink_0().child(
        styled_input_sized_with(
            StyledInputProps {
                width: InputWidth::Compact,
                ..Default::default()
            },
            InputSize::Compact,
        )
        .test_id(&id)
        .label(setting_accessibility_label(entry))
        .placeholder(placeholder)
        .value(move || value.get())
        .on_change(move |text: &str| {
            change_controller.update_plugin_setting(&change_dir, &change_section, text);
        }),
    )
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
    view().w(px(68.0)).min_w(px(0.0)).flex_shrink_0().child(
        styled_input_sized_with(
            StyledInputProps {
                width: InputWidth::Compact,
                ..Default::default()
            },
            InputSize::Compact,
        )
        .test_id(&id)
        .label(setting_accessibility_label(entry))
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
                change_controller.update_plugin_setting(&change_dir, &change_section, &next);
            }
        }),
    )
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
        SwitchSize::Compact,
        None,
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
    let anchor = element_ref();
    view()
        .w(px(120.0))
        .min_w(px(0.0))
        .flex_shrink_0()
        .gap(px(4.0))
        .child(enum_trigger(dir, index, entry, options, open, anchor))
        .child(enum_option_list(
            controller,
            dir,
            index,
            &entry.section,
            options,
            entry.value,
            open,
            anchor,
        ))
}

fn enum_trigger(
    dir: &str,
    index: usize,
    entry: &SettingControl,
    options: &[EnumOption],
    open: Signal<bool>,
    anchor: ElementRef,
) -> View {
    let selected = entry.value;
    let trigger_open = open;
    let trigger_options = options.to_vec();
    let trigger = view()
        .test_id(&format!("plugin-setting-select-{dir}-{index}"))
        .w_full()
        .min_w(px(0.0))
        .h(px(28.0))
        .px(px(8.0))
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .rounded(px(6.0))
        .bg(SUBTLE_CELL_BG)
        .border_1()
        .border_color(SUBTLE_CELL_BORDER)
        .role(AccessibilityRole::Button)
        .label(setting_accessibility_label(entry))
        .accessibility_state(move || AccessibilityState {
            expanded: Some(trigger_open.get()),
            has_popup: true,
            ..Default::default()
        })
        .element_ref(&anchor)
        .child(
            body_text(move || {
                let current = selected.get();
                trigger_options
                    .iter()
                    .find(|option| option.value == current)
                    .map_or_else(|| current.clone(), |option| option.label.clone())
            })
            .tabular_nums()
            .min_w(px(0.0))
            .text_color(INK)
            .text_overflow(nsh_core::EllipsizeMode::Tail),
        )
        .child(
            icon_svg(icons::CHEVRON_DOWN, IconSize::Small)
                .flex_shrink_0()
                .text_color(INK),
        );
    let press_open = open;
    register_button_with_handle(
        trigger,
        move |_| press_open.update(|open| *open = !*open),
        None,
    )
    .0
}

#[expect(
    clippy::too_many_arguments,
    reason = "the enum popup needs the plugin row and the trigger anchor it opens beside"
)]
fn enum_option_list(
    controller: &PluginsSession,
    dir: &str,
    index: usize,
    section: &str,
    options: &[EnumOption],
    selected: Signal<String>,
    open: Signal<bool>,
    anchor: ElementRef,
) -> View {
    let list_controller = controller.clone();
    let list_dir = dir.to_owned();
    let list_section = section.to_owned();
    let list_options = options.to_vec();
    let option_id_prefix = format!("plugin-setting-option-{dir}-{index}-");
    let popup_id = format!("plugin-setting-popup-{dir}-{index}");
    let popup = when(
        move || open.get(),
        move || {
            let close = open;
            let list = view()
                .test_id(&popup_id)
                .w(px(180.0))
                .p(px(4.0))
                .gap(px(2.0))
                .rounded(px(6.0))
                .bg(DIALOG_SURFACE)
                .border_1()
                .border_color(BORDER)
                .children(
                    list_options
                        .iter()
                        .enumerate()
                        .map(|(option_index, option)| {
                            let selected_bg = option.value.clone();
                            let selected_state = option.value.clone();
                            let row = view()
                                .test_id(&format!("{option_id_prefix}{option_index}"))
                                .w_full()
                                .min_w(px(0.0))
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(6.0))
                                .bg(move || {
                                    if selected.get() == selected_bg {
                                        SUBTLE_BADGE_BG
                                    } else {
                                        CARD
                                    }
                                })
                                .border_1()
                                .border_color(BORDER)
                                .role(AccessibilityRole::Button)
                                .label(option.label.clone())
                                .accessibility_state(move || AccessibilityState {
                                    selected: selected.get() == selected_state,
                                    ..Default::default()
                                })
                                .child(
                                    meta_text(option.label.clone())
                                        .min_w(px(0.0))
                                        .text_color(INK),
                                );
                            let select_controller = list_controller.clone();
                            let select_dir = list_dir.clone();
                            let select_section = list_section.clone();
                            let option_value = option.value.clone();
                            let (row, _) = register_button_with_handle(
                                row,
                                move |_| {
                                    close.set(false);
                                    select_controller.update_plugin_setting(
                                        &select_dir,
                                        &select_section,
                                        &option_value,
                                    );
                                },
                                None,
                            );
                            row.into_element()
                        }),
                );
            overlay()
                .anchor(&anchor)
                .placement(Placement::Bottom)
                .align(Align::Start)
                .offset(px(4.0))
                .on_press_outside(move |_: &nsh_core::Point<nsh_core::Points>| {
                    if close.get_untracked() {
                        close.set(false);
                    }
                })
                .on_cancel(move || {
                    if close.get_untracked() {
                        close.set(false);
                    }
                })
                .child(list)
        },
    );
    view().w_full().min_w(px(0.0)).relative().child(popup)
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

fn confirm_dialog(controller: &PluginsSession) -> nsh_core::element::Dialog {
    let cancel_controller = controller.clone();
    let accept_controller = controller.clone();
    shared_confirm_dialog(
        ConfirmDialogProps {
            dialog_test_id: "plugins-confirm-dialog",
            card_test_id: "plugins-confirm-card",
            body_test_id: "plugins-confirm-body",
            cancel_test_id: "plugins-confirm-cancel",
            accept_test_id: "plugins-confirm-accept",
            title: "开启插件注入？".into(),
            body: "注入第三方插件需要管理员权限，可能触发反作弊检测或带来账号风险。".into(),
            cancel_label: "取消".into(),
            accept_label: "开启注入".into(),
            destructive: true,
            restore_to: controller.master_switch_handle.get_untracked(),
        },
        move || cancel_controller.cancel_enable(),
        move || accept_controller.confirm_enable(),
    )
}

fn delete_confirm_dialog(controller: &PluginsSession) -> nsh_core::element::Dialog {
    let meta = controller
        .confirming_delete
        .get_untracked()
        .unwrap_or_else(|| PluginMeta {
            dir_name: String::new(),
            name: "该插件".into(),
            version: None,
            developer: None,
            description: None,
            entry_dll: PathBuf::new(),
        });
    let cancel_controller = controller.clone();
    let accept_controller = controller.clone();
    shared_confirm_dialog(
        ConfirmDialogProps {
            dialog_test_id: "plugins-delete-dialog",
            card_test_id: "plugins-delete-card",
            body_test_id: "plugins-delete-body",
            cancel_test_id: "plugins-delete-cancel",
            accept_test_id: "plugins-delete-confirm",
            title: format!("删除插件「{}」？", meta.name).into(),
            body: format!(
                "将从本机 Plugins 目录永久删除插件「{}」及其配套文件，已保存的插件设置也会一并移除。此操作不会影响游戏文件与其他插件。",
                meta.name
            )
            .into(),
            cancel_label: "取消".into(),
            accept_label: "删除插件".into(),
            destructive: true,
            restore_to: controller.delete_handle.get_untracked(),
        },
        move || cancel_controller.cancel_delete_plugin(),
        move || accept_controller.confirm_delete_plugin(),
    )
}

fn get_plugins_dialog(controller: PluginsSession) -> nsh_core::element::Dialog {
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
                    .max_h(relative(1.0))
                    .p(px(24.0))
                    .gap(px(12.0))
                    .rounded(px(6.0))
                    .bg(DIALOG_SURFACE)
                    .border_1()
                    .border_color(BORDER)
                    .child(card_heading("获取插件").w_full().min_w(px(0.0)))
                    .child(
                        muted_text("从预置插件仓库下载，或通过直链与本地压缩包导入游戏插件。")
                            .w_full()
                            .min_w(px(0.0)),
                    )
                    .child(
                        scroll()
                            .test_id("plugins-get-scroll")
                            .w_full()
                            .max_h(px(360.0))
                            .child(
                                view()
                                    .w_full()
                                    .min_w(px(0.0))
                                    .gap(px(12.0))
                                    .child(catalog_area(&catalog_controller))
                                    .child(direct_link_area(&url_controller))
                                    .child(local_import_area(&local_controller))
                                    .child(acquire_status(&status_controller)),
                            ),
                    )
                    .child(
                        view()
                            .w_full()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_end()
                            .gap(px(8.0))
                            .child(close_btn),
                    ),
            )
    })
}

fn catalog_area(controller: &PluginsSession) -> View {
    let retry_controller = controller.clone();
    let busy = controller.acquire_busy;
    let title = view()
        .w_full()
        .min_w(px(0.0))
        .child(item_title("预置插件仓库"));
    view()
        .test_id("plugins-catalog-area")
        .w_full()
        .min_w(px(0.0))
        .gap(px(8.0))
        .child(title)
        .child(dynamic(move || {
            let state = retry_controller.catalog.get();
            match state {
                CatalogState::Loading => vec![muted_text("正在获取插件仓库…").into_element()],
                CatalogState::Failed(error) => {
                    log::warn!("获取插件仓库失败：{error}");
                    let reload_controller = retry_controller.clone();
                    vec![
                        notice_banner_with_id(
                            "plugins-catalog-error",
                            &Notice::danger("获取插件仓库失败，请检查网络后重试。"),
                        )
                        .into_element(),
                        dialog_button_with_enabled(
                            "plugins-catalog-retry",
                            "重新获取",
                            false,
                            move || !busy.get(),
                            move || {
                                reload_controller.load_catalog();
                            },
                        )
                        .0
                        .into_element(),
                    ]
                }
                CatalogState::Assets(assets) if assets.is_empty() => {
                    vec![muted_text("预置插件仓库暂无可用压缩包").into_element()]
                }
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
    let busy = controller.acquire_busy;
    let install_id = format!("plugins-asset-install-{index}");
    let (install_btn, _) = dialog_button_with_enabled(
        &install_id,
        "下载安装",
        false,
        move || !busy.get(),
        move || {
            install_controller.install_catalog_asset(&asset);
        },
    );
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
        .child(body_text(name).min_w(px(0.0)).text_color(INK))
        .child(install_btn)
}

fn direct_link_area(controller: &PluginsSession) -> View {
    let value_controller = controller.clone();
    let install_controller = controller.clone();
    let busy = controller.acquire_busy;
    let (install_btn, _) = dialog_button_with_enabled(
        "plugins-url-install",
        "安装直链压缩包",
        false,
        move || !busy.get(),
        move || {
            install_controller.install_from_url();
        },
    );
    let url = controller.acquire_url;
    view()
        .test_id("plugins-url-area")
        .w_full()
        .min_w(px(0.0))
        .gap(px(8.0))
        .child(item_title("直链导入"))
        .child(
            path_input()
                .test_id("plugins-url-input")
                .label("插件压缩包直链或本地路径")
                .placeholder("https://…/plugin.zip 或本地 .zip 路径")
                .value(move || url.get())
                .on_change(move |value: &str| value_controller.acquire_url.set(value.to_owned())),
        )
        .child(action_row().child(install_btn))
}

fn local_import_area(controller: &PluginsSession) -> View {
    let value_controller = controller.clone();
    let install_controller = controller.clone();
    let pick_controller = controller.clone();
    let busy = controller.acquire_busy;
    let (install_btn, _) = dialog_button_with_enabled(
        "plugins-local-install",
        "安装本地压缩包",
        false,
        move || !busy.get(),
        move || {
            install_controller.install_from_local();
        },
    );
    let (pick_btn, _) = dialog_button_with_enabled(
        "plugins-local-pick",
        "选择 ZIP 文件",
        false,
        move || !busy.get(),
        move || {
            pick_controller.pick_local_archive();
        },
    );
    let local = controller.acquire_local;
    view()
        .test_id("plugins-local-area")
        .w_full()
        .min_w(px(0.0))
        .gap(px(8.0))
        .child(item_title("本地导入"))
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    path_input()
                        .test_id("plugins-local-input")
                        .label("本地插件压缩包路径")
                        .placeholder("本地 .zip 压缩包路径")
                        .value(move || local.get())
                        .on_change(move |value: &str| {
                            value_controller.acquire_local.set(value.to_owned());
                        })
                        .flex_1()
                        .min_w(px(160.0)),
                )
                .child(pick_btn),
        )
        .child(action_row().child(install_btn))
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
            move || muted_text("正在处理，请稍候…").test_id("plugins-get-busy"),
        ))
        .child(status_notice_with_id("plugins-get-notice", notice))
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
        .px(px(12.0))
        .rounded(px(6.0))
        .flex_row()
        .items_center()
        .justify_center()
        .bg(CARD)
        .border_1()
        .border_color(if destructive { DANGER_BORDER } else { BORDER })
        .role(AccessibilityRole::Button)
        .label(accessibility_label.into())
        .child(
            control_text(visible_label.into())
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

fn toolbar_button_with_handle(
    test_id: &str,
    visible_label: impl Into<String>,
    accessibility_label: impl Into<String>,
    primary: bool,
    action: impl Fn(Option<FocusHandle>) + 'static,
) -> (View, Option<FocusHandle>) {
    let (frame, handle) = if primary {
        primary_focusable_button(visible_label, action)
    } else {
        focusable_button(visible_label, action)
    };
    (
        frame
            .test_id(test_id)
            .label(accessibility_label.into())
            .h(px(36.0)),
        handle,
    )
}

fn dialog_button(
    test_id: &str,
    label: impl Into<String>,
    destructive: bool,
    action: impl Fn() + 'static,
) -> (View, Option<FocusHandle>) {
    dialog_button_with_enabled(test_id, label, destructive, || true, action)
}

fn dialog_button_with_enabled(
    test_id: &str,
    label: impl Into<String>,
    destructive: bool,
    enabled: impl Fn() -> bool + 'static,
    action: impl Fn() + 'static,
) -> (View, Option<FocusHandle>) {
    let label = label.into();
    let accessible = label.clone();
    let (frame, handle) = if destructive {
        danger_button_with(label, action, Some(Rc::new(enabled)))
    } else {
        action_button_with(label, action, Some(Rc::new(enabled)))
    };
    (frame.test_id(test_id).label(accessible), handle)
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
