use super::*;
use crate::game_proxy::{GameProxyAccess, NoopGameProxyPort};
use crate::launcher::page_harness::{PageHarness, TempDirGuard};
use crate::local_db::{AppDataDir, LocalDb};
use crate::presets::auto_wear::AutoWearSession;
use crate::roster::Character;
use std::cell::Cell;
use std::ops::{Deref, DerefMut};

const UID: &str = "123450941";
const STALE_CAPTURED_MS: i64 = 1_760_000_000_000;

struct RosterHarness {
    ui: PageHarness,
    _root: TempDirGuard,
    opened_home: Rc<Cell<bool>>,
}

impl Deref for RosterHarness {
    type Target = PageHarness;

    fn deref(&self) -> &Self::Target {
        &self.ui
    }
}

impl DerefMut for RosterHarness {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.ui
    }
}

fn open_roster(
    prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
) -> Result<RosterHarness, String> {
    let root = TempDirGuard::new("roster-page")?;
    let app_data = AppDataDir::new(&root.0)?;
    let db = {
        let db = LocalDb::open(app_data)?;
        prepare(&db)?;
        db
    };
    let initial_profile = db.load_profile()?;
    let opened_home = Rc::new(Cell::new(false));
    let flag = Rc::clone(&opened_home);
    let app_data = AppDataDir::new(&root.0)?;
    let db_for_view = db.clone();
    let ui = PageHarness::open(1200.0, 1000.0, move || {
        let _keyboard = genshin_go_ui::keyboard::KeyboardFocus::install();
        let profile = signal(initial_profile);
        let proxy = GameProxyAccess::new(
            Rc::new(NoopGameProxyPort),
            Rc::new(|| false),
            Rc::new(|| true),
        );
        let auto_wear = AutoWearSession::new(Some(db_for_view.clone()), proxy.clone(), None);
        let section = crate::roster::section(crate::roster::RosterContext {
            db: Ok(db_for_view.clone()),
            profile,
            revision: signal(0_u64),
            encyclopedia: crate::encyclopedia::Encyclopedia::open(&app_data).ok(),
            image_cache: None,
            open_home: Some(Rc::new(move || flag.set(true))),
            open_library: Rc::new(|_| {}),
            game_proxy: proxy,
            auto_wear,
        });
        view().w_full().h_full().flex_col().child(
            view()
                .test_id("launcher-content")
                .w_full()
                .min_w(px(0.0))
                .p(px(16.0))
                .child(section),
        )
    });
    Ok(RosterHarness {
        ui,
        _root: root,
        opened_home,
    })
}

fn sample_character() -> Character {
    Character {
        guid: Some("guid-anemo".into()),
        config_id: Some("10000005".into()),
        key: "Traveler".into(),
        element: Some("Anemo".into()),
        level: 80,
        ascension: 5,
        constellation: 4,
        talent: crate::roster::Talent {
            auto: 6,
            skill: 7,
            burst: 8,
        },
    }
}

