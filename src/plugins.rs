//! Plugin management page UI, injection confirmation dialog, and local plugin controls.

mod store;

use crate::keyboard::{
    FocusHandle, register_button, register_button_with_handle, restore_focus, with_modal_scope,
};
use crate::launcher::{BORDER, CARD, INK, LauncherEnvironment, MUTED_INK};
use nsh_core::element::{KeyOptions, on_key_with};
use nsh_core::keymap::When;
use nsh_core::platform::Lifecycle;
use nsh_core::{AccessibilityState, Checked, prelude::*};
use std::{path::PathBuf, rc::Rc};
use store::{PluginMeta, PluginState};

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
    plugin_state: Signal<PluginState>,
    plugins: Signal<Vec<PluginMeta>>,
    confirming_enable: Signal<bool>,
    status_message: Signal<String>,
    master_switch_handle: Signal<Option<FocusHandle>>,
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
            plugin_state: signal(initial_state),
            plugins: signal(initial_plugins),
            confirming_enable: signal(false),
            status_message: signal(initial_error),
            master_switch_handle: signal(None),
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

    let toolbar = view()
        .test_id("plugins-toolbar")
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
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
            text("点击「打开文件夹」将游戏插件放入 Plugins 目录即可自动识别。")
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
    register_button(frame, Rc::new(action), None).0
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
