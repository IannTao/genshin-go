//! Windows login-item controller: focus-driven refresh and asynchronous
//! enable/disable transitions for the startup card.

use super::super::{DesktopHost, LoginItemRead, LoginItemState, LoginItemWrite};
use crate::error_text::{Notice, danger};
use nsh_core::element::desktop::current_window;
use nsh_core::prelude::*;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LoginItemView {
    Loading,
    Enabled,
    Disabled,
    Unavailable,
}

impl From<LoginItemState> for LoginItemView {
    fn from(state: LoginItemState) -> Self {
        match state {
            LoginItemState::Enabled => Self::Enabled,
            LoginItemState::Disabled => Self::Disabled,
            LoginItemState::Unavailable => Self::Unavailable,
        }
    }
}

fn status_text(view: LoginItemView) -> &'static str {
    match view {
        LoginItemView::Loading => "正在读取 Windows 登录项…",
        LoginItemView::Enabled => "已开启：登录 Windows 后会自动启动 Genshin-Go。",
        LoginItemView::Disabled => "未开启。",
        LoginItemView::Unavailable => {
            "不可用：当前运行方式为开发宿主或隔离数据目录，只有真实数据目录下的打包独立应用可以设置。"
        }
    }
}

/// Narrow async seam over the desktop host's login-item operations.
trait LoginItemHost {
    fn login_item(&self) -> LoginItemRead;
    fn set_login_item(&self, enabled: bool) -> LoginItemWrite;
}

struct DesktopLoginHost(Rc<dyn DesktopHost>);

impl LoginItemHost for DesktopLoginHost {
    fn login_item(&self) -> LoginItemRead {
        self.0.login_item()
    }

    fn set_login_item(&self, enabled: bool) -> LoginItemWrite {
        self.0.set_login_item(enabled)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToggleAction {
    Ignore,
    Write(bool),
}

/// Outcome of the async write, including the fallback re-read on failure.
#[derive(Clone, Copy)]
enum ToggleOutcome {
    Success(LoginItemView),
    Failure(LoginItemView),
}

/// Plain state model shared by the controller and its unit tests.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LoginItemModel {
    view: LoginItemView,
    message: Option<Notice>,
    busy: bool,
}

impl LoginItemModel {
    fn new() -> Self {
        Self {
            view: LoginItemView::Loading,
            message: None,
            busy: false,
        }
    }

    fn plan_toggle(&mut self, host_available: bool) -> ToggleAction {
        if self.busy {
            return ToggleAction::Ignore;
        }
        if !host_available {
            self.message = Some(Notice::warning("不可用：当前环境不支持开机自启。"));
            return ToggleAction::Ignore;
        }
        if self.view == LoginItemView::Unavailable {
            self.message = Some(Notice::warning(status_text(self.view)));
            return ToggleAction::Ignore;
        }
        let enabled = self.view != LoginItemView::Enabled;
        self.busy = true;
        self.message = Some(Notice::info(if enabled {
            "正在开启开机自启…"
        } else {
            "正在关闭开机自启…"
        }));
        ToggleAction::Write(enabled)
    }

    fn apply_toggle_outcome(&mut self, outcome: ToggleOutcome) {
        self.busy = false;
        match outcome {
            ToggleOutcome::Success(view) => {
                self.view = view;
                self.message = None;
            }
            ToggleOutcome::Failure(fallback) => {
                self.view = fallback;
                self.message = Some(danger(
                    "开机自启未修改：系统拒绝或暂时无法完成操作，请稍后重试。",
                ));
            }
        }
    }

    fn start_refresh(&mut self) {
        self.message = None;
    }

    fn apply_loaded(&mut self, view: LoginItemView) {
        self.view = view;
    }
}

/// Owns the startup card's login-item state and async transitions.
#[derive(Clone)]
pub(super) struct LoginItemController {
    host: Option<Rc<dyn LoginItemHost>>,
    model: Signal<LoginItemModel>,
    refresh: Signal<u64>,
}

impl LoginItemController {
    pub(super) fn new(desktop: Option<Rc<dyn DesktopHost>>) -> Self {
        let host = desktop.map(|host| Rc::new(DesktopLoginHost(host)) as Rc<dyn LoginItemHost>);
        Self {
            host,
            model: signal(LoginItemModel::new()),
            refresh: signal(0),
        }
    }

    pub(super) fn mount(&self) {
        let focused = self.clone();
        current_window().on_focus_change(move |focused_now| {
            if focused_now && let Some(value) = focused.refresh.try_get() {
                let _ = focused.refresh.try_set(value.wrapping_add(1));
            }
        });
        let loaded = self.clone();
        effect(move || {
            let _ = loaded.refresh.get();
            loaded.load_login_item();
        });
    }

    pub(super) fn state(&self) -> LoginItemView {
        self.model.get().view
    }

    pub(super) fn message(&self) -> Option<Notice> {
        self.model.get().message
    }

    pub(super) fn status_text(&self) -> &'static str {
        status_text(self.model.get().view)
    }

    pub(super) fn enabled(&self) -> bool {
        self.state() == LoginItemView::Enabled
    }

    pub(super) fn is_busy(&self) -> bool {
        self.model.get().busy
    }

    pub(super) fn request_refresh(&self) {
        if self.model.get_untracked().busy {
            return;
        }
        if let Some(value) = self.refresh.try_get() {
            let _ = self.refresh.try_set(value.wrapping_add(1));
        }
    }