#[cfg(target_os = "windows")]
#[test]
fn stale_roster_groups_source_time_and_resync_and_card_is_one_action() -> Result<(), String> {
    let mut app = open_roster(|db| {
        db.select_uid(UID, true)?;
        crate::roster::save_captured(
            db,
            UID,
            &[sample_character()],
            STALE_CAPTURED_MS,
            STALE_CAPTURED_MS + 100,
        )?;
        Ok(())
    })?;

    let list = app.text("roster-list");
    assert!(list.contains("已拥有角色"), "{list}");
    assert!(
        !list.contains(&format!("UID {UID}")),
        "roster section must not repeat the UID shown by the page strip: {list}"
    );
    let status = app.text("roster-status-strip");
    assert!(status.contains("数据已过期"), "{status}");
    assert!(status.contains("来源"), "{status}");
    assert!(status.contains("内置抓包"), "{status}");
    assert!(status.contains("2025-10-09 16:53（UTC+8）"), "{status}");
    assert!(status.contains("年前"), "{status}");
    assert!(!status.contains("+00:00"), "{status}");
    assert!(status.contains("前往首页重新同步"), "{status}");
    assert!(
        !status.contains("条目"),
        "status strip must not repeat card count: {status}"
    );

    assert!(list.contains("查看详情"), "{list}");
    assert!(!list.contains("查看资料"), "{list}");
    assert_eq!(app.primary_action_nodes(), Vec::<String>::new());

    app.press("roster-status-resync");
    assert!(
        app.opened_home.get(),
        "resync entry must open the home sync flow"
    );

    app.press("roster-character-open-Traveler-Anemo");
    assert!(app.has("profile-character-detail"));
    let detail_status = app.text("profile-character-detail-status-strip");
    assert!(detail_status.contains("数据已过期"), "{detail_status}");
    assert!(
        detail_status.contains("2025-10-09 16:53（UTC+8）"),
        "{detail_status}"
    );
    assert!(app.has("profile-character-detail-library-link"));
    assert_eq!(app.text("profile-character-detail-name"), "角色详情：空");
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn fresh_roster_omits_stale_badge_and_keeps_relative_age() -> Result<(), String> {
    let now_ms = chrono::Utc::now().timestamp_millis();
    let captured_ms = now_ms - 10 * 60 * 1000;
    let app = open_roster(|db| {
        db.select_uid(UID, true)?;
        crate::roster::save_captured(
            db,
            UID,
            &[sample_character()],
            captured_ms,
            captured_ms + 100,
        )?;
        Ok(())
    })?;

    let status = app.text("roster-status-strip");
    assert!(!status.contains("数据已过期"), "{status}");
    assert!(status.contains("分钟前"), "{status}");
    assert!(status.contains("（UTC+8）"), "{status}");
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn empty_roster_uses_one_primary_home_cta() -> Result<(), String> {
    let mut app = open_roster(|db| {
        db.select_uid(UID, true)?;
        Ok(())
    })?;
    assert!(app.has("roster-empty-state"));
    assert!(app.has("roster-empty-cta"));
    let primaries = app.primary_action_nodes();
    assert_eq!(
        primaries.len(),
        1,
        "empty roster must expose one primary CTA: {primaries:?}"
    );
    let text = app.text("roster-empty-state");
    assert!(text.contains("已拥有角色尚未同步"), "{text}");
    assert!(!text.contains(&format!("UID {UID}")), "{text}");
    app.press("roster-empty-cta");
    assert!(app.opened_home.get());
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn no_uid_roster_uses_one_primary_home_cta() -> Result<(), String> {
    let mut app = open_roster(|_| Ok(()))?;
    assert!(app.has("roster-no-uid-state"));
    assert!(app.has("roster-no-uid-cta"));
    let primaries = app.primary_action_nodes();
    assert_eq!(
        primaries.len(),
        1,
        "no-UID roster must expose one primary CTA: {primaries:?}"
    );
    app.press("roster-no-uid-cta");
    assert!(app.opened_home.get());
    Ok(())
}

#[cfg(target_os = "windows")]
fn open_roster_with_cache(
    prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
    preload: impl FnOnce(&crate::image_cache::ImageCache) -> Result<(), String>,
) -> Result<RosterHarness, String> {
    let root = TempDirGuard::new("roster-page-icons")?;
    let app_data = AppDataDir::new(&root.0)?;
    let db = {
        let db = LocalDb::open(app_data.clone())?;
        prepare(&db)?;
        db
    };
    let cache = crate::image_cache::ImageCache::open(&app_data);
    preload(&cache)?;
    let initial_profile = db.load_profile()?;
    let opened_home = Rc::new(Cell::new(false));
    let flag = Rc::clone(&opened_home);
    let app_data = AppDataDir::new(&root.0)?;
    let db_for_view = db.clone();
    let cache_for_view = cache;
    let ui = PageHarness::open(1200.0, 1000.0, move || {
        let _keyboard = genshin_go_ui::keyboard::KeyboardFocus::install();
        let profile = signal(initial_profile);
        let proxy = GameProxyAccess::new(
            Rc::new(NoopGameProxyPort),
            Rc::new(|| false),
            Rc::new(|| true),
        );
        let auto_wear = AutoWearSession::new(Some(db_for_view.clone()), proxy.clone(), None);
        let section = crate::roster::section(crate::roster::RosterContext {
            db: Ok(db_for_view.clone()),
            profile,
            revision: signal(0_u64),
            encyclopedia: crate::encyclopedia::Encyclopedia::open(&app_data).ok(),
            image_cache: Some(cache_for_view),
            open_home: Some(Rc::new(move || flag.set(true))),
            open_library: Rc::new(|_| {}),
            game_proxy: proxy,
            auto_wear,
        });
        view().w_full().h_full().flex_col().child(
            view()
                .test_id("launcher-content")
                .w_full()
                .min_w(px(0.0))
                .p(px(16.0))
                .child(section),
        )
    });
    Ok(RosterHarness {
        ui,
        _root: root,
        opened_home,
    })
}

#[cfg(target_os = "windows")]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one cached-image fixture covers roster cards, character detail, equipped artifacts, and unknown placeholder fallback"
)]
fn roster_cards_and_detail_render_cached_official_images_with_placeholder_fallback()
-> Result<(), String> {
    use crate::launcher::page_harness::test_png;
    use nsh_core::ViewKind;

    const ORIGIN: &str = "https://upload-os-bbs.mihoyo.com/game_record/genshin";
    let mut traveler = sample_character();
    traveler.config_id = Some("10000007".to_owned());
    let ayaka = Character {
        guid: Some("guid-ayaka".into()),
        config_id: Some("10000002".into()),
        key: "KamisatoAyaka".into(),
        element: Some("Cryo".into()),
        level: 90,
        ascension: 6,
        constellation: 2,
        talent: crate::roster::Talent {
            auto: 9,
            skill: 10,
            burst: 10,
        },
    };
    let unknown = Character {
        guid: Some("guid-unknown".into()),
        config_id: None,
        key: "UnknownHero".into(),
        element: None,
        level: 1,
        ascension: 0,
        constellation: 0,
        talent: crate::roster::Talent {
            auto: 1,
            skill: 1,
            burst: 1,
        },
    };
    let png = test_png()?;
    let mut app = open_roster_with_cache(
        |db| {
            db.select_uid(UID, true)?;
            crate::roster::save_captured(
                db,
                UID,
                &[traveler, ayaka, unknown],
                STALE_CAPTURED_MS,
                STALE_CAPTURED_MS + 100,
            )?;
            let inventory = crate::inventory::archive::Inventory {
                weapons: Vec::new(),
                artifacts: vec![crate::inventory::archive::Artifact {
                    set_key: "BlizzardStrayer".into(),
                    slot_key: "flower".into(),
                    rarity: 5,
                    main_stat_key: "hp".into(),
                    level: 20,
                    substats: Vec::new(),
                    unactivated_substats: Vec::new(),
                    location: Some("KamisatoAyaka".into()),
                    lock: Some(true),
                    extra: std::collections::BTreeMap::default(),
                }],
                materials: std::collections::BTreeMap::default(),
            };
            crate::inventory::save_captured_inventory(
                db,
                UID,
                &inventory,
                STALE_CAPTURED_MS + 200,
            )?;
            Ok(())
        },
        |cache| {
            for url in [
                format!("{ORIGIN}/character_icon/UI_AvatarIcon_PlayerGirl.png"),
                format!("{ORIGIN}/character_icon/UI_AvatarIcon_Ayaka.png"),
                format!("{ORIGIN}/equip/UI_RelicIcon_14001_4.png"),
            ] {
                cache
                    .preload_for_test(&url, &png)
                    .ok_or_else(|| format!("failed to preload {url}"))?;
            }
            Ok(())
        },
    )?;
    app.run_tasks();

    assert_eq!(
        app.kind("roster-character-icon-Traveler-Anemo-image"),
        Some(ViewKind::Image)
    );
    assert_eq!(
        app.kind("roster-character-icon-KamisatoAyaka-Cryo-image"),
        Some(ViewKind::Image)
    );
    assert!(!app.has("roster-character-icon-Traveler-Anemo-placeholder"));
    assert!(
        app.has("roster-character-icon-UnknownHero-none-placeholder"),
        "unknown characters must keep the neutral placeholder"
    );
    assert!(!app.has("roster-character-icon-UnknownHero-none-image"));

    app.press("roster-character-open-KamisatoAyaka-Cryo");
    app.run_tasks();
    assert_eq!(
        app.kind("profile-character-detail-icon-image"),
        Some(ViewKind::Image)
    );
    assert_eq!(
        app.kind("profile-character-detail-artifact-icon-flower-image"),
        Some(ViewKind::Image)
    );
    assert!(
        app.text("profile-character-detail-artifact-flower")
            .contains("冰风迷途的勇士")
    );
    assert!(
        !app.has("profile-character-detail-artifact-icon-plume"),
        "empty artifact slots keep their text row without a broken image"
    );
    Ok(())
}
