use crate::game_proxy::{GameProxyAccess, GameProxyPort, GameProxyStatus};
use crate::launcher::fixtures::seed_layout_plugins;
use crate::launcher::page_harness::{
    PageHarness, TempDirGuard, TestDesktopHost, open_single_page_shell,
};
use crate::local_db::{AppDataDir, LocalDb};
use crate::plugins::PluginsSession;
use nsh_core::prelude::*;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

struct PluginsHarness {
    ui: PageHarness,
    _root: TempDirGuard,
}

impl Deref for PluginsHarness {
    type Target = PageHarness;

    fn deref(&self) -> &Self::Target {
        &self.ui
    }
}

impl DerefMut for PluginsHarness {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.ui
    }
}

struct FixedProxy(GameProxyStatus);

impl GameProxyPort for FixedProxy {
    fn status(&self) -> GameProxyStatus {
        self.0.clone()
    }
}

fn open_plugins(
    width: f32,
    height: f32,
    proxy_connected: bool,
    prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
) -> Result<PluginsHarness, String> {
    let root = TempDirGuard::new("plugins-page")?;
    let app_data = AppDataDir::new(&root.0)?;
    let db = {
        let db = LocalDb::open(app_data)?;
        prepare(&db)?;
        db
    };
    let root_path = root.0.clone();
    let db_for_view = db.clone();
    let ui = open_single_page_shell(
        width,
        height,
        crate::launcher::Page::Plugins,
        root_path,
        false,
        true,
        move |page| {
            let desktop: Rc<dyn crate::launcher::DesktopHost> =
                Rc::new(TestDesktopHost::new(Vec::new(), false));
            let plugins = PluginsSession::new(Some(&db_for_view), desktop);
            let injection = {
                let plugins = plugins.clone();
                Rc::new(move || plugins.is_injection_enabled())
            };
            let agent = {
                let plugins = plugins.clone();
                Rc::new(move || plugins.is_builtin_agent_enabled())
            };
            let status = if proxy_connected {
                GameProxyStatus::Connected(crate::game_proxy::ProxyConnection {
                    agent_version: "1.0.0".into(),
                    game_build: "5.0.0".into(),
                    protocol_version: crate::game_proxy::AGENT_PROTOCOL_VERSION.into(),
                })
            } else {
                GameProxyStatus::Disconnected
            };
            let proxy = GameProxyAccess::new(Rc::new(FixedProxy(status)), injection, agent);
            crate::plugins::section(&plugins, &proxy, move || {
                matches!(
                    page.get(),
                    crate::launcher::Page::Plugins | crate::launcher::Page::Home
                )
            })
        },
    );
    Ok(PluginsHarness { ui, _root: root })
}
fn assert_setting_grid(app: &PluginsHarness, label: &str) {
    let content = app.frame("launcher-content");
    let panel = app.frame("plugin-settings-panel-AlphaTool");
    assert!(
        panel.size.width.0 > 0.0
            && panel.size.height.0 > 0.0
            && panel.size.width.0 <= content.size.width.0 + 1.0,
        "{label}: settings panel overflows: panel={panel:?}, content={content:?}"
    );
    let frames: Vec<Bounds<Points>> = (0..4)
        .map(|index| app.frame(&format!("plugin-setting-AlphaTool-{index}")))
        .collect();
    for (index, frame) in frames.iter().enumerate() {
        assert!(
            frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0,
            "{label}: setting cell {index} has no bounds: {frame:?}"
        );
        assert!(
            frame.origin.x.0 >= panel.origin.x.0 - 1.0
                && frame.origin.x.0 + frame.size.width.0
                    <= panel.origin.x.0 + panel.size.width.0 + 1.0,
            "{label}: setting cell {index} overflows the panel: frame={frame:?}, panel={panel:?}"
        );
    }
    for (index, first) in frames.iter().enumerate() {
        for second in &frames[index + 1..] {
            let apart_x = first.origin.x.0 + first.size.width.0 <= second.origin.x.0 + 1.0
                || second.origin.x.0 + second.size.width.0 <= first.origin.x.0 + 1.0;
            let apart_y = first.origin.y.0 + first.size.height.0 <= second.origin.y.0 + 1.0
                || second.origin.y.0 + second.size.height.0 <= first.origin.y.0 + 1.0;
            assert!(
                apart_x || apart_y,
                "{label}: setting cells overlap: first={first:?}, second={second:?}"
            );
        }
    }
    if panel.size.width.0 >= 2.0 * 320.0 + 8.0 + 20.0 {
        assert!(
            (frames[0].origin.y.0 - frames[1].origin.y.0).abs() < 1.0,
            "{label}: expected a wide settings grid to place the first two settings side by side: {:?} / {:?}",
            frames[0],
            frames[1]
        );
    }
}