    fn modify_model(&self, change: impl FnOnce(&mut LoginItemModel)) {
        let Some(mut model) = self.model.try_get() else {
            return;
        };
        change(&mut model);
        let _ = self.model.try_set(model);
    }

    fn load_login_item(&self) {
        let Some(host) = self.host.clone() else {
            self.modify_model(|model| model.apply_loaded(LoginItemView::Unavailable));
            return;
        };
        self.modify_model(LoginItemModel::start_refresh);
        let controller = self.clone();
        spawn(async move {
            let view = LoginItemView::from(host.login_item().await);
            controller.modify_model(|model| model.apply_loaded(view));
        });
    }

    pub(super) fn toggle(&self) {
        let Some(host) = self.host.clone() else {
            self.modify_model(|model| {
                model.plan_toggle(false);
            });
            return;
        };
        let Some(mut model) = self.model.try_get() else {
            return;
        };
        let ToggleAction::Write(enabled) = model.plan_toggle(true) else {
            let _ = self.model.try_set(model);
            return;
        };
        let _ = self.model.try_set(model);
        let controller = self.clone();
        spawn(async move {
            let outcome = match host.set_login_item(enabled).await {
                Ok(next) => ToggleOutcome::Success(LoginItemView::from(next)),
                Err(error) => {
                    log::warn!("修改开机自启失败：{error}");
                    ToggleOutcome::Failure(LoginItemView::from(host.login_item().await))
                }
            };
            controller.modify_model(|model| model.apply_toggle_outcome(outcome));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_copy_explains_each_login_item_state() {
        assert_eq!(
            status_text(LoginItemView::Loading),
            "正在读取 Windows 登录项…"
        );
        assert_eq!(
            status_text(LoginItemView::Enabled),
            "已开启：登录 Windows 后会自动启动 Genshin-Go。"
        );
        assert_eq!(status_text(LoginItemView::Disabled), "未开启。");
        assert!(status_text(LoginItemView::Unavailable).contains("不可用"));
        assert!(status_text(LoginItemView::Unavailable).contains("隔离数据目录"));
    }

    #[test]
    fn toggle_plans_enable_then_disable_and_blocks_while_busy() {
        let mut model = LoginItemModel::new();
        model.apply_loaded(LoginItemView::Disabled);
        assert_eq!(model.plan_toggle(true), ToggleAction::Write(true));
        assert!(model.busy);
        assert_eq!(model.message, Some(Notice::info("正在开启开机自启…")));
        assert_eq!(model.plan_toggle(true), ToggleAction::Ignore);

        model.apply_toggle_outcome(ToggleOutcome::Success(LoginItemView::Enabled));
        assert!(!model.busy);
        assert_eq!(model.view, LoginItemView::Enabled);
        assert_eq!(model.message, None);

        assert_eq!(model.plan_toggle(true), ToggleAction::Write(false));
        assert_eq!(model.message, Some(Notice::info("正在关闭开机自启…")));
        model.apply_toggle_outcome(ToggleOutcome::Success(LoginItemView::Disabled));
        assert_eq!(model.view, LoginItemView::Disabled);
        assert_eq!(model.message, None);
    }

    #[test]
    fn unavailable_or_missing_host_never_requests_a_write() {
        let mut model = LoginItemModel::new();
        model.apply_loaded(LoginItemView::Disabled);
        assert_eq!(model.plan_toggle(false), ToggleAction::Ignore);
        assert_eq!(
            model.message,
            Some(Notice::warning("不可用：当前环境不支持开机自启。"))
        );
        assert!(!model.busy);

        let mut model = LoginItemModel::new();
        model.apply_loaded(LoginItemView::Unavailable);
        assert_eq!(model.plan_toggle(true), ToggleAction::Ignore);
        assert_eq!(
            model.message,
            Some(Notice::warning(status_text(LoginItemView::Unavailable)))
        );
        assert!(!model.busy);
    }

    #[test]
    fn failed_write_reports_copy_and_falls_back_to_the_reread_state() {
        let mut model = LoginItemModel::new();
        model.apply_loaded(LoginItemView::Disabled);
        assert_eq!(model.plan_toggle(true), ToggleAction::Write(true));
        model.apply_toggle_outcome(ToggleOutcome::Failure(LoginItemView::Disabled));
        assert!(!model.busy);
        assert_eq!(model.view, LoginItemView::Disabled);
        assert_eq!(
            model.message,
            Some(danger(
                "开机自启未修改：系统拒绝或暂时无法完成操作，请稍后重试。"
            ))
        );
    }

    #[test]
    fn refresh_clears_previous_message_and_applies_the_read_state() {
        let mut model = LoginItemModel::new();
        model.apply_loaded(LoginItemView::Disabled);
        model.message = Some(Notice::info("旧提示"));
        model.start_refresh();
        assert_eq!(model.message, None);
        assert_eq!(model.view, LoginItemView::Disabled);
        model.apply_loaded(LoginItemView::Enabled);
        assert_eq!(model.view, LoginItemView::Enabled);
    }

    #[test]
    fn state_conversion_maps_every_login_item_state() {
        assert_eq!(
            LoginItemView::from(LoginItemState::Enabled),
            LoginItemView::Enabled
        );
        assert_eq!(
            LoginItemView::from(LoginItemState::Disabled),
            LoginItemView::Disabled
        );
        assert_eq!(
            LoginItemView::from(LoginItemState::Unavailable),
            LoginItemView::Unavailable
        );
    }
}
