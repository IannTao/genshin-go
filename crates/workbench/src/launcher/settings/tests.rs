use super::super::page_harness::{
    PageDataState, PageHarness, TempDirGuard, TestDesktopHost, TestElevation, assert_inside,
};
use super::super::sidebar;
use super::*;
use crate::launcher::{
    DesktopHost, ElevatedRestartError, ElevationStatus, LoginItemState, StartupElevationBlock,
};
use crate::local_db::{AppDataDir, LocalDb};
use nsh_core::{Bounds, Points, prelude::*};
use std::{
    cell::RefCell,
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    rc::Rc,
};

thread_local! {
    static SEEDED_LOGIN_ITEM: RefCell<Option<LoginItemState>> = const { RefCell::new(None) };
    static SEEDED_ELEVATION: RefCell<TestElevation> = RefCell::new(TestElevation::default());
}

fn seed_login_item(state: LoginItemState) {
    SEEDED_LOGIN_ITEM.with(|seed| *seed.borrow_mut() = Some(state));
}

fn take_seeded_login_item() -> LoginItemState {
    SEEDED_LOGIN_ITEM.with(|seed| seed.borrow_mut().take().unwrap_or(LoginItemState::Disabled))
}

fn seed_elevation(
    status: ElevationStatus,
    outcome: Result<(), ElevatedRestartError>,
    block: Option<StartupElevationBlock>,
) {
    SEEDED_ELEVATION.with(|seed| {
        *seed.borrow_mut() = TestElevation {
            status,
            outcome,
            block,
        };
    });
}

fn take_seeded_elevation() -> TestElevation {
    SEEDED_ELEVATION.with(|seed| std::mem::take(&mut *seed.borrow_mut()))
}

struct LayoutHarness {
    ui: PageHarness,
    root: Rc<TempDirGuard>,
    desktop: Rc<TestDesktopHost>,
    persist_settings: bool,
}

impl Deref for LayoutHarness {
    type Target = PageHarness;

    fn deref(&self) -> &Self::Target {
        &self.ui
    }
}

impl DerefMut for LayoutHarness {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.ui
    }
}

impl LayoutHarness {
    fn open(
        width: f32,
        height: f32,
        _discovered: Vec<PathBuf>,
        _saved: Option<PathBuf>,
        _uids: &[String],
    ) -> Result<Self, String> {
        Self::open_prepared_at(width, height, false, |_| Ok(()))
    }

    fn open_persisting(
        width: f32,
        height: f32,
        _discovered: Vec<PathBuf>,
        _saved: Option<PathBuf>,
        _uids: &[String],
    ) -> Result<Self, String> {
        Self::open_prepared_at(width, height, true, |_| Ok(()))
    }

    fn open_prepared(
        width: f32,
        height: f32,
        _discovered: Vec<PathBuf>,
        _saved: Option<PathBuf>,
        prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
    ) -> Result<Self, String> {
        Self::open_prepared_at(width, height, false, prepare)
    }

    fn open_prepared_persisting(
        width: f32,
        height: f32,
        _discovered: Vec<PathBuf>,
        _saved: Option<PathBuf>,
        prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
    ) -> Result<Self, String> {
        Self::open_prepared_at(width, height, true, prepare)
    }

    fn open_prepared_at(
        width: f32,
        height: f32,
        persist_settings: bool,
        prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
    ) -> Result<Self, String> {
        let root = Rc::new(TempDirGuard::new("settings-page")?);
        Self::open_at(width, height, root, persist_settings, Some(prepare))
    }

    fn open_at(
        width: f32,
        height: f32,
        root: Rc<TempDirGuard>,
        persist_settings: bool,
        prepare: Option<impl FnOnce(&LocalDb) -> Result<(), String>>,
    ) -> Result<Self, String> {
        let app_data = AppDataDir::new(&root.0)?;
        {
            let db = LocalDb::open(app_data)?;
            if let Some(prepare) = prepare {
                prepare(&db)?;
            }
        }
        let desktop = Rc::new(
            TestDesktopHost::new(Vec::new(), false)
                .with_login(take_seeded_login_item())
                .with_elevation(take_seeded_elevation()),
        );
        let root_path = root.0.clone();
        let desktop_host: Rc<dyn DesktopHost> = Rc::clone(&desktop) as Rc<dyn DesktopHost>;
        let desktop_for_view = Rc::clone(&desktop_host);
        let ui = PageHarness::open(width, height, move || {
            let _keyboard = genshin_go_ui::keyboard::KeyboardFocus::install();
            let app_data = AppDataDir::new(&root_path).map_err(|error| error.clone());
            let settings = match &app_data {
                Ok(directory) if persist_settings => {
                    crate::settings::Settings::open(&directory.settings_path())
                }
                _ => crate::settings::Settings::memory(),
            };
            let library = super::super::open_library(&app_data);
            let mut runtime = SettingsRuntime::new(&settings, &app_data, library);
            #[cfg(target_os = "windows")]
            {
                let service = super::super::start_app_update(&app_data, &runtime);
                runtime.set_app_update(service);
            }
            let appearance = runtime.preferences();
            appearance.mount_startup_launch(Some(Rc::clone(&desktop_for_view)));
            let page = signal(super::super::Page::Settings);
            let runtime_for_page = runtime.clone();
            let desktop_for_page = Some(Rc::clone(&desktop_for_view));
            let panel = sidebar::panel(page, super::super::Page::Settings, appearance, move || {
                settings_page(
                    runtime_for_page.preferences(),
                    runtime_for_page,
                    desktop_for_page,
                )
            });
            super::super::page_harness::shell_layout(appearance, page, true, panel)
        });
        Ok(Self {
            ui,
            root,
            desktop,
            persist_settings,
        })
    }