fn assert_plugin_controls_match_design(app: &PluginsHarness, label: &str) {
    let get = app.frame("plugins-get");
    let folder = app.frame("plugins-open-folder");
    assert!(
        get.origin.x.0 < folder.origin.x.0
            && (get.origin.y.0 - folder.origin.y.0).abs() < 1.0
            && (get.size.height.0 - 36.0).abs() < 1.0
            && (folder.size.height.0 - 36.0).abs() < 1.0,
        "{label}: expected the primary 获取插件 button before 打开文件夹: get={get:?}, folder={folder:?}"
    );

    let settings = app.frame("plugin-settings-toggle-AlphaTool");
    let delete = app.frame("plugin-delete-AlphaTool");
    assert!(
        settings.origin.x.0 < delete.origin.x.0
            && (settings.origin.y.0 - delete.origin.y.0).abs() < 1.0
            && (settings.size.height.0 - 32.0).abs() < 1.0
            && (delete.size.height.0 - 32.0).abs() < 1.0,
        "{label}: expected 插件设置 before 删除 at 32px: settings={settings:?}, delete={delete:?}"
    );

    let cell = app.frame("plugin-setting-AlphaTool-0");
    let numeric = app.frame("plugin-setting-input-AlphaTool-0");
    let boolean = app.frame("plugin-setting-switch-AlphaTool-1");
    let enum_field = app.frame("plugin-setting-select-AlphaTool-3");
    assert!(
        (cell.size.height.0 - 36.0).abs() < 1.0,
        "{label}: expected 36px setting rows: cell={cell:?}"
    );
    assert!(
        (numeric.size.width.0 - 68.0).abs() < 1.0 && (numeric.size.height.0 - 26.0).abs() < 1.0,
        "{label}: expected a 68x26 numeric field: field={numeric:?}"
    );
    assert!(
        (boolean.size.width.0 - 36.0).abs() < 1.0 && (boolean.size.height.0 - 20.0).abs() < 1.0,
        "{label}: expected a 36x20 setting switch: switch={boolean:?}"
    );
    assert!(
        (enum_field.size.width.0 - 120.0).abs() < 1.0
            && (enum_field.size.height.0 - 28.0).abs() < 1.0,
        "{label}: expected a 120x28 enum field: field={enum_field:?}"
    );
}

fn assert_three_setting_columns(app: &PluginsHarness, label: &str) {
    let frames: Vec<Bounds<Points>> = (0..4)
        .map(|index| app.frame(&format!("plugin-setting-AlphaTool-{index}")))
        .collect();
    assert!(
        (frames[0].origin.y.0 - frames[1].origin.y.0).abs() < 1.0
            && (frames[1].origin.y.0 - frames[2].origin.y.0).abs() < 1.0,
        "{label}: expected the first three settings on one row: {:?} / {:?} / {:?}",
        frames[0],
        frames[1],
        frames[2]
    );
    assert!(
        frames[3].origin.y.0 >= frames[0].origin.y.0 + frames[0].size.height.0 - 1.0,
        "{label}: expected the fourth setting on the next row: {:?} / {:?}",
        frames[0],
        frames[3]
    );
}

fn assert_plugin_nodes_fit_content(app: &PluginsHarness, ids: &[&str]) {
    let content = app.frame("launcher-content");
    for test_id in ids {
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0,
            "expected positive bounds for {test_id}: {frame:?}"
        );
        assert!(
            frame.origin.x.0 >= -1.0 && frame.size.width.0 <= content.size.width.0 + 1.0,
            "{test_id} overflows content bounds: frame={frame:?}, content={content:?}"
        );
    }
}

