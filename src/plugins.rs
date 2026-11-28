//! Plugin management page UI, acquisition dialog, and local plugin controls.

#[cfg(target_os = "windows")]
pub(crate) mod remote;
mod store;

use crate::keyboard::{
    FocusHandle, register_button_with_handle, register_input, restore_focus, with_modal_scope,
};
use crate::launcher::{BORDER, CARD, INK, LauncherEnvironment, MUTED_INK};
use nsh_core::element::{KeyOptions, input, on_key_with, pick_paths};
use nsh_core::file_dialog::{FileFilter, OpenDialog};
use nsh_core::keymap::When;
use nsh_core::platform::Lifecycle;
use nsh_core::{AccessibilityState, Checked, prelude::*};
use std::{
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    rc::Rc,
};
use store::{InstalledPlugin, PluginMeta, PluginState};

/// Describes one downloadable plugin archive in a remote release catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginAsset {
    /// Display name of the archive, normally ending with `.zip`.
    pub name: String,
    /// Absolute `http(s)` or `file` URL used to download the archive.
    pub download_url: String,
}

/// Resolves the downloadable assets of the preset plugin release catalog.
pub type PluginCatalogOperation = Pin<Box<dyn Future<Output = Result<Vec<PluginAsset>, String>>>>;

/// Downloads one plugin archive into a temporary file and reports its path.
pub type PluginArchiveOperation = Pin<Box<dyn Future<Output = Result<PathBuf, String>>>>;

/// Installs one validated plugin archive and reports its resulting metadata.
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

const SWITCH_OFF_TRACK: AdaptiveColor = AdaptiveColor::rgb(0x00cb_d5e1, 0x0033_4656);
const SWITCH_ON_TRACK: AdaptiveColor = AdaptiveColor::rgb(0x0012_6650, 0x0083_dfc3);
const SWITCH_OFF_THUMB: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x00e6_f0f5);
const SWITCH_ON_THUMB: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x0014_2821);

const VERSION_BG: AdaptiveColor = AdaptiveColor::rgb(0x00ee_f3f1, 0x0024_3440);
const DANGER_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x00e8_c5c6, 0x005c_2b2e);
const DANGER_INK: AdaptiveColor = AdaptiveColor::rgb(0x00a6_262a, 0x00f2_8b8e);
const DANGER_BTN_BG: AdaptiveColor = AdaptiveColor::rgb(0x00a6_262a, 0x0084_373a);
const DANGER_BTN_INK: AdaptiveColor = AdaptiveColor::rgb(0x00ff_f0ee, 0x00ff_f0ee);
const DIALOG_CARD: AdaptiveColor = AdaptiveColor::rgb(0x00ff_ffff, 0x001b_2733);
const DIALOG_BACKDROP: AdaptiveColor = AdaptiveColor::rgb(0x0026_3744, 0x0009_0e14);

#[derive(Clone)]
struct PluginsController {
    environment: Rc<dyn LauncherEnvironment>,
    plugins_root: Option<PathBuf>,
    state_path: Option<PathBuf>,
    owner: Owner,
    plugin_state: Signal<PluginState>,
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
}