    fn reopen(&self, width: f32, height: f32) -> Result<Self, String> {
        Self::open_at(
            width,
            height,
            Rc::clone(&self.root),
            self.persist_settings,
            None::<fn(&LocalDb) -> Result<(), String>>,
        )
    }

    fn login_item_calls(&self) -> Vec<bool> {
        self.desktop.login_item_calls()
    }

    fn login_item_state(&self) -> LoginItemState {
        self.desktop.login_item_state()
    }

    fn set_system_login_item(&self, state: LoginItemState) {
        self.desktop.set_login_item_state(state);
    }

    fn elevation_restarts(&self) -> u32 {
        self.desktop.elevation_restarts()
    }

    fn set_elevation_outcome(&self, outcome: Result<(), ElevatedRestartError>) {
        self.desktop.set_elevation_outcome(outcome);
    }
}

const SETTINGS_TAB_IDS: [(&str, &str); 4] = [
    ("settings-tab-general", "settings-tab-indicator-general"),
    ("settings-tab-update", "settings-tab-indicator-update"),
    ("settings-tab-library", "settings-tab-indicator-library"),
    ("settings-tab-about", "settings-tab-indicator-about"),
];
#[test]
fn settings_underline_tabs_stay_aligned_across_widths_sidebar_states_and_themes()
-> Result<(), String> {
    for (width, height, label) in [(1040.0, 720.0, "wide 1040"), (760.0, 720.0, "narrow 760")] {
        let mut app = LayoutHarness::open(width, height, Vec::new(), None, &[])?;
        app.press("nav-settings");
        let light_expanded = assert_settings_tabs(&app, &format!("{label} light expanded"));

        app.press("launcher-sidebar-toggle");
        let light_collapsed = assert_settings_tabs(&app, &format!("{label} light collapsed"));

        app.press("launcher-theme-toggle");
        let dark_collapsed = assert_settings_tabs(&app, &format!("{label} dark collapsed"));

        app.press("launcher-sidebar-toggle");
        let dark_expanded = assert_settings_tabs(&app, &format!("{label} dark expanded"));

        assert_same_tab_geometry(&light_expanded, &dark_expanded, "expanded theme", true);
        assert_same_tab_geometry(&light_collapsed, &dark_collapsed, "collapsed theme", true);
        assert_same_tab_geometry(&light_expanded, &light_collapsed, "sidebar state", false);
        app.assert_prefix_within_viewport("settings-", width);
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn seed_app_update_ready_state(db: &LocalDb) -> Result<(), String> {
    let updates = db.app_data().root().join("updates");
    let rollback_dir = updates.join("rollback");
    std::fs::create_dir_all(&rollback_dir).map_err(|error| error.to_string())?;
    let archive = updates.join("1.0.1.zip");
    std::fs::write(&archive, b"archive").map_err(|error| error.to_string())?;
    let rollback = rollback_dir.join("Genshin-Go-0.9.9.zip");
    std::fs::write(&rollback, b"rollback").map_err(|error| error.to_string())?;
    let hex = |byte: char| std::iter::repeat_n(byte, 64).collect::<String>();
    let state = serde_json::json!({
        "phase": "ready",
        "last_check_at": 1_800_000_000_i64,
        "version": "1.0.1",
        "notes": "一、更新内容\n二、修复问题\n三、体验优化\n四、界面调整\n五、性能改进\n六、已知问题\n七、更多说明",
        "total_bytes": 12_345_678_u64,
        "downloaded_bytes": 12_345_678_u64,
        "downloaded_version": "1.0.1",
        "downloaded_path": archive.to_string_lossy(),
        "sha256": hex('a'),
        "previous_version": "0.9.9",
        "rollback_path": rollback.to_string_lossy(),
        "rollback_sha256": hex('b'),
    });
    std::fs::write(
        updates.join("state.json"),
        serde_json::to_vec(&state).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}

#[cfg(target_os = "windows")]
fn assert_update_tab_layout(app: &LayoutHarness, width: f32, label: &str) {
    assert_settings_tabs(app, label);
    app.assert_prefix_within_viewport("update-", width);
    app.assert_prefix_within_viewport("settings-", width);
}

#[cfg(target_os = "windows")]
#[test]
fn update_tab_cards_fit_wide_narrow_themes_and_sidebar_states() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared(1040.0, 900.0, Vec::new(), None, |db| {
        seed_app_update_ready_state(db)
    })?;
    app.press("nav-settings");
    app.press("settings-tab-update");

    assert!(
        app.text("update-status").starts_with("版本 1.0.1 已下载"),
        "seeded ready state must surface in the status row: {}",
        app.text("update-status")
    );
    assert!(app.has("update-install"));
    assert!(app.has("update-install-on-quit"));
    assert!(app.has("update-skip"));
    app.press("update-notes-toggle");
    assert!(app.has("update-notes"));
    assert!(app.text("update-notes").contains("一、更新内容"));
    assert!(
        app.text("update-notes").lines().count() <= 6,
        "notes must stay within six lines"
    );
    assert!(app.has("update-rollback"));
    app.press("update-rollback");
    assert!(app.has("update-rollback-dialog"));
    assert_eq!(
        app.label("update-rollback-accept"),
        "回滚",
        "confirmation buttons must name the action without a redundant 确认 prefix"
    );
    app.press("update-rollback-cancel");
    assert!(!app.has("update-rollback-dialog"));

    for (width, height) in [(1040.0, 900.0), (760.0, 720.0)] {
        app.set_viewport(width, height);
        app.press("settings-tab-update");
        assert_update_tab_layout(&app, width, &format!("{width} light expanded"));
        app.press("launcher-sidebar-toggle");
        assert_update_tab_layout(&app, width, &format!("{width} light collapsed"));
        app.press("launcher-theme-toggle");
        assert_update_tab_layout(&app, width, &format!("{width} dark collapsed"));
        app.press("launcher-sidebar-toggle");
        assert_update_tab_layout(&app, width, &format!("{width} dark expanded"));
        app.press("launcher-theme-toggle");
    }
    Ok(())
}

fn assert_same_tab_geometry(
    first: &[(Bounds<Points>, Bounds<Points>)],
    second: &[(Bounds<Points>, Bounds<Points>)],
    label: &str,
    compare_origin: bool,
) {
    assert_eq!(first.len(), second.len(), "{label}: tab count changed");
    for (index, ((first_tab, first_mark), (second_tab, second_mark))) in
        first.iter().zip(second).enumerate()
    {
        let same_size = |a: &Bounds<Points>, b: &Bounds<Points>| {
            (a.size.width.0 - b.size.width.0).abs() < 0.5
                && (a.size.height.0 - b.size.height.0).abs() < 0.5
        };
        let same_origin = |a: &Bounds<Points>, b: &Bounds<Points>| {
            (a.origin.x.0 - b.origin.x.0).abs() < 0.5 && (a.origin.y.0 - b.origin.y.0).abs() < 0.5
        };
        assert!(
            same_size(first_tab, second_tab)
                && same_size(first_mark, second_mark)
                && (!compare_origin
                    || (same_origin(first_tab, second_tab)
                        && same_origin(first_mark, second_mark))),
            "{label}: tab {index} geometry changed: first={first_tab:?}/{first_mark:?}, second={second_tab:?}/{second_mark:?}"
        );
    }
}

fn assert_settings_tabs(app: &LayoutHarness, label: &str) -> Vec<(Bounds<Points>, Bounds<Points>)> {
    let content = app.absolute_frame("launcher-content");
    let tabs = app.absolute_frame("settings-tabs");
    assert_inside(tabs, content, &format!("{label} tabs"));
    let mut frames = Vec::new();
    let mut previous_right = tabs.origin.x.0;
    for (tab_id, indicator_id) in SETTINGS_TAB_IDS {
        let tab = app.absolute_frame(tab_id);
        let indicator = app.absolute_frame(indicator_id);
        assert_inside(tab, tabs, &format!("{label} {tab_id}"));
        assert_inside(indicator, tab, &format!("{label} {indicator_id}"));
        assert!(
            tab.origin.x.0 + 0.5 >= previous_right,
            "{label}: {tab_id} overlaps the previous tab: {tab:?}"
        );
        assert!(
            (indicator.origin.x.0 - tab.origin.x.0).abs() < 0.5
                && (indicator.size.width.0 - tab.size.width.0).abs() < 0.5
                && (indicator.origin.y.0 + indicator.size.height.0
                    - (tab.origin.y.0 + tab.size.height.0))
                    .abs()
                    < 0.5,
            "{label}: {indicator_id} must span the bottom edge of {tab_id}: indicator={indicator:?}, tab={tab:?}"
        );
        previous_right = tab.origin.x.0 + tab.size.width.0;
        frames.push((tab, indicator));
    }
    assert!(
        frames
            .iter()
            .all(|(frame, _)| (frame.origin.y.0 - frames[0].0.origin.y.0).abs() < 0.5),
        "{label}: every underline tab must share one row: {frames:?}"
    );
    frames
}

#[test]
fn settings_tabs_support_roving_focus_with_arrow_keys() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    app.press("settings-tab-general");

    app.press_key("right")?;
    app.press_key("enter")?;
    assert!(
        app.has("settings-updates"),
        "Right arrow then Enter must activate the next settings tab"
    );

    app.press_key("left")?;
    app.press_key("enter")?;
    assert!(
        app.has("settings-general"),
        "Left arrow then Enter must activate the previous settings tab"
    );

    app.press("settings-tab-general");
    app.press_key("left")?;
    app.press_key("enter")?;
    assert!(
        app.has("settings-about"),
        "Left arrow from the first tab must wrap to the last settings tab"
    );

    app.press_key("right")?;
    app.press_key("enter")?;
    assert!(
        app.has("settings-general"),
        "Right arrow from the last tab must wrap to the first settings tab"
    );
    Ok(())
}

#[test]
fn general_settings_groups_fields_and_keeps_long_notes_collapsed() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");

    assert!(app.has("settings-card-appearance"));
    assert!(app.has("settings-card-startup"));
    assert!(!app.has("settings-startup-learn-more"));
    assert!(
        app.text("settings-startup-learn-more-toggle")
            .contains("了解更多"),
        "long explanations must sit behind a 了解更多 disclosure"
    );

    app.press("settings-startup-learn-more-toggle");
    assert!(app.has("settings-startup-learn-more"));
    let details = app.text("settings-startup-learn-more");
    assert!(details.contains("保留原命令行参数与工作目录"), "{details}");
    assert!(details.contains("不会自动反复弹窗"), "{details}");
    assert!(details.contains("登录启动时保持普通权限"), "{details}");
    assert!(details.contains("隔离数据目录"), "{details}");
    Ok(())
}

