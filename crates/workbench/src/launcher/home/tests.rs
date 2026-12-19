use super::*;
use crate::game_proxy::{GameProxyAccess, NoopGameProxyPort};
use crate::launcher::fixtures::{seed_game_sign_in_record, seed_sign_in_account};
use crate::launcher::page_harness::{
    PageHarness, SAMPLE_DAY, TempDirGuard, TestDesktopHost, TestMiyoushe, assert_within_width,
};
use crate::local_db::{AppDataDir, LocalDb};
use crate::role_data::RoleDataRevisions;
use std::{
    ops::{Deref, DerefMut},
    path::Path,
    rc::Rc,
};

struct HomeHarness {
    ui: PageHarness,
    _root: TempDirGuard,
}

impl Deref for HomeHarness {
    type Target = PageHarness;

    fn deref(&self) -> &Self::Target {
        &self.ui
    }
}

impl DerefMut for HomeHarness {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.ui
    }
}

fn open_home(
    width: f32,
    height: f32,
    running: bool,
    prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
) -> Result<HomeHarness, String> {
    let root = TempDirGuard::new("home-page")?;
    let app_data = AppDataDir::new(&root.0)?;
    let db = {
        let db = LocalDb::open(app_data.clone())?;
        prepare(&db)?;
        db
    };
    let initial_profile = db.load_profile()?;
    let desktop_host: Rc<dyn DesktopHost> = Rc::new(TestDesktopHost::new(Vec::new(), running));
    let ui = PageHarness::open(width, height, move || {
        let _keyboard = genshin_go_ui::keyboard::KeyboardFocus::install();
        let settings = crate::settings::Settings::memory();
        let _ = settings.set_default_directory(Some(Path::new(r"D:\Genshin")));
        let runtime = super::super::settings::SettingsRuntime::new(&settings, &Ok(app_data), None);
        let appearance = runtime.preferences();
        appearance.mount_startup_launch(Some(Rc::clone(&desktop_host)));
        let page = signal(super::super::Page::Home);
        let profile = signal(initial_profile);
        let revisions = RoleDataRevisions::new();
        let state = signal(super::super::find_installations(
            desktop_host.as_ref(),
            &settings,
        ));
        let plugins = crate::plugins::PluginsSession::new(Some(&db), Rc::clone(&desktop_host));
        #[cfg(target_os = "windows")]
        let capture = crate::capture::sync::Sync::new(
            Ok(db.clone()),
            Rc::clone(&desktop_host),
            profile,
            revisions,
        );
        let launcher = super::super::launch::GameLauncher::new(
            Rc::clone(&desktop_host),
            state,
            Rc::new(plugins),
            #[cfg(target_os = "windows")]
            capture,
        );
        let directory =
            DirectoryControls::new(Rc::clone(&desktop_host), settings.clone(), state, launcher);
        let install =
            crate::game_install::InstallSession::new(Rc::clone(&desktop_host), &settings, |_| {});
        let miyoushe: Rc<dyn super::super::MiyoushePort> = Rc::new(TestMiyoushe::new(SAMPLE_DAY));
        let (community_sign_in, game_sign_in) =
            super::super::sign_in_sessions(&Ok(db.clone()), &miyoushe, profile);
        #[cfg(target_os = "windows")]
        let playtime = Some(
            crate::playtime::PlaytimeSession::new(Ok(db.clone()), Rc::clone(&desktop_host))
                .summary(move || page.set(super::super::Page::Game)),
        );
        #[cfg(not(target_os = "windows"))]
        let playtime = None::<View>;
        let proxy = GameProxyAccess::new(
            Rc::new(NoopGameProxyPort),
            Rc::new(|| false),
            Rc::new(|| true),
        );
        #[cfg(target_os = "windows")]
        let auto_wear =
            crate::presets::auto_wear::AutoWearSession::new(Some(db), proxy.clone(), None);
        let open_install = move || page.set(super::super::Page::Game);
        let panel =
            super::super::sidebar::panel(page, super::super::Page::Home, appearance, move || {
                home(
                    page,
                    appearance,
                    &directory,
                    &install,
                    profile,
                    &community_sign_in,
                    &game_sign_in,
                    playtime,
                    open_install,
                    &proxy,
                    #[cfg(target_os = "windows")]
                    &auto_wear,
                )
            });
        super::super::page_harness::shell_layout(appearance, page, true, panel)
    });
    Ok(HomeHarness { ui, _root: root })
}