#[test]
fn plugins_page_layout_works_across_states_sidebars_and_themes() -> Result<(), String> {
    let mut app = open_plugins(1040.0, 720.0, true, |db| {
        seed_layout_plugins(&db.app_data().plugins_root())
    })?;
    app.press("nav-plugins");

    // OFF state hides management area.
    assert!(!app.has("plugins-management-area"));
    assert_plugin_nodes_fit_content(&app, &["plugins-risk-card", "plugins-injection-switch"]);

    // Confirm modal opens with positive bounds.
    app.press("plugins-injection-switch");
    let dialog_card = app.frame("plugins-confirm-card");
    let cancel_btn = app.frame("plugins-confirm-cancel");
    let accept_btn = app.frame("plugins-confirm-accept");
    assert!(
        dialog_card.size.width.0 > 0.0
            && dialog_card.size.height.0 > 0.0
            && cancel_btn.size.width.0 > 0.0
            && accept_btn.size.width.0 > 0.0,
        "expected positive dialog bounds: card={dialog_card:?}, cancel={cancel_btn:?}, accept={accept_btn:?}"
    );

    // Confirming enables management area and plugin cards across sidebar/viewport/theme changes.
    app.press("plugins-confirm-accept");
    app.press("plugin-settings-toggle-AlphaTool");
    let on_ids = [
        "plugins-risk-card",
        "plugins-injection-switch",
        "plugins-management-area",
        "plugins-toolbar",
        "plugins-open-folder",
        "plugins-get",
        "plugin-card-AlphaTool",
        "plugin-delete-AlphaTool",
        "plugin-settings-toggle-AlphaTool",
        "plugin-settings-panel-AlphaTool",
        "plugin-toggle-AlphaTool",
        "plugin-card-ZedPlugin",
        "plugin-delete-ZedPlugin",
        "plugin-toggle-ZedPlugin",
    ];
    let assert_non_overlapping = |app: &PluginsHarness, label: &str| {
        assert_plugin_nodes_fit_content(app, &on_ids);
        assert_setting_grid(app, label);
        let alpha_card = app.frame("plugin-card-AlphaTool");
        let zed_card = app.frame("plugin-card-ZedPlugin");
        assert!(
            zed_card.origin.y.0 >= alpha_card.origin.y.0 + alpha_card.size.height.0 - 1.0,
            "{label}: plugin cards overlapped: alpha={alpha_card:?}, zed={zed_card:?}"
        );
    };
    assert_non_overlapping(&app, "expanded 1040x720");
    assert_plugin_controls_match_design(&app, "expanded 1040x720");
    assert_eq!(
        app.primary_action_nodes(),
        vec!["plugins-get".to_owned()],
        "populated plugin list should keep 获取插件 as the single primary action"
    );

    app.set_viewport(1320.0, 870.0);
    assert_non_overlapping(&app, "expanded 1320x870");
    assert_three_setting_columns(&app, "expanded 1320x870");
    app.set_viewport(1040.0, 720.0);

    app.press("launcher-sidebar-toggle");
    assert_non_overlapping(&app, "collapsed 1040x720");

    app.set_viewport(520.0, 640.0);
    assert_non_overlapping(&app, "narrow 520x640");

    app.press("plugin-setting-select-AlphaTool-3");
    let options = app.frame("plugin-setting-option-AlphaTool-3-1");
    let content = app.frame("launcher-content");
    assert!(
        options.size.width.0 > 0.0
            && options.origin.x.0 >= -1.0
            && options.size.width.0 <= content.size.width.0 + 1.0,
        "narrow 520x640: enum options overflow: options={options:?}, content={content:?}"
    );
    app.press("plugin-setting-option-AlphaTool-3-1");
    assert_non_overlapping(&app, "narrow 520x640 enum selected");

    app.press("launcher-theme-toggle");
    assert_non_overlapping(&app, "dark theme 520x640");

    Ok(())
}