#[test]
fn settings_appearance_updates_in_place_via_topbar_toggle() -> Result<(), String> {
    for (width, height) in [(1040.0, 720.0), (760.0, 600.0)] {
        let mut app = LayoutHarness::open_persisting(
            width,
            height,
            Vec::new(),
            Some(PathBuf::from(r"D:\Genshin")),
            &[],
        )?;
        app.press("nav-settings");
        app.press("theme-option-light");
        assert_eq!(app.label("launcher-theme-toggle"), "切换深色模式");

        app.press("launcher-theme-toggle");
        assert_eq!(
            app.label("launcher-theme-toggle"),
            "切换浅色模式",
            "topbar toggle must switch theme in place without leaving Settings"
        );
        app.assert_prefix_within_viewport("settings-", width);
        app.assert_prefix_within_viewport("theme-option-", width);

        app.press("launcher-theme-toggle");
        assert_eq!(
            app.label("launcher-theme-toggle"),
            "切换深色模式",
            "second topbar toggle must restore light mode"
        );

        app.press("theme-option-system");
        let followed = app.label("launcher-theme-toggle");
        assert!(
            followed == "切换浅色模式" || followed == "切换深色模式",
            "follow-system must resolve to a concrete host appearance: {followed}"
        );
        assert_eq!(
            settings_document(&app.root.0)?
                .get("appearance")
                .and_then(|value| value.get("theme"))
                .and_then(serde_json::Value::as_str),
            Some("system")
        );
    }
    Ok(())
}

