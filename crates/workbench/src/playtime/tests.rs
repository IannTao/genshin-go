use super::*;
use crate::launcher::page_harness::{
    PageHarness, SAMPLE_WALL, TempDirGuard, TestDesktopHost, open_single_page_shell,
};
use crate::local_db::{AppDataDir, LocalDb};
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

struct PlaytimeHarness {
    ui: PageHarness,
    _root: TempDirGuard,
}

impl Deref for PlaytimeHarness {
    type Target = PageHarness;

    fn deref(&self) -> &Self::Target {
        &self.ui
    }
}

impl DerefMut for PlaytimeHarness {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.ui
    }
}

fn open_playtime(
    width: f32,
    height: f32,
    running: bool,
    prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
) -> Result<PlaytimeHarness, String> {
    let root = TempDirGuard::new("playtime-page")?;
    let app_data = AppDataDir::new(&root.0)?;
    let db = {
        let db = LocalDb::open(app_data)?;
        prepare(&db)?;
        db
    };
    let root_path = root.0.clone();
    let ui = open_single_page_shell(
        width,
        height,
        crate::launcher::Page::Game,
        root_path,
        false,
        true,
        move |_page| {
            let desktop: Rc<dyn crate::launcher::DesktopHost> =
                Rc::new(TestDesktopHost::new(Vec::new(), running));
            PlaytimeSession::new(Ok(db), desktop).section()
        },
    );
    Ok(PlaytimeHarness { ui, _root: root })
}
#[test]
fn game_management_renders_playtime_history_and_the_running_row() -> Result<(), String> {
    let mut app = open_playtime(1040.0, 720.0, true, |db| {
        let start = SAMPLE_WALL - 3_600;
        let id = db.playtime_begin(start, start)?;
        db.playtime_finish(id, start + 900, 900, start + 900)
    })?;
    app.press("nav-game");

    assert!(app.has("playtime-section"));
    assert!(app.has("playtime-badge"));
    assert!(app.text("playtime-badge-text").starts_with("游戏中"));
    assert_eq!(app.text("playtime-metric-count-value"), "2 次");
    assert_eq!(app.text("playtime-metric-total-value"), "15 分");
    assert!(app.has("playtime-details-toggle"));
    assert!(!app.has("playtime-clear"));
    assert!(!app.has("playtime-days"));
    assert!(!app.has("playtime-sessions"));
    app.press("playtime-details-toggle");
    assert_eq!(app.text("playtime-day-0-duration"), "15 分");
    assert!(app.has("playtime-clear"));
    assert!(app.has("playtime-session-0"));
    assert!(app.has("playtime-session-1"));
    assert!(
        app.text("playtime-session-0-end").contains("进行中"),
        "running session must stay first in the detail table"
    );
    assert!(!app.has("playtime-empty"));

    app.set_viewport(520.0, 900.0);
    let content = app.frame("launcher-content");
    let section = app.frame("playtime-section");
    assert!(
        section.size.width.0 <= content.size.width.0 + 1.0,
        "playtime card must fit the narrow content: section={section:?}, content={content:?}"
    );
    let days = app.frame("playtime-days");
    let sessions = app.frame("playtime-sessions");
    assert!(
        sessions.origin.y.0 > days.origin.y.0,
        "narrow layout must stack the two playtime columns: days={days:?}, sessions={sessions:?}"
    );

    app.press("launcher-theme-toggle");
    assert!(app.has("playtime-section"));

    // Check the issue #111 narrow breakpoint with real history and a running row.
    app.set_viewport(760.0, 900.0);
    let content = app.frame("launcher-content");
    for test_id in ["playtime-section", "playtime-days", "playtime-sessions"] {
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0 && frame.size.width.0 <= content.size.width.0 + 1.0,
            "dark narrow 760x900: {test_id} overflows: frame={frame:?}, content={content:?}"
        );
    }
    let days = app.frame("playtime-days");
    let sessions = app.frame("playtime-sessions");
    assert!(
        sessions.origin.y.0 > days.origin.y.0,
        "narrow 760x900: history panels must stack to keep the session columns readable: days={days:?}, sessions={sessions:?}"
    );
    let scroll = app.frame("playtime-sessions-scroll");
    let table = app.frame("playtime-sessions-table");
    assert!(
        scroll.size.width.0 <= content.size.width.0 + 1.0
            && table.size.width.0 >= crate::playtime::SESSIONS_TABLE_MIN_WIDTH - 1.0
            && table.size.width.0 <= scroll.size.width.0 + 1.0,
        "narrow 760x900: session table must fit its stacked panel without squeezing: content={content:?}, scroll={scroll:?}, table={table:?}"
    );

    app.press("playtime-clear");
    assert!(app.has("playtime-clear-dialog"));
    assert_eq!(app.text("playtime-clear-confirm"), "清空");
    assert!(app.has("playtime-clear-cancel"));
    app.press("playtime-clear-cancel");
    assert!(!app.has("playtime-clear-dialog"));
    assert!(app.has("playtime-session-0"));
    Ok(())
}

#[test]
fn game_management_renders_the_playtime_empty_state() -> Result<(), String> {
    let mut app = open_playtime(1040.0, 720.0, false, |_| Ok(()))?;
    app.press("nav-game");

    assert!(app.has("playtime-section"));
    assert!(app.has("playtime-empty"));
    assert!(!app.has("playtime-clear"));
    assert_eq!(app.text("playtime-badge-text"), "未运行");
    assert!(!app.has("playtime-metric-total"));
    assert!(!app.has("playtime-metric-total-value"));
    assert!(!app.has("playtime-metric-count"));
    assert!(app.text("playtime-empty-text").contains("不足 10 秒"));
    assert!(!app.has("playtime-session-0"));

    app.set_viewport(760.0, 900.0);
    app.press("launcher-theme-toggle");
    let content = app.frame("launcher-content");
    for test_id in ["playtime-section", "playtime-badge", "playtime-empty"] {
        assert!(
            app.has(test_id),
            "dark game management 760x900: missing test id {test_id}"
        );
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0 && frame.size.width.0 <= content.size.width.0 + 1.0,
            "dark game management 760x900: {test_id} overflows: frame={frame:?}, content={content:?}"
        );
    }
    Ok(())
}