#[test]
fn plugin_delete_confirmation_and_get_dialog_scroll_at_760x600() -> Result<(), String> {
    let mut app = open_plugins(760.0, 600.0, true, |db| {
        seed_layout_plugins(&db.app_data().plugins_root())
    })?;
    app.press("nav-plugins");
    app.press("plugins-injection-switch");
    assert_eq!(app.text("plugins-confirm-accept"), "开启注入");
    assert!(!app.text("plugins-confirm-body").contains("确认"));
    app.press("plugins-confirm-accept");

    app.press("plugin-delete-AlphaTool");
    assert!(
        app.text("plugins-delete-body").contains("AlphaTool"),
        "删除插件确认必须写明目标插件名称"
    );
    assert_eq!(app.text("plugins-delete-confirm"), "删除插件");
    assert!(!app.text("plugins-delete-confirm").contains("确认"));
    app.press("plugins-delete-cancel");
    assert!(app.has("plugin-card-AlphaTool"));

    app.press("plugins-get");
    let dialog = app.frame("plugins-get-dialog");
    let card = app.frame("plugins-get-card");
    assert!(
        card.origin.y.0 >= -1.0
            && card.origin.y.0 + card.size.height.0 <= dialog.size.height.0 + 1.0
            && card.size.height.0 <= dialog.size.height.0,
        "760x600 下获取插件弹窗不应垂直溢出：card={card:?}, dialog={dialog:?}"
    );
    let scroll = app.frame("plugins-get-scroll");
    assert!(
        scroll.size.height.0 > 0.0 && scroll.size.width.0 > 0.0,
        "获取插件弹窗滚动区不应塌陷为零高度：{scroll:?}"
    );
    assert!(
        app.text("plugins-catalog-area").contains("预置插件仓库"),
        "获取插件弹窗必须显示预置插件仓库区块"
    );
    let card_abs = app.absolute_frame("plugins-get-card");
    for area in [
        "plugins-catalog-area",
        "plugins-url-area",
        "plugins-local-area",
    ] {
        let frame = app.frame(area);
        assert!(
            frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0,
            "获取插件弹窗内容区 {area} 必须可见：{frame:?}"
        );
        let area_abs = app.absolute_frame(area);
        assert!(
            area_abs.origin.y.0 >= card_abs.origin.y.0 - 1.0
                && area_abs.origin.y.0 + area_abs.size.height.0
                    <= card_abs.origin.y.0 + card_abs.size.height.0 + 1.0
                && area_abs.origin.x.0 >= card_abs.origin.x.0 - 1.0
                && area_abs.origin.x.0 + area_abs.size.width.0
                    <= card_abs.origin.x.0 + card_abs.size.width.0 + 1.0,
            "获取插件弹窗内容区 {area} 应在弹窗卡片内：area={area_abs:?}, card={card_abs:?}"
        );
    }
    let catalog = app.frame("plugins-catalog-area");
    assert!(
        catalog.origin.y.0 >= 0.0
            && catalog.origin.y.0 + catalog.size.height.0 <= scroll.size.height.0 + 1.0,
        "预置插件仓库应出现在弹窗滚动区可视范围内：catalog={catalog:?}, scroll={scroll:?}"
    );
    app.press("plugins-get-close");

    app.press("plugin-delete-AlphaTool");
    app.press("plugins-delete-confirm");
    assert!(!app.has("plugin-card-AlphaTool"));
    Ok(())
}

fn assert_builtin_header_layout(app: &PluginsHarness, label: &str) {
    let card = app.absolute_frame("plugins-builtin-agent");
    let header = app.absolute_frame("plugins-builtin-agent-header");
    let title = app.absolute_frame("plugins-builtin-agent-name");
    let switch = app.absolute_frame("plugin-toggle-GenshinGoAgent");
    let meta = app.absolute_frame("plugins-builtin-agent-meta");
    assert!(
        title.size.width.0 > 0.0 && title.size.height.0 > 0.0 && switch.size.width.0 > 0.0,
        "{label}: expected positive built-in title/switch bounds: title={title:?}, switch={switch:?}"
    );
    let title_center_y = title.origin.y.0 + title.size.height.0 / 2.0;
    let switch_center_y = switch.origin.y.0 + switch.size.height.0 / 2.0;
    assert!(
        (title_center_y - switch_center_y).abs() <= 6.0,
        "{label}: built-in title and switch must share the top row: title={title:?}, switch={switch:?}, header={header:?}"
    );
    assert!(
        title.origin.x.0 + title.size.width.0 <= switch.origin.x.0 - 1.0,
        "{label}: built-in title must not overlap the switch: title={title:?}, switch={switch:?}"
    );
    assert!(
        switch.origin.x.0 + switch.size.width.0 <= card.origin.x.0 + card.size.width.0 + 1.0,
        "{label}: built-in switch must stay right-aligned inside the card: switch={switch:?}, card={card:?}"
    );
    assert!(
        meta.origin.y.0 >= header.origin.y.0 + header.size.height.0 - 1.0,
        "{label}: built-in badge/version meta row must sit below the title row: meta={meta:?}, header={header:?}"
    );
}