impl PluginsController {
    fn new(environment: Rc<dyn LauncherEnvironment>) -> Self {
        let plugins_root = environment.plugins_root();
        let state_path = environment.plugin_state_path();
        let (initial_state, mut initial_error) = match state_path.as_deref() {
            Some(path) => match PluginState::load(path) {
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
        Self {
            environment,
            plugins_root,
            state_path,
            owner: Owner::current(),
            plugin_state: signal(initial_state),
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
        }
    }

    fn is_injection_enabled(&self) -> bool {
        self.plugin_state.get().injection_enabled
    }

    fn is_plugin_enabled(&self, dir_name: &str) -> bool {
        self.plugin_state.get().is_plugin_enabled(dir_name)
    }

    fn persist_state(&self, update: impl FnOnce(&mut PluginState)) -> bool {
        let Some(state_path) = self.state_path.as_deref() else {
            self.status_message.set("当前环境不可保存插件设置".into());
            return false;
        };
        let mut next = self.plugin_state.get_untracked();
        update(&mut next);
        match next.save(state_path) {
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
            return;
        }
        let Some(root) = self.plugins_root.as_deref() else {
            self.status_message
                .set("当前环境不可管理本机插件目录".into());
            return;
        };
        match store::discover_plugins(root) {
            Ok(discovered) => {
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
        match store::ensure_plugins_root(root).and_then(|()| self.environment.open_directory(root))
        {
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
        let (Some(root), Some(state_path)) =
            (self.plugins_root.as_deref(), self.state_path.as_deref())
        else {
            self.status_message
                .set("当前环境不可管理本机插件目录".into());
            return;
        };
        let mut next = self.plugin_state.get_untracked();
        match store::delete_plugin(root, state_path, &mut next, dir_name) {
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
        let operation = self.environment.fetch_plugin_catalog();
        let catalog = self.catalog;
        let notice = self.acquire_notice;
        self.owner.run(move || {
            spawn(async move {
                match operation.await {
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
        let operation = self.environment.download_plugin_archive(source);
        let session = self.clone();
        self.owner.run(move || {
            spawn(async move {
                let result = match operation.await {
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

pub(crate) fn section(
    environment: Rc<dyn LauncherEnvironment>,
    active: impl Fn() -> bool + Copy + 'static,
) -> View {
    let controller = PluginsController::new(environment);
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
        .child(risk_card(&controller))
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

fn risk_card(controller: &PluginsController) -> View {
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

fn management_area(controller: PluginsController) -> View {
    let folder_controller = controller.clone();
    let open_folder_btn = card_button(
        "plugins-open-folder",
        "打开文件夹",
        "打开文件夹",
        false,
        move || {
            folder_controller.open_folder();
        },
    );

    let get_controller = controller.clone();
    let (get_btn, get_handle) = card_button_with_handle(
        "plugins-get",
        "获取插件",
        "获取插件",
        false,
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
        .child(open_folder_btn)
        .child(get_btn);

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
                    .map(|meta| plugin_card(list_controller.clone(), meta).into_element())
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

fn plugin_card(controller: PluginsController, meta: PluginMeta) -> View {
    let dir_name = meta.dir_name.clone();
    let toggle_dir = dir_name.clone();
    let delete_dir = dir_name.clone();

    let checked_controller = controller.clone();
    let toggle_controller = controller.clone();
    let toggle_id = format!("plugin-toggle-{dir_name}");
    let (switch_view, _) = toggle_switch(
        &toggle_id,
        format!("启用插件：{}", meta.name),
        move || checked_controller.is_plugin_enabled(&toggle_dir),
        move || toggle_controller.toggle_plugin(&dir_name),
    );

    let delete_id = format!("plugin-delete-{}", meta.dir_name);
    let delete_label = format!("删除插件：{}", meta.name);
    let delete_controller = controller;
    let delete_btn = card_button(&delete_id, "删除", delete_label, true, move || {
        delete_controller.delete_plugin(&delete_dir);
    });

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
    if let Some(version) = meta.version {
        title_row = title_row.child(
            view()
                .px(px(8.0))
                .py(px(2.0))
                .rounded_full()
                .bg(VERSION_BG)
                .child(
                    text(version)
                        .text_size(px(11.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(MUTED_INK),
                ),
        );
    }
    if let Some(developer) = meta.developer {
        title_row = title_row.child(
            text(developer)
                .min_w(px(0.0))
                .text_size(px(12.5))
                .text_color(MUTED_INK),
        );
    }

    let mut info = view().flex_1().min_w(px(160.0)).gap_1().child(title_row);
    if let Some(description) = meta.description {
        info = info.child(
            text(description)
                .w_full()
                .min_w(px(0.0))
                .text_size(px(13.0))
                .text_color(MUTED_INK),
        );
    }

    let actions = view()
        .flex_row()
        .items_center()
        .gap_2()
        .flex_shrink_0()
        .child(delete_btn)
        .child(switch_view);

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
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .child(info)
        .child(actions)
}

fn confirm_dialog(controller: PluginsController) -> nsh_core::element::Modal {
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

fn get_plugins_dialog(controller: PluginsController) -> nsh_core::element::Modal {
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

fn catalog_area(controller: &PluginsController) -> View {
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

fn catalog_asset_row(controller: &PluginsController, index: usize, asset: PluginAsset) -> View {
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

fn direct_link_area(controller: &PluginsController) -> View {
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

fn local_import_area(controller: &PluginsController) -> View {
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

fn acquire_status(controller: &PluginsController) -> View {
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

fn toggle_switch(
    test_id: &str,
    accessibility_label: impl Into<String>,
    checked: impl Fn() -> bool + 'static,
    on_toggle: impl Fn() + 'static,
) -> (View, Option<FocusHandle>) {
    let checked: Rc<dyn Fn() -> bool> = Rc::new(checked);
    let checked_state = checked.clone();
    let checked_bg = checked.clone();
    let checked_end = checked.clone();
    let checked_start = checked.clone();
    let checked_thumb = checked;
    let track = view()
        .test_id(test_id)
        .w(px(44.0))
        .h(px(24.0))
        .p(px(3.0))
        .rounded_full()
        .flex_row()
        .items_center()
        .role(AccessibilityRole::Switch)
        .label(accessibility_label.into())
        .accessibility_state(move || AccessibilityState {
            checked: Some(if checked_state() {
                Checked::True
            } else {
                Checked::False
            }),
            ..Default::default()
        })
        .bg(move || {
            if checked_bg() {
                SWITCH_ON_TRACK
            } else {
                SWITCH_OFF_TRACK
            }
        })
        .style_when(move || checked_end(), Styled::justify_end)
        .style_when(move || !checked_start(), Styled::justify_start)
        .child(view().w(px(18.0)).h(px(18.0)).rounded_full().bg(move || {
            if checked_thumb() {
                SWITCH_ON_THUMB
            } else {
                SWITCH_OFF_THUMB
            }
        }));
    register_button_with_handle(track, move |_| on_toggle(), None)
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
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(7.0))
        .bg(CARD)
        .border_1()
        .border_color(if destructive { DANGER_BORDER } else { BORDER })
        .role(AccessibilityRole::Button)
        .label(accessibility_label.into())
        .child(
            text(visible_label.into())
                .text_size(px(13.0))
                .text_color(if destructive { DANGER_INK } else { INK })
                .min_w(px(0.0)),
        );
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