fn settings_document(root: &Path) -> Result<serde_json::Value, String> {
    let text = std::fs::read_to_string(root.join("settings.json"))
        .map_err(|error| format!("read settings: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("parse settings: {error}"))
}

#[test]
fn startup_card_reads_system_login_item_and_applies_changes() -> Result<(), String> {
    seed_login_item(LoginItemState::Disabled);
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    app.run_tasks();

    assert!(app.has("startup-launch-at-login"));
    assert!(
        app.text("startup-login-status").contains("未开启"),
        "{}",
        app.text("startup-login-status")
    );

    app.press("startup-launch-at-login");
    app.run_tasks();
    assert_eq!(app.login_item_calls(), vec![true]);
    assert_eq!(app.login_item_state(), LoginItemState::Enabled);
    assert!(
        app.text("startup-login-status").contains("已开启"),
        "{}",
        app.text("startup-login-status")
    );

    app.press("startup-launch-at-login");
    app.run_tasks();
    assert_eq!(app.login_item_calls(), vec![true, false]);
    assert_eq!(app.login_item_state(), LoginItemState::Disabled);
    assert!(
        app.text("startup-login-status").contains("未开启"),
        "{}",
        app.text("startup-login-status")
    );

    // An external change to the system login item is read again on refresh;
    // the stored settings never cache it.
    app.set_system_login_item(LoginItemState::Enabled);
    app.press("startup-login-refresh");
    app.run_tasks();
    assert_eq!(app.login_item_calls(), vec![true, false]);
    assert!(
        app.text("startup-login-status").contains("已开启"),
        "{}",
        app.text("startup-login-status")
    );
    Ok(())
}

#[test]
fn startup_card_explains_an_unavailable_login_item_without_calling_it() -> Result<(), String> {
    seed_login_item(LoginItemState::Unavailable);
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    app.run_tasks();

    assert!(
        app.text("startup-login-status").contains("不可用"),
        "{}",
        app.text("startup-login-status")
    );
    app.press("startup-launch-at-login");
    app.run_tasks();
    assert_eq!(app.login_item_calls(), Vec::<bool>::new());
    assert!(
        app.text("startup-login-status").contains("不可用"),
        "{}",
        app.text("startup-login-status")
    );
    Ok(())
}

#[test]
fn startup_admin_toggle_persists_requests_restart_and_declines_once() -> Result<(), String> {
    seed_elevation(ElevationStatus::Standard, Ok(()), None);
    let mut app = LayoutHarness::open_persisting(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    app.run_tasks();
    assert!(app.has("startup-launch-as-admin"));
    assert!(
        app.text("startup-admin-status").contains("普通权限"),
        "{}",
        app.text("startup-admin-status")
    );
    assert_eq!(app.elevation_restarts(), 0);

    app.press("startup-launch-as-admin");
    app.run_tasks();
    assert_eq!(app.elevation_restarts(), 1);
    assert!(
        app.text("startup-admin-status")
            .contains("正在请求以管理员身份重启启动器"),
        "{}",
        app.text("startup-admin-status")
    );
    assert_eq!(
        settings_document(&app.root.0)?
            .get("startup")
            .and_then(|value| value.get("launch_as_admin"))
            .and_then(serde_json::Value::as_bool),
        Some(true)
    );

    // Reopening simulates a fresh launch with the saved switch enabled: the
    // startup check requests elevation once, and a declined UAC becomes a
    // recorded state with a clear notice instead of retrying.
    seed_elevation(
        ElevationStatus::Standard,
        Err(ElevatedRestartError::Cancelled),
        None,
    );
    let mut reopened = app.reopen(1040.0, 720.0)?;
    reopened.press("nav-settings");
    reopened.run_tasks();
    assert_eq!(reopened.elevation_restarts(), 1);
    let declined = reopened.text("startup-admin-status");
    assert!(declined.contains("已取消管理员权限请求"), "{declined}");
    assert!(declined.contains("不会自动重试"), "{declined}");

    // Waiting and running tasks again never retries the declined request.
    for _ in 0..4 {
        reopened.run_tasks();
    }
    assert_eq!(reopened.elevation_restarts(), 1);

    // The explicit restart action is still allowed after a decline.
    reopened.set_elevation_outcome(Ok(()));
    reopened.press("startup-admin-restart");
    reopened.run_tasks();
    assert_eq!(reopened.elevation_restarts(), 2);
    assert!(
        reopened
            .text("startup-admin-status")
            .contains("正在请求以管理员身份重启启动器"),
        "{}",
        reopened.text("startup-admin-status")
    );
    Ok(())
}

#[test]
fn startup_admin_restart_enables_after_a_declined_request_without_remount() -> Result<(), String> {
    seed_elevation(
        ElevationStatus::Standard,
        Err(ElevatedRestartError::Cancelled),
        None,
    );
    let mut app = LayoutHarness::open_persisting(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    app.run_tasks();
    assert_eq!(app.elevation_restarts(), 0);

    app.press("startup-launch-as-admin");
    app.run_tasks();
    assert_eq!(app.elevation_restarts(), 1);
    assert!(
        app.text("startup-admin-status")
            .contains("已取消管理员权限请求"),
        "{}",
        app.text("startup-admin-status")
    );

    // The button was built disabled while the switch was off: changing the
    // preference and the request phase must re-enable it in place.
    app.press("startup-admin-restart");
    app.run_tasks();
    assert_eq!(app.elevation_restarts(), 2);
    Ok(())
}

#[test]
fn startup_admin_already_elevated_never_prompts_and_failure_keeps_instance_usable()
-> Result<(), String> {
    seed_elevation(ElevationStatus::Elevated, Ok(()), None);
    let mut app = LayoutHarness::open_persisting(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    app.run_tasks();
    app.press("startup-launch-as-admin");
    app.run_tasks();
    assert_eq!(app.elevation_restarts(), 0);
    assert!(
        app.text("startup-admin-status").contains("无需重复提权"),
        "{}",
        app.text("startup-admin-status")
    );

    seed_elevation(
        ElevationStatus::Standard,
        Err(ElevatedRestartError::Failed(
            "系统拒绝启动管理员实例".into(),
        )),
        None,
    );
    let reopened = app.reopen(1040.0, 720.0)?;
    let mut reopened = reopened;
    reopened.press("nav-settings");
    reopened.run_tasks();
    assert_eq!(reopened.elevation_restarts(), 1);
    let failed = reopened.text("startup-admin-status");
    assert!(failed.contains("无法以管理员身份重启启动器"), "{failed}");
    assert!(failed.contains("本次仍以普通权限运行"), "{failed}");
    assert!(reopened.has("startup-admin-restart"));
    Ok(())
}

#[test]
fn startup_admin_login_launch_stays_standard_until_manual_restart() -> Result<(), String> {
    seed_elevation(ElevationStatus::Standard, Ok(()), None);
    let mut app = LayoutHarness::open_persisting(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    app.run_tasks();
    app.press("startup-launch-as-admin");
    app.run_tasks();
    assert_eq!(app.elevation_restarts(), 1);

    // Next launch carries the login-item marker: keep this instance standard
    // and do not show a UAC prompt at logon.
    seed_elevation(
        ElevationStatus::Standard,
        Ok(()),
        Some(StartupElevationBlock::LaunchedAtLogin),
    );
    let mut logged_in = app.reopen(1040.0, 720.0)?;
    logged_in.press("nav-settings");
    logged_in.run_tasks();
    assert_eq!(logged_in.elevation_restarts(), 0);
    let login_notice = logged_in.text("startup-admin-status");
    assert!(login_notice.contains("开机自启启动"), "{login_notice}");
    assert!(
        login_notice.contains("不会在登录时弹出 UAC"),
        "{login_notice}"
    );

    logged_in.press("startup-admin-restart");
    logged_in.run_tasks();
    assert_eq!(logged_in.elevation_restarts(), 1);
    assert!(
        logged_in
            .text("startup-admin-status")
            .contains("正在请求以管理员身份重启启动器"),
        "{}",
        logged_in.text("startup-admin-status")
    );

    seed_elevation(
        ElevationStatus::Standard,
        Ok(()),
        Some(StartupElevationBlock::HandoffLoopGuard),
    );
    let mut looped = logged_in.reopen(1040.0, 720.0)?;
    looped.press("nav-settings");
    looped.run_tasks();
    assert_eq!(looped.elevation_restarts(), 0);
    assert!(
        looped
            .text("startup-admin-status")
            .contains("已停止自动重试"),
        "{}",
        looped.text("startup-admin-status")
    );
    Ok(())
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one end-to-end flow covers default, presets, clamping, invalid input, and reopen persistence"
)]
fn window_size_controls_persist_defaults_clamp_and_explain_launch_effect() -> Result<(), String> {
    let mut app = LayoutHarness::open_persisting(1040.0, 900.0, Vec::new(), None, &[])?;
    app.press("nav-settings");

    assert!(app.has("settings-window-size"));
    assert!(app.has("window-size-1920x1080"));
    assert!(app.has("window-size-1280x720"));
    let note = app.text("window-size-note");
    assert!(note.contains("默认 1920 × 1080"), "{note}");
    assert!(note.contains("最小 760 × 600"), "{note}");
    assert!(note.contains("下次启动应用时生效"), "{note}");

    app.press("window-size-save");
    assert_eq!(
        settings_document(&app.root.0)?
            .pointer("/window/width")
            .and_then(serde_json::Value::as_u64),
        Some(1920)
    );
    assert_eq!(
        settings_document(&app.root.0)?
            .pointer("/window/height")
            .and_then(serde_json::Value::as_u64),
        Some(1080)
    );
    let message = app.text("window-size-message");
    assert!(message.contains("1920 × 1080"), "{message}");
    assert!(message.contains("下次启动应用时生效"), "{message}");

    app.press("window-size-1280x720");
    assert_eq!(
        settings_document(&app.root.0)?
            .pointer("/window/width")
            .and_then(serde_json::Value::as_u64),
        Some(1280)
    );
    assert_eq!(
        settings_document(&app.root.0)?
            .pointer("/window/height")
            .and_then(serde_json::Value::as_u64),
        Some(720)
    );

    app.type_text("window-size-width-input", "100");
    app.type_text("window-size-height-input", "80");
    app.press("window-size-save");
    assert_eq!(
        settings_document(&app.root.0)?
            .pointer("/window/width")
            .and_then(serde_json::Value::as_u64),
        Some(760)
    );
    assert_eq!(
        settings_document(&app.root.0)?
            .pointer("/window/height")
            .and_then(serde_json::Value::as_u64),
        Some(600)
    );
    let clamped = app.text("window-size-message");
    assert!(clamped.contains("760 × 600"), "{clamped}");
    assert!(clamped.contains("下次启动应用时生效"), "{clamped}");

    app.type_text("window-size-width-input", "abc");
    app.type_text("window-size-height-input", "600");
    app.press("window-size-save");
    assert!(
        app.text("window-size-message").contains("整数像素"),
        "{}",
        app.text("window-size-message")
    );
    assert_eq!(
        settings_document(&app.root.0)?
            .pointer("/window/width")
            .and_then(serde_json::Value::as_u64),
        Some(760)
    );

    app.type_text("window-size-width-input", "1360");
    app.type_text("window-size-height-input", "768");
    app.press("window-size-save");
    assert_eq!(
        settings_document(&app.root.0)?
            .pointer("/window/width")
            .and_then(serde_json::Value::as_u64),
        Some(1360)
    );
    assert_eq!(
        settings_document(&app.root.0)?
            .pointer("/window/height")
            .and_then(serde_json::Value::as_u64),
        Some(768)
    );
    let saved = app.text("window-size-message");
    assert!(saved.contains("1360 × 768"), "{saved}");

    let mut reopened = app.reopen(1040.0, 900.0)?;
    reopened.press("nav-settings");
    assert!(!reopened.has("window-size-message"));
    reopened.press("window-size-save");
    assert_eq!(
        settings_document(&reopened.root.0)?
            .pointer("/window/width")
            .and_then(serde_json::Value::as_u64),
        Some(1360)
    );
    assert_eq!(
        settings_document(&reopened.root.0)?
            .pointer("/window/height")
            .and_then(serde_json::Value::as_u64),
        Some(768)
    );
    let reopened_message = reopened.text("window-size-message");
    assert!(
        reopened_message.contains("1360 × 768"),
        "{reopened_message}"
    );
    Ok(())
}

#[test]
fn settings_appearance_and_update_preferences_survive_reopen() -> Result<(), String> {
    let mut app = LayoutHarness::open_persisting(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    app.press("theme-option-dark");
    app.press("sidebar-option-collapsed");
    app.press("startup-close-tray");
    app.press("settings-tab-library");
    app.press("encyclopedia-auto-check");

    let stored = settings_document(&app.root.0)?;
    assert_eq!(
        stored
            .get("appearance")
            .and_then(|value| value.get("theme"))
            .and_then(serde_json::Value::as_str),
        Some("dark")
    );
    assert_eq!(
        stored
            .get("appearance")
            .and_then(|value| value.get("sidebar_collapsed"))
            .and_then(serde_json::Value::as_bool),
        Some(true)
    );
    assert_eq!(
        stored
            .get("startup")
            .and_then(|value| value.get("on_close"))
            .and_then(serde_json::Value::as_str),
        Some("tray")
    );
    assert_eq!(
        stored
            .get("updates")
            .and_then(|value| value.get("encyclopedia"))
            .and_then(|value| value.get("auto_check"))
            .and_then(serde_json::Value::as_bool),
        Some(false)
    );

    let reopened = app.reopen(1040.0, 720.0)?;
    assert_eq!(reopened.label("launcher-theme-toggle"), "切换浅色模式");
    assert_eq!(reopened.label("launcher-sidebar-toggle"), "展开侧栏");
    reopened.assert_prefix_within_viewport("launcher-", 1040.0);
    Ok(())
}

#[test]
fn a_failed_settings_write_keeps_the_previous_signal_value() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared_persisting(1040.0, 720.0, Vec::new(), None, |db| {
        let path = db.app_data().settings_path();
        std::fs::create_dir(&path).map_err(|error| error.to_string())?;
        std::fs::write(path.join("blocks-replacement"), b"not a settings file")
            .map_err(|error| error.to_string())
    })?;

    assert_eq!(app.label("launcher-theme-toggle"), "切换深色模式");
    app.press("nav-settings");
    app.press("theme-option-dark");
    assert_eq!(
        app.label("launcher-theme-toggle"),
        "切换深色模式",
        "a failed save must roll the theme signal back"
    );
    assert!(
        app.text("settings-notice").contains("设置未保存"),
        "the page must explain the failed save: {}",
        app.text("settings-notice")
    );
    Ok(())
}

#[test]
fn about_page_uses_the_resolved_application_version() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    app.press("settings-tab-about");
    assert_eq!(
        app.text("about-version"),
        format!("版本 {}", crate::app_version::version())
    );
    Ok(())
}

#[test]
fn about_page_lists_five_license_entries_in_every_appearance_form() -> Result<(), String> {
    const ENTRIES: [(&str, &str, &str, &str); 5] = [
        (
            "about-license-genshin-db",
            "about-license-genshin-db-badge",
            "theBowja/genshin-db",
            "MIT License",
        ),
        (
            "about-license-snap-metadata",
            "about-license-snap-metadata-badge",
            "SnapHutaoRemasteringProject/Snap.Metadata",
            "MIT License",
        ),
        (
            "about-license-genshin-optimizer",
            "about-license-genshin-optimizer-badge",
            "frzyc/genshin-optimizer",
            "MIT License",
        ),
        (
            "about-license-anime-game-data",
            "about-license-anime-game-data-badge",
            "DimbreathBot/AnimeGameData",
            "数据致谢",
        ),
        (
            "about-license-auto-artifactarium",
            "about-license-auto-artifactarium-badge",
            "auto-artifactarium",
            "MIT License",
        ),
    ];

    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    app.assert_page_ui_contract(
        "nav-settings",
        "系统设置",
        "settings-",
        PageDataState::Empty,
    );
    app.press("settings-tab-about");

    for (entry_id, badge_id, name, badge) in ENTRIES {
        assert!(app.has(entry_id), "关于页缺少 {name}");
        assert!(app.has(badge_id), "关于页缺少 {name} 的许可标签");
        let text = app.text(entry_id);
        assert!(text.contains(name), "{entry_id} 缺少项目名：{text}");
        assert!(text.contains(badge), "{entry_id} 缺少标签 {badge}：{text}");
    }
    let visible = app.visible_texts();
    assert_eq!(
        visible.iter().filter(|text| *text == "MIT License").count(),
        4,
        "应恰好有 4 条 MIT 许可"
    );
    assert_eq!(
        visible.iter().filter(|text| *text == "数据致谢").count(),
        1,
        "应恰好有 1 条中性数据致谢"
    );
    assert!(
        !app.text("about-license-anime-game-data")
            .contains("MIT License"),
        "AnimeGameData 只能标注数据致谢"
    );

    for (width, height) in [(1040.0, 720.0), (760.0, 600.0)] {
        app.set_viewport(width, height);
        let mut expanded = None;
        for dark in [false, true] {
            app.set_dark(dark);
            for collapsed in [false, true] {
                app.set_sidebar_collapsed(collapsed);
                let label = format!("关于页 {width} 宽 / 深色={dark} / 仅图标={collapsed}");
                app.assert_sidebar_contract(&label, width, collapsed, &mut expanded);
                app.assert_prefix_within_viewport("about-", width);
                app.assert_no_technical_jargon(&label);
                let frames = ENTRIES
                    .iter()
                    .map(|(entry_id, ..)| app.absolute_frame(entry_id))
                    .collect::<Vec<_>>();
                for window in frames.windows(2) {
                    assert!(
                        window[0].origin.y.0 + window[0].size.height.0
                            <= window[1].origin.y.0 + 0.5,
                        "{label}: 许可条目发生重叠"
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn general_data_controls_stay_read_only_and_report_an_unsupported_host() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    app.press("nav-settings");
    let size = app.text("settings-database-size");
    assert!(
        size.ends_with(" B") || size.ends_with(" KB") || size.ends_with(" MB"),
        "database size must be readable text: {size}"
    );
    assert!(!app.has("settings-clear-data"));
    app.press("settings-open-data-directory");
    assert!(
        app.text("settings-data-message")
            .contains("无法打开数据目录"),
        "the headless host must report the unsupported action: {}",
        app.text("settings-data-message")
    );
    Ok(())
}

#[test]
fn general_log_controls_stay_local_and_advanced_options_are_collapsed() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared_persisting(1040.0, 720.0, Vec::new(), None, |db| {
        let root = db.app_data().root();
        let updates = root.join("updates");
        std::fs::create_dir_all(&updates).map_err(|error| error.to_string())?;
        std::fs::write(updates.join("state.json"), br#"{"phase":"available"}"#)
            .map_err(|error| error.to_string())?;
        std::fs::write(updates.join("1.0.1.zip"), b"archive").map_err(|error| error.to_string())?;
        Ok(())
    })?;
    app.press("nav-settings");

    let logs = app.text("settings-log-directory");
    assert!(
        logs.ends_with("logs"),
        "log directory must be visible: {logs}"
    );
    assert!(
        app.text("settings-diagnostics-note")
            .contains("保存位置由你选择"),
        "export must explain the local save location"
    );
    assert!(!app.has("settings-clear-data"));
    assert!(app.has("settings-export-diagnostics"));
    assert!(
        !app.has("settings-log-level-note"),
        "advanced options must start collapsed"
    );

    app.press("settings-open-log-directory");
    assert!(
        app.text("settings-data-message")
            .contains("无法打开日志文件夹"),
        "the headless host must report the unsupported action: {}",
        app.text("settings-data-message")
    );

    app.press("settings-advanced-toggle");
    assert!(app.has("settings-log-level-note"));
    app.press("log-level-debug");
    assert_eq!(log::max_level(), log::LevelFilter::Debug);
    assert_eq!(
        settings_document(&app.root.0)?
            .pointer("/logging/level")
            .and_then(serde_json::Value::as_str),
        Some("debug")
    );
    assert!(app.text("settings-log-level-note").contains("调试"));

    app.press("settings-advanced-open-logs");
    assert!(
        app.text("settings-advanced-message")
            .contains("无法打开日志文件夹"),
        "the headless host must report the unsupported action: {}",
        app.text("settings-advanced-message")
    );

    app.press("settings-reset-update-state");
    assert!(app.has("update-state-reset-dialog"));
    assert_eq!(
        app.label("update-state-reset-confirm"),
        "重置更新状态",
        "confirmation buttons must name the action without a redundant 确认 prefix"
    );
    app.press("update-state-reset-confirm");
    assert!(!app.root.0.join("updates/state.json").exists());
    assert!(app.root.0.join("updates/1.0.1.zip").is_file());
    assert!(
        app.text("settings-advanced-message")
            .contains("已重置更新状态"),
        "reset must report what stayed on disk: {}",
        app.text("settings-advanced-message")
    );
    Ok(())
}