#[test]
fn builtin_agent_card_uses_one_status_and_keeps_switch_beside_title_across_viewports()
-> Result<(), String> {
    let mut app = open_plugins(760.0, 600.0, false, |_| Ok(()))?;
    app.press("nav-plugins");

    assert_eq!(
        app.text("plugins-builtin-agent-status"),
        "注入总开关已关闭，代理未加载"
    );
    assert_eq!(app.text("plugins-builtin-agent-badge"), "内置");
    assert_eq!(
        app.text("plugins-builtin-agent-version"),
        format!("v{}", crate::game_proxy::AGENT_VERSION)
    );
    assert!(
        app.text("plugins-builtin-agent-guide").contains("启用注入"),
        "master-off guidance must appear once"
    );
    let card_text = app.text("plugins-builtin-agent");
    assert_eq!(
        card_text.matches("注入总开关已关闭，代理未加载").count(),
        1,
        "built-in card must not repeat the disabled status: {card_text}"
    );
    for forbidden in ["协议", "随启动器更新", "代理状态：", "请开启上方"] {
        assert!(
            !card_text.contains(forbidden),
            "built-in card must not contain '{forbidden}': {card_text}"
        );
    }
    for width in [760.0_f32, 1040.0, 1920.0, 520.0] {
        app.set_viewport(width, if width <= 600.0 { 600.0 } else { 800.0 });
        assert_builtin_header_layout(&app, &format!("master off {width}px"));
        assert_plugin_nodes_fit_content(
            &app,
            &[
                "plugins-builtin-agent",
                "plugins-builtin-agent-header",
                "plugins-builtin-agent-meta",
                "plugins-builtin-agent-status",
            ],
        );
    }

    app.set_viewport(760.0, 600.0);
    app.press("plugins-injection-switch");
    app.press("plugins-confirm-accept");
    assert_eq!(
        app.text("plugins-builtin-agent-status"),
        "已启用，等待游戏内代理连接"
    );
    assert!(!app.has("plugins-builtin-agent-guide"));
    assert_builtin_header_layout(&app, "enabled 760px");

    app.press("plugin-toggle-GenshinGoAgent");
    assert_eq!(
        app.text("plugins-builtin-agent-status"),
        "代理已停用，未随游戏加载"
    );
    assert!(!app.has("plugins-builtin-agent-guide"));
    assert_builtin_header_layout(&app, "agent stopped 760px");
    Ok(())
}

#[test]
fn empty_plugin_list_exposes_single_primary_get_cta_and_opens_dialog() -> Result<(), String> {
    let mut app = open_plugins(760.0, 600.0, true, |_| Ok(()))?;
    app.press("nav-plugins");
    app.press("plugins-injection-switch");
    app.press("plugins-confirm-accept");

    assert!(app.has("plugins-empty-state"));
    assert!(app.has("plugins-empty-cta"));
    assert_eq!(app.text("plugins-empty-cta"), "获取插件");
    let toolbar_get = app.frame("plugins-get");
    assert!(
        (toolbar_get.size.height.0 - 36.0).abs() < 1.0,
        "toolbar 获取插件 keeps the 36px button height when degraded to secondary: {toolbar_get:?}"
    );
    assert_eq!(
        app.primary_action_nodes(),
        vec!["plugins-empty-cta".to_owned()],
        "empty plugin list must expose exactly one primary CTA"
    );
    let copy = app.visible_texts().join("\n");
    assert!(
        !copy.contains("协议") && !copy.contains("随启动器更新"),
        "plugins page must not leak protocol/version jargon: {copy}"
    );

    app.press("plugins-empty-cta");
    assert!(
        app.has("plugins-get-dialog"),
        "empty-state 获取插件 CTA must open the acquisition dialog"
    );
    app.press("plugins-get-close");
    assert!(!app.has("plugins-get-dialog"));

    app.press("plugins-get");
    assert!(
        app.has("plugins-get-dialog"),
        "degraded toolbar 获取插件 button must still open the acquisition dialog"
    );
    app.press("plugins-get-close");
    assert!(!app.has("plugins-get-dialog"));
    Ok(())
}