fn assert_home_cards_layout(app: &PageHarness, label: &str) {
    let content = app.frame("launcher-content");
    let card_ids = ["home-signin-card", "home-current-space-card"];
    let cards: Vec<_> = card_ids.iter().map(|id| app.frame(id)).collect();
    for (id, frame) in card_ids.iter().zip(&cards) {
        assert!(
            frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0,
            "{label}: {id} has no positive bounds: {frame:?}"
        );
        assert_within_width(*frame, content, &format!("{label} {id}"));
    }
    for (index, first) in cards.iter().enumerate() {
        for second in &cards[index + 1..] {
            let apart_x = first.origin.x.0 + first.size.width.0 <= second.origin.x.0 + 1.0
                || second.origin.x.0 + second.size.width.0 <= first.origin.x.0 + 1.0;
            let apart_y = first.origin.y.0 + first.size.height.0 <= second.origin.y.0 + 1.0
                || second.origin.y.0 + second.size.height.0 <= first.origin.y.0 + 1.0;
            assert!(
                apart_x || apart_y,
                "{label}: home cards overlap: first={first:?}, second={second:?}"
            );
        }
    }
    let boundary = app.frame("home-install-row");
    assert!(
        boundary.size.width.0 > 0.0 && boundary.size.height.0 > 0.0,
        "{label}: home boundary row has no positive bounds: {boundary:?}"
    );
    assert_within_width(boundary, content, &format!("{label} home-install-row"));
    for (id, card) in card_ids.iter().zip(&cards) {
        assert!(
            card.origin.y.0 + card.size.height.0 <= boundary.origin.y.0 + 1.0,
            "{label}: boundary row overlaps {id}: card={card:?}, row={boundary:?}"
        );
    }
    let preset = app.frame("home-preset-card");
    assert!(
        preset.size.width.0 > 0.0 && preset.size.height.0 > 0.0,
        "{label}: preset card has no positive bounds: {preset:?}"
    );
    assert_within_width(preset, content, &format!("{label} home-preset-card"));
    for (id, card) in card_ids.iter().zip(&cards) {
        assert!(
            card.origin.y.0 + card.size.height.0 <= preset.origin.y.0 + 1.0,
            "{label}: preset card overlaps {id}: card={card:?}, preset={preset:?}"
        );
    }
    assert!(
        boundary.origin.y.0 + boundary.size.height.0 <= preset.origin.y.0 + 1.0,
        "{label}: preset card overlaps boundary row: row={boundary:?}, preset={preset:?}"
    );
}

#[test]
fn home_summarizes_daily_sign_in_and_playtime_without_card_overlap() -> Result<(), String> {
    let mut app = open_home(1320.0, 870.0, false, |db| {
        let account = seed_sign_in_account(db)?;
        seed_game_sign_in_record(db, &account)
    })?;

    assert!(app.has("home-playtime-summary"));
    assert_eq!(app.text("home-playtime-text"), "累计游玩 0 分");
    assert_eq!(app.text("home-signin-title"), "米游社每日签到");
    assert_eq!(app.text("home-signin-account-value"), "200000001");
    assert_eq!(app.text("home-signin-role-value"), "UID 100000001");
    assert!(
        !app.text("home-signin-card").contains("（账号"),
        "米哈游账号与游戏角色必须分行展示，不得混写"
    );
    assert!(
        !app.has("home-current-spaces"),
        "当前数据空间卡只保留状态徽章，不再重复 UID 空间计数属性"
    );
    assert!(
        !app.has("home-install-card"),
        "静态安装与系统边界不再作为首页卡片墙的第三张摘要素卡"
    );
    assert!(
        app.has("home-install-row") && app.text("home-install-row").contains("默认目录"),
        "首页应以无框关键值行保留默认目录与游戏/插件管理入口"
    );
    assert!(
        !app.has("home-preset-proxy-status") && !app.has("home-preset-proxy-detail"),
        "预设卡不再重复代理状态与连接说明属性行"
    );
    assert!(
        !app.has("home-preset-auto-result"),
        "空闲预设卡不渲染暂无自动穿戴记录的占位行"
    );
    assert!(app.has("home-preset-readonly"));
    assert!(
        app.text("home-signin-community-value").contains("米游币")
            || app.text("home-signin-community-value").contains("待处理")
    );
    let game_value = app.text("home-signin-game-value");
    assert!(
        game_value.contains("已签到")
            && game_value.contains("原石 × 20")
            && game_value.contains("本月 12 天"),
        "unexpected home game sign-in value: {game_value:?}"
    );

    assert_home_cards_layout(&app, "wide 1320x870");

    app.set_viewport(1040.0, 720.0);
    assert_home_cards_layout(&app, "expanded 1040x720");

    app.press("launcher-sidebar-toggle");
    assert_home_cards_layout(&app, "collapsed 1040x720");

    // 760 px is the narrow breakpoint called out by issue #111; keep it
    // explicit instead of relying only on the tighter 520 px case.
    app.set_viewport(760.0, 900.0);
    assert_home_cards_layout(&app, "narrow 760x900");

    app.set_viewport(520.0, 640.0);
    assert_home_cards_layout(&app, "narrow 520x640");

    app.press("launcher-theme-toggle");
    assert_home_cards_layout(&app, "dark narrow 520x640");

    app.set_viewport(760.0, 900.0);
    assert_home_cards_layout(&app, "dark narrow 760x900");

    Ok(())
}

#[test]
fn home_playtime_summary_tracks_a_running_game() -> Result<(), String> {
    let app = open_home(1320.0, 870.0, true, |db| {
        let account = seed_sign_in_account(db)?;
        seed_game_sign_in_record(db, &account)
    })?;

    assert!(app.has("home-playtime-dot"));
    let summary = app.text("home-playtime-text");
    assert!(
        summary.contains("本次已玩"),
        "unexpected running playtime summary: {summary:?}"
    );
    assert!(
        summary.contains("累计"),
        "unexpected running summary: {summary:?}"
    );
    assert!(
        !summary.contains('（') && !summary.contains('）'),
        "running summary must stay short and flat: {summary:?}"
    );
    Ok(())
}

#[test]
fn home_sign_in_badge_uses_real_failure_and_completion_semantics() {
    use SignInOutcome::{Failed, Pending, Signed};
    assert_eq!(SignInOutcome::from_flags(true, false), Signed);
    assert_eq!(SignInOutcome::from_flags(false, true), Failed);
    assert_eq!(SignInOutcome::from_flags(false, false), Pending);
    assert_eq!(
        sign_in_badge(false, Pending, Pending),
        ("未绑定米哈游账号", Tone::Neutral)
    );
    assert_eq!(
        sign_in_badge(true, Signed, Signed),
        ("双项已签到", Tone::Accent)
    );
    assert_eq!(
        sign_in_badge(true, Pending, Pending),
        ("今日待签到", Tone::Neutral)
    );
    assert_eq!(
        sign_in_badge(true, Signed, Pending),
        ("部分已签到", Tone::Warning)
    );
    assert_eq!(
        sign_in_badge(true, Failed, Pending),
        ("签到异常", Tone::Danger)
    );
    assert_eq!(
        sign_in_badge(true, Pending, Failed),
        ("签到异常", Tone::Danger)
    );
}

#[test]
fn home_playtime_summary_navigates_to_game_management() -> Result<(), String> {
    let mut app = open_home(1320.0, 870.0, false, |_| Ok(()))?;
    assert!(app.has("home-signin-unbound-hint"));
    assert!(
        !app.has("home-signin-account-value"),
        "未绑定账号时签到卡不应重复渲染多行未绑定字段"
    );
    assert!(app.has("home-playtime-summary"));
    app.press("home-playtime-summary");
    assert!(
        !app.has("home-playtime-summary"),
        "pressing the home playtime summary must switch to game management"
    );
    Ok(())
}
