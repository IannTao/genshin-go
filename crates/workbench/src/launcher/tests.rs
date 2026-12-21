pub(crate) mod harness;

use super::fixtures::*;
use super::page_harness::{
    PageDataState, TempDirGuard, assert_horizontally_inside, assert_inside, assert_within_width,
};
use genshin_go_ui::spacing::{
    NARROW_CONTENT_WIDTH, SIDEBAR_COLLAPSED_WIDTH, SIDEBAR_EXPANDED_WIDTH, SPACE_3,
};
use genshin_go_ui::tokens::{
    ACCENT, BODY_INK, BORDER, CARD, CONTROL, INK, MUTED_INK, NAV_ACTIVE_BG, NAV_ACTIVE_INK, PAPER,
    PRIMARY_BG, PRIMARY_INK, SURFACE, TABLE_HEADER,
};
use harness::LayoutHarness;
use nsh_core::{Bounds, Points, color::Rgba, prelude::*};
use std::{cell::RefCell, path::PathBuf};

thread_local! {
    static MAIN_WINDOW_PROBE: RefCell<Option<Box<dyn FnOnce() -> View>>> =
        const { RefCell::new(None) };
}

#[derive(Clone, PartialEq, Props)]
struct MainWindowProbeProps {
    token: Prop<u64>,
}

#[component]
fn MainWindowProbe(props: MainWindowProbeProps) -> impl IntoElement {
    let _ = props.token.get_untracked();
    MAIN_WINDOW_PROBE
        .with(|slot| slot.borrow_mut().take())
        .map_or_else(view, |build| build())
}

/// Mounts the launcher with `nsh.json` inherited and returns the window it opens.
fn open_main_window_probe(
    runtime: super::WorkbenchRuntime,
) -> Result<nsh_core::desktop::OpenWindow, String> {
    use nsh_core::{
        ApproxTextEngine, Command, Core, MountItem,
        desktop::{DesktopCommand, MainWindowOptions, TitleBarStyle, WindowKind},
        element::Environment,
        platform::{Idiom, Os},
    };

    MAIN_WINDOW_PROBE.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || view().child(super::launcher(runtime))));
    });

    let manifest = serde_json::from_str::<serde_json::Value>(include_str!("../../../../nsh.json"))
        .map_err(|error| error.to_string())?;
    let window = manifest
        .get("window")
        .ok_or_else(|| "nsh.json has no \"window\" object".to_owned())?;
    let options = MainWindowOptions::from_json(window)?;

    let mut core = Core::new(ApproxTextEngine, size(px(1040.0), px(720.0)));
    core.set_content_culling(false);
    core.set_environment(Environment {
        os: Os::Windows,
        idiom: Idiom::Desktop,
        ..Default::default()
    });
    core.set_main_window(&options);
    core.mount_root(&nsh_core::element::Root::new::<MainWindowProbe>(|| {
        MainWindowProbeProps {
            token: Prop::new(1_u64),
        }
    }));

    let mut opened = None;
    while let Some(batch) = core.commit() {
        for item in batch.items {
            if let MountItem::Command {
                command: Command::Desktop(command),
                ..
            } = item
                && let DesktopCommand::OpenWindow(window) = *command
            {
                opened = Some(*window);
            }
        }
    }
    let opened = opened.ok_or_else(|| {
        "launcher rendered without declaring a main window; NSH 0.10 keeps a plain root hidden"
            .to_owned()
    })?;
    assert_eq!(opened.options.id, "main");
    assert_eq!(opened.options.kind, WindowKind::Normal);
    let attributes = &opened.options.attributes;
    assert_eq!(attributes.title.as_deref(), Some("Genshin-Go"));
    let title_bar = attributes
        .title_bar
        .ok_or_else(|| "main window inherited no title bar".to_owned())?;
    assert_eq!(title_bar.style, TitleBarStyle::Hidden);
    assert_eq!(title_bar.height, Some(px(48.0)));
    assert_eq!(attributes.min_size, Some(Some(size(px(760.0), px(600.0)))));
    Ok(opened)
}

/// NSH 0.10.1's window model v2 leaves a plain app root rendering in a hidden
/// host window; only the app's own `main` window is shown. Mounting the
/// launcher as the Windows desktop app must emit that window's `OpenWindow`
/// with `nsh.json` `"window"` inherited (a plain root emitted none and stayed
/// invisible even though UIA/PrintWindow could still inspect it).
#[test]
fn launcher_declares_the_main_window_with_nsh_json_attributes() -> Result<(), String> {
    let root = TempDirGuard::new("main-window")?;
    let app_data = crate::local_db::AppDataDir::new(&root.0).map_err(|error| error.clone())?;
    let runtime = super::WorkbenchRuntime::headless(Ok(app_data)).with_in_memory_settings();
    let opened = open_main_window_probe(runtime)?;
    assert_eq!(
        opened.options.default_size,
        Some(size(px(1920.0), px(1080.0)))
    );
    Ok(())
}

/// A saved window preference overrides the default when the main window opens,
/// and the saved values clamp to the same minimum as `nsh.json`.
#[test]
fn main_window_opens_at_the_saved_window_size() -> Result<(), String> {
    use genshin_go_core::settings::WindowSettings;

    let root = TempDirGuard::new("main-window-saved")?;
    let runtime = super::WorkbenchRuntime::headless(Ok(
        crate::local_db::AppDataDir::new(&root.0).map_err(|error| error.clone())?
    ));
    runtime.settings.update(|settings| {
        settings.window = WindowSettings {
            width: 1360,
            height: 768,
        };
    })?;
    let opened = open_main_window_probe(runtime)?;
    assert_eq!(
        opened.options.default_size,
        Some(size(px(1360.0), px(768.0)))
    );

    let runtime = super::WorkbenchRuntime::headless(Ok(
        crate::local_db::AppDataDir::new(&root.0).map_err(|error| error.clone())?
    ));
    runtime.settings.update(|settings| {
        settings.window = WindowSettings {
            width: 1,
            height: 1,
        }
    })?;
    let opened = open_main_window_probe(runtime)?;
    assert_eq!(
        opened.options.default_size,
        Some(size(px(760.0), px(600.0)))
    );
    assert_eq!(
        super::main_window_content_size(WindowSettings {
            width: 99_999,
            height: 99_999,
        }),
        size(px(16384.0), px(16384.0))
    );
    Ok(())
}

const SIDEBAR_NAV_IDS: [&str; 8] = [
    "nav-home",
    "nav-game",
    "nav-profile",
    "nav-wishes",
    "nav-inventory",
    "nav-achievements",
    "nav-encyclopedia",
    "nav-plugins",
];
#[test]
fn sidebar_toggles_between_212_and_72_px_and_widens_content() -> Result<(), String> {
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &[],
    )?;

    let expanded_sidebar = app.frame("launcher-sidebar");
    let expanded_content = app.frame("launcher-content");
    let expanded_settings = app.frame("launcher-sidebar-bottom");
    let expanded_home = app.frame("nav-home");

    assert!((expanded_sidebar.size.width.0 - SIDEBAR_EXPANDED_WIDTH).abs() < 0.5);
    assert!((expanded_content.size.width.0 - (1040.0 - SIDEBAR_EXPANDED_WIDTH - 1.0)).abs() < 0.5);
    assert!(expanded_settings.origin.y.0 > expanded_home.origin.y.0);

    app.press("launcher-sidebar-toggle");

    let collapsed_sidebar = app.frame("launcher-sidebar");
    let collapsed_content = app.frame("launcher-content");
    let collapsed_settings = app.frame("launcher-sidebar-bottom");

    assert!((collapsed_sidebar.size.width.0 - SIDEBAR_COLLAPSED_WIDTH).abs() < 0.5);
    assert!(
        (collapsed_content.size.width.0 - (1040.0 - SIDEBAR_COLLAPSED_WIDTH - 1.0)).abs() < 0.5
    );
    assert!(
        (collapsed_content.size.width.0
            - expanded_content.size.width.0
            - (SIDEBAR_EXPANDED_WIDTH - SIDEBAR_COLLAPSED_WIDTH))
            .abs()
            < 0.5
    );
    assert!(collapsed_settings.size.height.0 > 0.0);
    assert!(collapsed_settings.origin.y.0 > 500.0);
    Ok(())
}

#[test]
fn ten_entry_sidebar_keeps_navigation_and_settings_clear_of_content() -> Result<(), String> {
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &[],
    )?;

    assert_sidebar_geometry(&app, "expanded", SIDEBAR_EXPANDED_WIDTH);
    app.press("launcher-sidebar-toggle");
    assert_sidebar_geometry(&app, "collapsed", SIDEBAR_COLLAPSED_WIDTH);

    app.set_viewport(1040.0, 520.0);
    assert_sidebar_geometry(&app, "collapsed short", SIDEBAR_COLLAPSED_WIDTH);
    app.press("launcher-sidebar-toggle");
    assert_sidebar_geometry(&app, "expanded short", SIDEBAR_EXPANDED_WIDTH);

    Ok(())
}

#[test]
fn encyclopedia_browse_grid_descends_from_four_to_two_columns() -> Result<(), String> {
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");
    assert_encyclopedia_grid(&app, 4, "wide 1320x870");

    app.set_viewport(760.0, 900.0);
    assert_encyclopedia_grid(&app, 2, "narrow 760x900");

    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn encyclopedia_search_expansion_virtualizes_the_whole_group() -> Result<(), String> {
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");
    app.type_text("encyclopedia-search", "的");

    let expand = "encyclopedia-search-expand-characters";
    assert!(
        app.has(expand),
        "expected the character group to truncate: {:?}",
        app.ids
            .keys()
            .filter(|id| id.starts_with("encyclopedia-search-"))
            .collect::<Vec<_>>()
    );
    assert!(!app.has("encyclopedia-search-rows"));
    let collapsed = app.mounted("encyclopedia-result-characters-");
    assert_eq!(collapsed, 8, "a collapsed group still shows its first page");

    app.press(expand);
    assert!(app.has("encyclopedia-search-rows"));
    let expanded = app.mounted("encyclopedia-result-characters-");
    assert!(
        expanded > collapsed && expanded <= 40,
        "the expanded group must be virtualized: collapsed={collapsed}, mounted={expanded}"
    );

    app.press(expand);
    assert!(!app.has("encyclopedia-search-rows"));
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn achievement_collections_page_a_bounded_sidebar_and_selector() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &["100000001".to_owned()])?;
    app.press("nav-achievements");

    assert!(app.has("achievement-collection-sidebar"));
    assert!(app.has("achievement-collection-0"));
    assert!(app.has("achievement-collection-1"));
    assert!(
        app.mounted("achievement-collection-") <= 30,
        "the sidebar mounts one page of collections: {}",
        app.mounted("achievement-collection-")
    );
    assert!(
        app.text("achievement-collection-page-status")
            .contains("1 / 4")
    );

    app.press("achievement-collection-next");
    assert!(
        app.text("achievement-collection-page-status")
            .contains("2 / 4")
    );
    assert!(!app.has("achievement-collection-0"));
    app.press("achievement-collection-prev");
    assert!(app.has("achievement-collection-0"));

    app.set_viewport(480.0, 640.0);
    app.press("achievement-collection-switch-toggle");
    assert!(app.has("achievement-selector-next"));
    app.press("achievement-selector-next");
    assert!(
        app.text("achievement-selector-page-status")
            .contains("2 / 4")
    );
    Ok(())
}

#[test]
fn encyclopedia_search_results_and_detail_columns_fit_wide_and_narrow_windows() -> Result<(), String>
{
    let mut wide = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    wide.press("nav-encyclopedia");
    assert_encyclopedia_search_row(&mut wide, "wide 1320x870");
    assert_encyclopedia_detail_columns(&mut wide, "wide 1320x870")?;
    drop(wide);

    let mut narrow = LayoutHarness::open(760.0, 900.0, Vec::new(), None, &[])?;
    narrow.press("nav-encyclopedia");
    assert_encyclopedia_search_row(&mut narrow, "narrow 760x900");
    assert_encyclopedia_detail_columns(&mut narrow, "narrow 760x900")?;

    Ok(())
}

#[test]
fn narrow_window_crops_home_landscape_first_and_keeps_ordinary_launch_usable() -> Result<(), String>
{
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &[],
    )?;
    let wide_copy = app.frame("launcher-home-copy");
    let wide_landscape = app.frame("launcher-home-landscape");
    assert!(wide_landscape.size.width.0 > 400.0);
    assert!(wide_copy.size.width.0 >= 236.0);

    app.set_viewport(520.0, 640.0);
    let narrow_copy = app.frame("launcher-home-copy");
    let narrow_landscape = app.frame("launcher-home-landscape");
    let launch_button = app.frame("launcher-ordinary-launch");
    assert!(narrow_landscape.size.width.0 < 80.0);
    assert!(narrow_copy.size.width.0 >= 236.0);
    assert!(launch_button.size.width.0 > 0.0);
    assert!(launch_button.size.height.0 > 0.0);
    assert!(
        launch_button.origin.x.0 + launch_button.size.width.0 <= narrow_copy.size.width.0 + 1.0
    );

    app.set_viewport(420.0, 640.0);
    let tight_copy = app.frame("launcher-home-copy");
    let tight_landscape = app.frame("launcher-home-landscape");
    let tight_launch = app.frame("launcher-ordinary-launch");
    assert!(tight_landscape.size.width.0 <= 1.0);
    assert!(tight_copy.size.width.0 > 150.0);
    assert!(tight_launch.size.width.0 > 0.0);
    assert!(tight_launch.origin.x.0 + tight_launch.size.width.0 <= tight_copy.size.width.0 + 1.0);
    Ok(())
}

#[test]
fn narrow_window_wraps_long_directory_path_without_horizontal_overflow() -> Result<(), String> {
    let long_path = PathBuf::from(
        r"D:\Games\原神中文目录\GenshinImpactInstallationWithALongFolderName\Genshin Impact Game",
    );
    let app = LayoutHarness::open(520.0, 640.0, vec![long_path], None, &[])?;

    let copy = app.frame("launcher-home-copy");
    let path_frame = app.frame("launcher-home-candidate-path");

    assert!(path_frame.size.width.0 > 0.0);
    assert!(path_frame.size.width.0 <= copy.size.width.0 + 1.0);
    assert!(path_frame.size.height.0 > 28.0);
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn data_pages_reflow_controls_when_window_narrows() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &["100000001".to_owned()])?;
    app.press("nav-achievements");

    let wide_row = app.frame("achievement-row-80001");
    let wide_content = app.frame("launcher-content");
    assert!(wide_row.size.width.0 > 0.0);
    assert!(wide_row.size.width.0 <= wide_content.size.width.0 + 1.0);

    app.set_viewport(480.0, 640.0);
    let narrow_row = app.frame("achievement-row-80001");
    let narrow_content = app.frame("launcher-content");
    assert!(narrow_row.size.width.0 <= narrow_content.size.width.0 + 1.0);
    assert!(
        narrow_row.size.height.0 + 1.0 >= wide_row.size.height.0,
        "achievement row must keep its content readable at narrow width (wide={}, narrow={})",
        wide_row.size.height.0,
        narrow_row.size.height.0
    );

    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn encyclopedia_cards_fit_the_content_and_survive_category_and_theme_changes() -> Result<(), String>
{
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");

    let content = app.frame("launcher-content");
    let list = app.frame("encyclopedia-list");
    assert_within_width(list, content, "wide encyclopedia list");
    assert_within_width(
        app.frame("encyclopedia-card-characters-aether"),
        list,
        "wide encyclopedia card",
    );

    app.press("encyclopedia-tab-weapons");
    let weapons_card = app.frame("encyclopedia-card-weapons-absolution");
    assert!(weapons_card.size.width.0 > 0.0 && weapons_card.size.height.0 > 0.0);

    app.press("launcher-theme-toggle");
    assert!(
        app.frame("encyclopedia-card-weapons-absolution")
            .size
            .height
            .0
            > 0.0
    );

    app.set_viewport(760.0, 900.0);
    let content = app.frame("launcher-content");
    let list = app.frame("encyclopedia-list");
    assert_within_width(list, content, "narrow encyclopedia list");
    assert_within_width(
        app.frame("encyclopedia-card-weapons-absolution"),
        list,
        "narrow encyclopedia card",
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn encyclopedia_trial_multipliers_and_detail_stack_follow_the_selected_level() -> Result<(), String>
{
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");

    app.type_text("encyclopedia-search", "胡桃");
    assert!(
        app.has("encyclopedia-result-characters-hutao"),
        "missing HuTao search result"
    );
    app.press("encyclopedia-result-characters-hutao");
    assert!(app.has("encyclopedia-detail-characters-hutao"));
    let level_one_hp = app.text("encyclopedia-stat-hp");
    assert!(!level_one_hp.is_empty(), "missing level-one HP value");

    app.press("encyclopedia-level-90");
    assert!(app.text("encyclopedia-stats-status").contains("等级 90"));
    let level_max_hp = app.text("encyclopedia-stat-hp");
    assert_ne!(level_one_hp, level_max_hp, "level 90 must change HP");

    app.press("encyclopedia-talent-level-10");
    assert!(app.has("encyclopedia-detail-talents"));

    // Opening a cost material keeps the character on the detail stack.
    app.press("encyclopedia-material-link-ascend1-silkflower");
    assert!(app.has("encyclopedia-detail-materials-silkflower"));
    app.press("encyclopedia-detail-back");
    assert!(app.has("encyclopedia-detail-characters-hutao"));
    app.press("encyclopedia-detail-back");
    assert!(app.has("encyclopedia-search-results"));

    app.press("encyclopedia-search-clear");
    app.type_text("encyclopedia-search", "护摩之杖");
    app.press("encyclopedia-result-weapons-staffofhoma");
    assert!(app.has("encyclopedia-detail-weapons-staffofhoma"));
    app.press("encyclopedia-refinement-5");
    assert!(
        app.text("encyclopedia-refinement-description")
            .contains("40%"),
        "missing rank-five refinement description"
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn achievement_collections_fold_into_a_switch_bar_when_window_narrows() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &["100000001".to_owned()])?;
    app.press("nav-achievements");

    assert!(app.has("achievement-collection-sidebar"));
    assert!(!app.has("achievement-collection-switch"));
    let content = app.frame("launcher-content");
    let sidebar = app.frame("achievement-collection-sidebar");
    assert!(sidebar.size.width.0 > 0.0);
    assert!(sidebar.origin.x.0 + sidebar.size.width.0 <= content.size.width.0 + 1.0);

    app.set_viewport(480.0, 640.0);
    assert!(!app.has("achievement-collection-sidebar"));
    assert!(app.has("achievement-collection-switch"));
    let content = app.frame("launcher-content");
    let switch = app.frame("achievement-collection-switch");
    assert!(switch.size.width.0 <= content.size.width.0 + 1.0);

    app.press("achievement-collection-switch-toggle");
    assert!(app.has("achievement-collection-1"));
    app.press("achievement-collection-1");
    assert!(!app.has("achievement-collection-1"));
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn wish_overview_displays_pools_side_by_side_and_reflows_when_narrow() -> Result<(), String> {
    let wishes: Vec<crate::wishes::archive::Wish> = serde_json::from_str(
        r#"[
            {"id":"1","time":"2025-10-09 08:00:00","item_id":"10000002","name":"神里绫华","gacha_type":"301","uigf_gacha_type":"301","rank_type":"5","item_type":"角色"},
            {"id":"2","time":"2025-10-09 08:01:00","item_id":"11401","name":"西风剑","gacha_type":"302","uigf_gacha_type":"302","rank_type":"4","item_type":"武器"},
            {"id":"3","time":"2025-10-09 08:02:00","item_id":"10000021","name":"安柏","gacha_type":"200","uigf_gacha_type":"200","rank_type":"4","item_type":"角色"},
            {"id":"4","time":"2025-10-09 08:03:00","item_id":"10000003","name":"琴","gacha_type":"500","uigf_gacha_type":"500","rank_type":"5","item_type":"角色"}
        ]"#,
    )
    .map_err(|error| error.to_string())?;
    let mut app = LayoutHarness::open_prepared(1280.0, 720.0, Vec::new(), None, move |db| {
        db.select_uid("100000001", true)?;
        let plan = crate::wishes::store::plan("100000001", &wishes, &[]);
        db.write(|tx| crate::wishes::store::insert(tx, &plan))
    })?;
    app.press("nav-wishes");

    let standard = app.frame("wish-pool-standard");
    let character = app.frame("wish-pool-character");
    let weapon = app.frame("wish-pool-weapon");
    let chronicled = app.frame("wish-pool-chronicled");
    for frame in [standard, character, weapon, chronicled] {
        assert!(frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0);
    }
    assert!(
        character.origin.x.0 > standard.origin.x.0
            && weapon.origin.x.0 > character.origin.x.0
            && chronicled.origin.x.0 > weapon.origin.x.0
            && (character.origin.y.0 - standard.origin.y.0).abs() < 1.0
            && (weapon.origin.y.0 - standard.origin.y.0).abs() < 1.0
            && (chronicled.origin.y.0 - standard.origin.y.0).abs() < 1.0,
        "expected ordered side-by-side pool cards at 1280x720: standard={standard:?}, character={character:?}, weapon={weapon:?}, chronicled={chronicled:?}"
    );
    for test_id in [
        "wish-pool-standard-progress",
        "wish-pool-character-progress",
        "wish-pool-weapon-progress",
        "wish-pool-chronicled-progress",
    ] {
        let progress = app.frame(test_id);
        assert!(
            progress.size.width.0 > 0.0
                && progress.size.height.0 > 0.0
                && progress.size.height.0 <= crate::wishes::PROGRESS_MAX_HEIGHT + 1.0,
            "expected a bounded progress scroll for {test_id}: {progress:?}"
        );
    }
    app.press("wish-pool-character-four-star");
    assert!(
        app.frame("wish-pool-character-progress").size.height.0
            <= crate::wishes::PROGRESS_MAX_HEIGHT + 1.0
    );
    app.press("wish-pool-character-five-star");

    app.set_viewport(480.0, 640.0);
    let content = app.frame("launcher-content");
    let narrow_standard = app.frame("wish-pool-standard");
    let narrow_char = app.frame("wish-pool-character");
    let narrow_weapon = app.frame("wish-pool-weapon");
    let narrow_chronicled = app.frame("wish-pool-chronicled");
    for frame in [
        narrow_standard,
        narrow_char,
        narrow_weapon,
        narrow_chronicled,
    ] {
        assert!(frame.size.width.0 <= content.size.width.0 + 1.0);
    }
    assert!(
        narrow_char.origin.y.0 > narrow_standard.origin.y.0
            && narrow_weapon.origin.y.0 > narrow_char.origin.y.0
            && narrow_chronicled.origin.y.0 > narrow_weapon.origin.y.0,
        "expected vertical reflow at 480x640: standard={narrow_standard:?}, character={narrow_char:?}, weapon={narrow_weapon:?}, chronicled={narrow_chronicled:?}"
    );

    app.press("launcher-theme-toggle");
    for test_id in [
        "wish-pool-standard",
        "wish-pool-character",
        "wish-pool-weapon",
        "wish-pool-chronicled",
        "wish-pool-character-progress",
    ] {
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0,
            "expected {test_id} to render in dark theme: {frame:?}"
        );
    }

    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn wish_detail_table_is_bounded_and_scrolls_horizontally_when_narrow() -> Result<(), String> {
    let wishes: Vec<crate::wishes::archive::Wish> =
        serde_json::from_value(serde_json::Value::Array(
            (1..=60)
                .map(|index| {
                    let rarity = if index % 10 == 0 {
                        "5"
                    } else if index % 3 == 0 {
                        "4"
                    } else {
                        "3"
                    };
                    serde_json::json!({
                        "id": index.to_string(),
                        "time": format!("2025-10-09 08:{:02}:00", index % 60),
                        "item_id": if rarity == "5" { "10000003" } else { "11301" },
                        "name": format!("测试{index}"),
                        "gacha_type": "301",
                        "uigf_gacha_type": "301",
                        "rank_type": rarity,
                        "item_type": "角色",
                    })
                })
                .collect(),
        ))
        .map_err(|error| error.to_string())?;
    let mut app = LayoutHarness::open_prepared(1040.0, 720.0, Vec::new(), None, move |db| {
        db.select_uid("100000001", true)?;
        let plan = crate::wishes::store::plan("100000001", &wishes, &[]);
        db.write(|tx| crate::wishes::store::insert(tx, &plan))
    })?;
    app.press("nav-wishes");
    assert!(!app.has("wish-detail-scroll"));
    app.press("wish-detail-toggle");

    let scroll = app.frame("wish-detail-scroll");
    let table = app.frame("wish-detail-table");
    assert!(
        scroll.size.width.0 > 0.0
            && scroll.size.height.0 > 0.0
            && table.size.width.0 >= crate::wishes::DETAIL_TABLE_MIN_WIDTH,
        "expected a bounded detail table: scroll={scroll:?}, table={table:?}"
    );
    assert!(app.frame("wish-detail-row-59").size.width.0 > 0.0);

    app.set_viewport(480.0, 640.0);
    let content = app.frame("launcher-content");
    let narrow_scroll = app.frame("wish-detail-scroll");
    let narrow_table = app.frame("wish-detail-table");
    assert!(
        narrow_scroll.size.width.0 <= content.size.width.0 + 1.0
            && narrow_table.size.width.0 > content.size.width.0,
        "expected the narrow table to overflow into a horizontal scroll: content={content:?}, scroll={narrow_scroll:?}, table={narrow_table:?}"
    );

    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn wish_rows_use_neutral_icons_without_truncating_or_overlapping() -> Result<(), String> {
    let wishes: Vec<crate::wishes::archive::Wish> = serde_json::from_str(
        r#"[
            {"id":"1","time":"2025-10-09 08:00:00","item_id":"10000002","name":"神里绫华","gacha_type":"301","uigf_gacha_type":"301","rank_type":"5","item_type":"角色"},
            {"id":"2","time":"2025-10-09 08:01:00","item_id":"11509","name":"天空之翼","gacha_type":"301","uigf_gacha_type":"301","rank_type":"5","item_type":"武器"},
            {"id":"3","time":"2025-10-09 08:02:00","item_id":"11301","name":"西风剑","gacha_type":"301","uigf_gacha_type":"301","rank_type":"4","item_type":"武器"},
            {"id":"4","time":"2025-10-09 08:03:00","item_id":"10000021","name":"安柏","gacha_type":"301","uigf_gacha_type":"301","rank_type":"4","item_type":"角色"},
            {"id":"5","time":"2025-10-09 08:04:00","item_id":"11401","name":"冷刃","gacha_type":"301","uigf_gacha_type":"301","rank_type":"3","item_type":"武器"}
        ]"#,
    )
    .map_err(|error| error.to_string())?;
    let mut app = LayoutHarness::open_prepared(1280.0, 900.0, Vec::new(), None, move |db| {
        db.select_uid("100000001", true)?;
        let plan = crate::wishes::store::plan("100000001", &wishes, &[]);
        db.write(|tx| crate::wishes::store::insert(tx, &plan))
    })?;
    app.press("nav-wishes");
    app.press("wish-detail-toggle");

    let times = [
        ("1", "2025-10-09 16:00:00"),
        ("2", "2025-10-09 16:01:00"),
        ("3", "2025-10-09 16:02:00"),
        ("4", "2025-10-09 16:03:00"),
        ("5", "2025-10-09 16:04:00"),
    ];
    for (width, height) in [
        (1920.0, 1080.0),
        (1040.0, 720.0),
        (760.0, 600.0),
        (480.0, 640.0),
    ] {
        app.set_viewport(width, height);
        let label = format!("wishes {width}x{height}");
        let content_width = app.frame("launcher-content").size.width.0;
        let card = app.frame("wish-pool-character");
        assert!(
            card.size.width.0 > 0.0 && card.size.width.0 <= content_width + 1.0,
            "{label}: pool card must fit the content column: card={card:?}, content_width={content_width}"
        );
        let card_abs = app.absolute_frame("wish-pool-character");
        let progress_icons = app.absolute_frames_with_prefix("wish-progress-icon-character-");
        assert_eq!(
            progress_icons.len(),
            2,
            "{label}: expected two neutral icons for the character pool's five-star rows: {progress_icons:?}"
        );
        for (icon_id, icon) in progress_icons {
            assert!(
                (icon.size.width.0 - 20.0).abs() < 0.5 && (icon.size.height.0 - 20.0).abs() < 0.5,
                "{label}: {icon_id} must keep the 20px icon slot: {icon:?}"
            );
            assert_inside(icon, card_abs, &format!("{label} {icon_id}"));
            assert!(
                app.text(&icon_id).is_empty(),
                "{label}: {icon_id} must render a Lucide icon, not a name glyph"
            );
        }
        for (id, expected_time) in times {
            let icon_id = format!("wish-detail-icon-{id}");
            let row_id = format!("wish-detail-row-{id}");
            assert!(app.has(&icon_id), "{label}: missing {icon_id}");
            let icon = app.absolute_frame(&icon_id);
            let row = app.absolute_frame(&row_id);
            assert!(
                (icon.size.width.0 - 20.0).abs() < 0.5 && (icon.size.height.0 - 20.0).abs() < 0.5,
                "{label}: {icon_id} must keep the 20px icon slot: {icon:?}"
            );
            assert_inside(icon, row, &format!("{label} {icon_id}"));
            assert!(
                row.size.width.0 >= crate::wishes::DETAIL_TABLE_MIN_WIDTH - 1.0,
                "{label}: {row_id} must keep the table minimum width: {row:?}"
            );
            assert!(
                app.text(&icon_id).is_empty(),
                "{label}: {icon_id} must render a Lucide icon, not a name glyph"
            );
            let row_text = app.text(&row_id);
            assert!(
                row_text.contains(expected_time),
                "{label}: {row_id} must keep its record time '{expected_time}': {row_text:?}"
            );
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn wish_import_panel_and_dialog_fit_content_across_viewports() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared(1040.0, 720.0, Vec::new(), None, |db| {
        db.select_uid("123450541", true)?;
        db.select_uid("123450542", true)?;
        Ok(())
    })?;
    app.press("nav-wishes");
    app.press("wish-import-empty-open");

    let content = app.frame("launcher-content");
    let panel_ids = ["wish-import-panel", "wish-import-start"];
    for test_id in panel_ids {
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0
                && frame.size.height.0 > 0.0
                && frame.size.width.0 <= content.size.width.0 + 1.0,
            "expected {test_id} inside content: frame={frame:?}, content={content:?}"
        );
    }

    let archive =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/uigf-v4.1-multi.json");
    app.type_text("uigf-file", &archive.to_string_lossy());
    app.press("wish-import-start");

    let dialog_ids = [
        "wish-import-dialog",
        "wish-import-card",
        "wish-import-cancel",
    ];
    for test_id in dialog_ids {
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0 && frame.size.height.0 > 0.0,
            "expected positive dialog bounds for {test_id}: {frame:?}"
        );
    }
    let dialog = app.frame("wish-import-dialog");
    let card = app.frame("wish-import-card");
    assert!(
        card.size.width.0 <= dialog.size.width.0 + 1.0
            && card.origin.x.0 >= dialog.origin.x.0 - 1.0,
        "expected dialog card inside dialog: card={card:?}, dialog={dialog:?}"
    );

    app.set_viewport(520.0, 640.0);
    let narrow_dialog = app.frame("wish-import-dialog");
    let narrow_card = app.frame("wish-import-card");
    assert!(
        narrow_card.size.width.0 <= narrow_dialog.size.width.0 + 1.0
            && narrow_card.origin.x.0 >= narrow_dialog.origin.x.0 - 1.0,
        "expected narrow dialog card inside dialog: card={narrow_card:?}, dialog={narrow_dialog:?}"
    );
    app.press("wish-import-cancel");
    Ok(())
}

fn assert_sidebar_geometry(app: &LayoutHarness, label: &str, width: f32) {
    let sidebar = app.absolute_frame("launcher-sidebar");
    let content = app.absolute_frame("launcher-content");
    let settings = app.absolute_frame("launcher-sidebar-bottom");
    let account_card = app.absolute_frame("nav-account");
    let settings_entry = app.absolute_frame("nav-settings");
    assert!(
        (sidebar.size.width.0 - width).abs() < 0.5,
        "{label}: sidebar width {sidebar:?} is not {width}"
    );
    assert!(
        sidebar.origin.x.0 + sidebar.size.width.0 <= content.origin.x.0 + 0.5,
        "{label}: sidebar overlaps content: sidebar={sidebar:?}, content={content:?}"
    );
    assert_inside(settings, sidebar, &format!("{label} settings"));
    assert_inside(account_card, settings, &format!("{label} nav-account"));
    assert_inside(settings_entry, settings, &format!("{label} nav-settings"));
    assert!(
        account_card.origin.y.0 + account_card.size.height.0 <= settings_entry.origin.y.0 + 1.0,
        "{label}: nav-account must sit above nav-settings: account={account_card:?}, settings={settings_entry:?}"
    );
    assert!(
        settings.origin.y.0 >= sidebar.origin.y.0,
        "{label}: settings must stay inside the sidebar column"
    );

    let nav_scroll = app.absolute_frame("launcher-sidebar-nav");
    assert_inside(nav_scroll, sidebar, &format!("{label} sidebar nav"));
    assert!(
        nav_scroll.size.height.0 > 0.0
            && nav_scroll.origin.y.0 + nav_scroll.size.height.0 <= settings.origin.y.0 + 1.0,
        "{label}: sidebar nav scroll overlaps bottom section: nav={nav_scroll:?}, settings={settings:?}"
    );
    let enforce_unclipped =
        sidebar.size.height.0 >= 600.0 || (width - SIDEBAR_COLLAPSED_WIDTH).abs() < 0.5;

    let mut previous_bottom = sidebar.origin.y.0;
    for test_id in SIDEBAR_NAV_IDS {
        let nav = app.absolute_frame(test_id);
        assert_horizontally_inside(nav, sidebar, &format!("{label} {test_id}"));
        assert!(
            nav.origin.y.0 + 0.5 >= previous_bottom,
            "{label}: {test_id} overlaps the previous navigation entry: {nav:?}"
        );
        if enforce_unclipped {
            assert_inside(nav, sidebar, &format!("{label} {test_id}"));
            assert!(
                nav.origin.y.0 + nav.size.height.0 <= settings.origin.y.0 + 1.0,
                "{label}: {test_id} overlaps the fixed settings entry: nav={nav:?}, settings={settings:?}"
            );
        }
        previous_bottom = nav.origin.y.0 + nav.size.height.0;
    }
}

fn assert_encyclopedia_grid(app: &LayoutHarness, columns: usize, label: &str) {
    let cards = app.absolute_frames_with_prefix("encyclopedia-card-");
    assert!(
        cards.len() >= 8,
        "{label}: expected a full first page, found {} cards",
        cards.len()
    );
    let list = app.absolute_frame("encyclopedia-list");
    for (test_id, frame) in &cards {
        assert_inside(*frame, list, &format!("{label} {test_id}"));
    }
    for chunk in cards[..8].chunks(columns) {
        let top = chunk[0].1.origin.y.0;
        assert!(
            chunk
                .iter()
                .all(|(_, frame)| (frame.origin.y.0 - top).abs() < 1.0),
            "{label}: expected {columns} cards per row: {chunk:?}"
        );
        assert!(
            chunk
                .windows(2)
                .all(|pair| pair[0].1.origin.x.0 < pair[1].1.origin.x.0),
            "{label}: cards must remain ordered left to right: {chunk:?}"
        );
        assert!(
            chunk.windows(2).all(|pair| {
                pair[0].1.origin.x.0 + pair[0].1.size.width.0 <= pair[1].1.origin.x.0 + 1.0
            }),
            "{label}: cards overlap horizontally: {chunk:?}"
        );
    }
    assert!(
        cards[columns].1.origin.y.0 > cards[0].1.origin.y.0,
        "{label}: expected the grid to wrap after {columns} columns: {:?}",
        &cards[..=columns]
    );
}

fn assert_encyclopedia_card_content(
    app: &LayoutHarness,
    min_title_width: f32,
    min_card_width: f32,
    label: &str,
) {
    let cards = app.absolute_frames_with_prefix("encyclopedia-card-");
    assert!(!cards.is_empty(), "{label}: no encyclopedia cards");
    for (card_id, card) in cards {
        let suffix = card_id
            .strip_prefix("encyclopedia-card-")
            .unwrap_or(card_id.as_str());
        assert!(
            card.size.width.0 >= min_card_width,
            "{label}: card {card_id} is too narrow ({} < {min_card_width})",
            card.size.width.0
        );
        let title_id = format!("encyclopedia-title-{suffix}");
        let meta_id = format!("encyclopedia-meta-{suffix}");
        let title = app.absolute_frame(&title_id);
        let meta = app.absolute_frame(&meta_id);
        assert_inside(title, card, &format!("{label} {title_id}"));
        assert_inside(meta, card, &format!("{label} {meta_id}"));
        assert!(
            title.size.width.0 >= min_title_width,
            "{label}: title {title_id} width {} < {min_title_width}",
            title.size.width.0
        );
        assert!(
            meta.origin.y.0 >= title.origin.y.0 + title.size.height.0 - 0.5,
            "{label}: badges overlap title in {card_id}: title={title:?}, meta={meta:?}"
        );
        let placeholder_id = format!("encyclopedia-image-placeholder-{suffix}");
        assert!(
            app.has(&placeholder_id),
            "{label}: missing neutral image placeholder {placeholder_id}"
        );
        let placeholder = app.absolute_frame(&placeholder_id);
        assert_inside(placeholder, card, &format!("{label} {placeholder_id}"));
        assert!(
            (placeholder.size.width.0 - 56.0).abs() < 0.5
                && (placeholder.size.height.0 - 56.0).abs() < 0.5,
            "{label}: placeholder {placeholder_id} must keep the 56px avatar slot: {placeholder:?}"
        );
        assert!(
            app.text(&placeholder_id).is_empty(),
            "{label}: placeholder {placeholder_id} must not render a name character"
        );
    }
}

#[cfg(target_os = "windows")]
#[test]
fn encyclopedia_cards_keep_wrapped_titles_and_neutral_placeholders_across_breakpoints()
-> Result<(), String> {
    let mut app = LayoutHarness::open(760.0, 600.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");
    assert_encyclopedia_grid(&app, 2, "narrow 760x600");
    app.assert_prefix_within_viewport("encyclopedia-", 760.0);
    assert_encyclopedia_card_content(&app, 140.0, 220.0, "narrow 760x600");

    app.set_viewport(1040.0, 720.0);
    assert_encyclopedia_grid(&app, 2, "wide 1040x720");
    app.assert_prefix_within_viewport("encyclopedia-", 1040.0);
    assert_encyclopedia_card_content(&app, 240.0, 340.0, "wide 1040x720");

    app.set_viewport(1920.0, 1080.0);
    assert_encyclopedia_grid(&app, 4, "max 1920x1080");
    app.assert_prefix_within_viewport("encyclopedia-", 1920.0);
    assert_encyclopedia_card_content(&app, 180.0, 280.0, "max 1920x1080");
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn encyclopedia_filters_start_collapsed_and_expand_without_overflow() -> Result<(), String> {
    let mut app = LayoutHarness::open(760.0, 600.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");
    assert!(app.has("encyclopedia-count"));
    assert!(app.has("encyclopedia-filter-toggle"));
    assert!(!app.has("encyclopedia-filters"));
    let count = app.absolute_frame("encyclopedia-count");
    let list = app.absolute_frame("encyclopedia-list");
    assert!(
        count.origin.y.0 < list.origin.y.0,
        "result count must sit above the cards"
    );

    app.press("encyclopedia-filter-toggle");
    assert!(app.has("encyclopedia-filters"));
    assert!(app.has("encyclopedia-filter-element"));
    app.assert_prefix_within_viewport("encyclopedia-", 760.0);

    app.press("encyclopedia-filter-toggle");
    assert!(!app.has("encyclopedia-filters"));
    Ok(())
}

fn assert_encyclopedia_search_row(app: &mut LayoutHarness, label: &str) {
    let content = app.absolute_frame("launcher-content");
    let row = app.absolute_frame("encyclopedia-search-row");
    let input = app.absolute_frame("encyclopedia-search");
    assert_inside(row, content, &format!("{label} search row"));
    assert_inside(input, row, &format!("{label} search input"));
    app.type_text("encyclopedia-search", "正义");
    assert!(
        app.has("encyclopedia-search-results"),
        "{label}: expected global search results for 正义"
    );
    assert_horizontally_inside(
        app.absolute_frame("encyclopedia-search-results"),
        content,
        &format!("{label} search results"),
    );
    assert_horizontally_inside(
        app.absolute_frame("encyclopedia-search-summary"),
        content,
        &format!("{label} search summary"),
    );
}

fn assert_encyclopedia_detail_columns(app: &mut LayoutHarness, label: &str) -> Result<(), String> {
    let mut targets = app.absolute_frames_with_prefix("encyclopedia-result-");
    if targets.is_empty() {
        targets = app.absolute_frames_with_prefix("encyclopedia-card-");
    }
    let Some((target_id, _)) = targets.first() else {
        return Err(format!("{label}: missing encyclopedia entry"));
    };
    let target_id = target_id.clone();
    app.press(&target_id);
    let content = app.absolute_frame("launcher-content");
    let columns = app.absolute_frame("encyclopedia-detail-columns");
    let left = app.absolute_frame("encyclopedia-detail-left");
    let right = app.absolute_frame("encyclopedia-detail-right");
    assert_horizontally_inside(columns, content, &format!("{label} detail columns"));
    assert_inside(left, columns, &format!("{label} detail left column"));
    assert_inside(right, columns, &format!("{label} detail right column"));
    assert!(
        (left.origin.y.0 - right.origin.y.0).abs() < 1.0,
        "{label}: detail columns must share a row: left={left:?}, right={right:?}"
    );
    assert!(
        left.origin.x.0 + left.size.width.0 <= right.origin.x.0 + 1.0,
        "{label}: detail columns overlap: left={left:?}, right={right:?}"
    );
    Ok(())
}

fn assert_rows_fit(app: &LayoutHarness, parent_id: &str, row_ids: &[&str], label: &str) {
    let parent = app.frame(parent_id);
    for row_id in row_ids {
        assert!(app.has(row_id), "{label}: missing stage row {row_id}");
        assert_within_width(app.frame(row_id), parent, &format!("{label} {row_id}"));
    }
}

fn assert_wish_grid(
    app: &LayoutHarness,
    cards: &[&str],
    columns: usize,
    label: &str,
) -> Vec<Bounds<Points>> {
    let frames: Vec<_> = cards.iter().map(|id| app.frame(id)).collect();
    for chunk in frames.chunks(columns) {
        let top = chunk[0].origin.y.0;
        assert!(
            chunk
                .iter()
                .all(|frame| (frame.origin.y.0 - top).abs() < 1.0),
            "{label}: expected {columns} cards per row: {frames:?}"
        );
        assert!(
            chunk
                .windows(2)
                .all(|pair| pair[0].origin.x.0 < pair[1].origin.x.0),
            "{label}: cards must stay ordered left to right: {frames:?}"
        );
    }
    if frames.len() > columns {
        assert!(
            frames[columns].origin.y.0 > frames[0].origin.y.0,
            "{label}: expected cards to wrap after {columns} columns: {frames:?}"
        );
    }
    assert!(
        frames.iter().all(|frame| frame.size.width.0 > 0.0),
        "{label}: every pool card needs a positive width: {frames:?}"
    );
    frames
}

#[test]
fn builtin_agent_entry_shows_disabled_guidance_and_keeps_state_after_restart() -> Result<(), String>
{
    let mut app = LayoutHarness::open_prepared_proxy(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| seed_layout_plugins(&db.app_data().plugins_root()),
    )?;

    assert_eq!(app.text("home-preset-badge-text"), "注入未开启");
    assert!(app.has("home-preset-open-plugins"));
    assert!(app.text("home-preset-readonly").contains("只读模式"));

    app.press("nav-plugins");
    assert!(app.has("plugins-builtin-agent"));
    assert_eq!(
        app.text("plugins-builtin-agent-status"),
        "注入总开关已关闭，代理未加载"
    );
    let card_copy = app.text("plugins-builtin-agent");
    assert_eq!(
        card_copy.matches("注入总开关已关闭，代理未加载").count(),
        1,
        "built-in agent card must state the disabled status once: {card_copy}"
    );
    assert!(
        !card_copy.contains("代理状态：") && !card_copy.contains("请开启上方"),
        "built-in agent card must not repeat proxy status or guidance: {card_copy}"
    );
    assert!(
        !card_copy.contains("协议") && !card_copy.contains("随启动器更新"),
        "built-in agent card must not expose protocol version or duplicate badge copy: {card_copy}"
    );
    assert!(app.text("plugins-builtin-agent-guide").contains("启用注入"));
    assert!(app.has("plugin-toggle-GenshinGoAgent"));
    assert!(!app.has("plugin-delete-GenshinGoAgent"));
    assert_eq!(app.text("plugins-builtin-agent-badge"), "内置");
    assert!(
        app.text("plugins-builtin-agent-version")
            .contains(crate::game_proxy::AGENT_VERSION)
    );

    app.press("plugins-injection-switch");
    app.press("plugins-confirm-accept");
    assert_eq!(
        app.text("plugins-builtin-agent-status"),
        "已启用，游戏内代理已连接"
    );
    assert!(!app.has("plugins-builtin-agent-guide"));

    app.press("plugin-toggle-GenshinGoAgent");
    assert_eq!(
        app.text("plugins-builtin-agent-status"),
        "代理已停用，未随游戏加载"
    );
    assert!(!app.has("plugins-builtin-agent-guide"));
    assert!(app.has("plugin-card-AlphaTool"));
    let version = app.text("plugins-builtin-agent-version");

    let mut reopened = app.reopen(1040.0, 720.0)?;
    reopened.press("nav-plugins");
    assert_eq!(reopened.text("plugins-builtin-agent-version"), version);
    assert_eq!(
        reopened.text("plugins-builtin-agent-status"),
        "代理已停用，未随游戏加载"
    );
    assert!(reopened.has("plugins-management-area"));
    assert!(reopened.has("plugin-card-AlphaTool"));
    reopened.press("nav-home");
    assert_eq!(reopened.text("home-preset-badge-text"), "代理已停用");
    assert!(reopened.has("home-preset-open-plugins"));
    Ok(())
}

#[test]
fn home_launch_button_shows_injection_state_without_overflow_across_viewports_and_themes()
-> Result<(), String> {
    let mut app = LayoutHarness::open_prepared(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            seed_layout_plugins(&db.app_data().plugins_root())?;
            std::fs::write(
                db.app_data().legacy_plugin_state_path(),
                r#"{"version":1,"injection_enabled":true,"plugins":{}}"#,
            )
            .map_err(|error| error.to_string())
        },
    )?;

    let assert_home_button_fits = |app: &LayoutHarness, label: &str| {
        let copy = app.frame("launcher-home-copy");
        let launch_btn = app.frame("launcher-ordinary-launch");
        let landscape = app.frame("launcher-home-landscape");
        assert!(
            launch_btn.size.width.0 > 0.0 && launch_btn.size.height.0 > 0.0,
            "{label}: expected positive home launch button bounds: {launch_btn:?}"
        );
        assert!(
            launch_btn.origin.x.0 >= copy.origin.x.0 - 1.0
                && launch_btn.origin.x.0 + launch_btn.size.width.0
                    <= copy.origin.x.0 + copy.size.width.0 + 1.0
                && launch_btn.origin.y.0 + launch_btn.size.height.0
                    <= copy.origin.y.0 + copy.size.height.0 + 1.0,
            "{label}: launch button overflows home copy: btn={launch_btn:?}, copy={copy:?}"
        );
        assert!(
            landscape.size.width.0 <= 1.0
                || landscape.origin.x.0 >= copy.origin.x.0 + copy.size.width.0 - 1.0,
            "{label}: copy overlaps landscape: copy={copy:?}, landscape={landscape:?}"
        );
    };

    assert_home_button_fits(&app, "expanded 1040x720");
    app.press("launcher-sidebar-toggle");
    assert_home_button_fits(&app, "collapsed 1040x720");
    app.set_viewport(520.0, 640.0);
    assert_home_button_fits(&app, "collapsed 520x640");
    app.press("launcher-theme-toggle");
    assert_home_button_fits(&app, "dark 520x640");
    app.set_viewport(420.0, 640.0);
    assert_home_button_fits(&app, "tight 420x640");

    app.press("nav-plugins");
    app.press("plugin-toggle-AlphaTool");
    app.press("plugin-toggle-ZedPlugin");
    app.press("nav-home");
    assert_home_button_fits(&app, "fallback normal label 420x640");

    Ok(())
}

#[test]
fn wish_overview_keeps_four_two_one_columns_across_breakpoints_and_themes() -> Result<(), String> {
    let wishes: Vec<crate::wishes::archive::Wish> = serde_json::from_str(
        r#"[
            {"id":"1","time":"2025-10-09 08:00:00","item_id":"10000002","name":"神里绫华","gacha_type":"301","uigf_gacha_type":"301","rank_type":"5","item_type":"角色"},
            {"id":"2","time":"2025-10-09 08:01:00","item_id":"11401","name":"西风剑","gacha_type":"302","uigf_gacha_type":"302","rank_type":"4","item_type":"武器"},
            {"id":"3","time":"2025-10-09 08:02:00","item_id":"10000021","name":"安柏","gacha_type":"200","uigf_gacha_type":"200","rank_type":"4","item_type":"角色"},
            {"id":"4","time":"2025-10-09 08:03:00","item_id":"10000003","name":"琴","gacha_type":"500","uigf_gacha_type":"500","rank_type":"5","item_type":"角色"}
        ]"#,
    )
    .map_err(|error| error.to_string())?;
    let mut app = LayoutHarness::open_prepared(1320.0, 870.0, Vec::new(), None, move |db| {
        db.select_uid("100000001", true)?;
        let plan = crate::wishes::store::plan("100000001", &wishes, &[]);
        db.write(|tx| crate::wishes::store::insert(tx, &plan))
    })?;
    app.press("nav-wishes");

    let cards = [
        "wish-pool-standard",
        "wish-pool-character",
        "wish-pool-weapon",
        "wish-pool-chronicled",
    ];
    let frames = assert_wish_grid(&app, &cards, 4, "wide 1320x870");
    let min_width = frames
        .iter()
        .map(|frame| frame.size.width.0)
        .fold(f32::INFINITY, f32::min);
    let max_width = frames
        .iter()
        .map(|frame| frame.size.width.0)
        .fold(0.0, f32::max);
    assert!(
        max_width - min_width < 3.0 && min_width > 240.0,
        "wide cards must share one aligned width: min={min_width}, max={max_width}"
    );
    let content = app.frame("launcher-content");
    assert_within_width(frames[3], content, "wide wish card");

    app.set_viewport(900.0, 720.0);
    assert_wish_grid(&app, &cards, 2, "mid 900x720");

    app.set_viewport(760.0, 600.0);
    let compact = assert_wish_grid(&app, &cards, 1, "compact 760x600");
    let content = app.frame("launcher-content");
    assert_within_width(compact[0], content, "compact wish card");

    app.set_viewport(520.0, 640.0);
    let narrow = assert_wish_grid(&app, &cards, 1, "narrow 520x640");
    let content = app.frame("launcher-content");
    assert_within_width(narrow[0], content, "narrow wish card");

    app.press("launcher-theme-toggle");
    let dark_content = app.frame("launcher-content");
    let dark_cards = assert_wish_grid(&app, &cards, 1, "dark narrow 520x640");
    assert_within_width(dark_cards[0], dark_content, "dark narrow wish card");
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn wish_page_keeps_toolbar_headers_and_details_clean() -> Result<(), String> {
    let mut empty = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    empty.press("nav-wishes");
    assert!(empty.has("wishes-empty-state"));
    assert!(
        !empty.has("wish-import-open")
            && !empty.has("wish-export-open")
            && !empty.has("wish-export-menu"),
        "未选 UID 空态必须隐藏依赖 UID 的导入/导出动作"
    );
    for text in empty.visible_texts() {
        assert!(
            !text.contains("UIGF 代码") && !text.contains("v4.2"),
            "祈愿空态泄露内部格式/版本词：{text}"
        );
    }
    drop(empty);

    let mut app = LayoutHarness::open_prepared(1040.0, 720.0, Vec::new(), None, |db| {
        db.select_uid("123450541", true)?;
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/data/uigf-v4.0-initial.json");
        let archive = crate::wishes::archive::Archive::read(&fixture)?;
        let group = archive
            .groups
            .first()
            .ok_or_else(|| "wish fixture has no group".to_owned())?;
        let plan = crate::wishes::store::preview(db, "123450541", group)?;
        crate::wishes::store::import(db, group, &plan)?;
        Ok(())
    })?;
    app.press("nav-wishes");
    assert!(app.has("wish-import-open") && app.has("wish-export-open"));
    assert_eq!(
        app.primary_action_nodes().len(),
        1,
        "祈愿页有数据时应有且仅有一个主操作"
    );
    assert!(!app.has("wish-export-menu"));
    app.press("wish-export-open");
    assert!(app.has("wish-export-menu"));
    assert!(app.has("wish-export-default") && app.has("wish-export-picker"));
    app.press("wish-export-cancel");
    assert!(!app.has("wish-export-menu"));

    assert!(!app.has("wish-estimate-content"));
    assert!(!app.has("wish-pool-character-stats"));
    for text in app.visible_texts() {
        assert!(
            !text.contains("UIGF 代码") && !text.contains("v4.2"),
            "祈愿常驻界面泄露内部格式/版本词：{text}"
        );
    }
    app.press("wish-estimate-toggle");
    assert!(app.has("wish-estimate-content"));
    for text in app.visible_texts() {
        assert!(
            !text.contains("UIGF 代码") && !text.contains("v4.2"),
            "祈愿估算说明泄露内部格式/版本词：{text}"
        );
    }
    app.press("wish-pool-character-stats-toggle");
    assert!(app.has("wish-pool-character-stats"));
    assert!(app.has("wish-pool-character-title"));
    assert!(app.has("wish-pool-chronicled-title"));

    app.set_viewport(760.0, 600.0);
    let card = app.frame("wish-pool-chronicled");
    let title = app.frame("wish-pool-chronicled-title");
    assert_within_width(title, card, "narrow chronicled title");
    assert!(
        app.visible_texts()
            .iter()
            .any(|text| text == "集录与溯光祈愿"),
        "窄窗集录与溯光祈愿标题必须完整显示"
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn achievement_layout_keeps_columns_and_collapses_to_selector_on_narrow() -> Result<(), String> {
    let uid = "100000001";
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[uid.to_owned()])?;
    app.press("nav-achievements");
    app.type_text("achievement-search", "寒冬的冒险家·其二");

    let content = app.frame("launcher-content");
    let sidebar = app.frame("achievement-collection-sidebar");
    let overview = app.frame("achievement-overview");
    assert!(!app.has("achievement-collection-switch"));
    assert_within_width(sidebar, content, "wide collection sidebar");
    assert_within_width(overview, content, "wide achievement overview");
    assert!(
        sidebar.size.width.0 + overview.size.width.0 + 12.0 <= content.size.width.0 + 1.0,
        "wide columns must fit side by side: sidebar={sidebar:?}, overview={overview:?}, content={content:?}"
    );

    let group_id = "achievement-group-86102";
    let row_ids = [
        "achievement-row-86102",
        "achievement-row-86103",
        "achievement-row-86104",
    ];
    let list = app.frame("achievement-list-card");
    assert!(app.has(group_id), "missing stage group {group_id}");
    let wide_group = app.frame(group_id);
    assert_within_width(wide_group, list, group_id);
    assert_within_width(
        app.frame("achievement-group-toggle-86102"),
        wide_group,
        "wide stage toggle",
    );
    assert_rows_fit(&app, group_id, &row_ids, "wide");

    app.set_viewport(900.0, 900.0);
    let content = app.frame("launcher-content");
    let sidebar = app.frame("achievement-collection-sidebar");
    let overview = app.frame("achievement-overview");
    assert!(!app.has("achievement-collection-switch"));
    assert_within_width(sidebar, content, "mid collection sidebar");
    assert_within_width(overview, content, "mid achievement overview");
    assert!(
        sidebar.size.width.0 + overview.size.width.0 + 12.0 <= content.size.width.0 + 1.0,
        "mid columns must fit side by side: sidebar={sidebar:?}, overview={overview:?}, content={content:?}"
    );
    assert_rows_fit(&app, group_id, &row_ids, "mid");

    app.set_viewport(760.0, 900.0);
    let content = app.frame("launcher-content");
    assert!(app.has("achievement-collection-switch"));
    assert!(!app.has("achievement-collection-sidebar"));
    let switch = app.frame("achievement-collection-switch");
    let overview = app.frame("achievement-overview");
    assert_within_width(switch, content, "narrow collection switch");
    assert_within_width(overview, content, "narrow achievement overview");
    let list = app.frame("achievement-list-card");
    assert_within_width(list, content, "narrow achievement list");
    let narrow_group = app.frame(group_id);
    assert_within_width(narrow_group, list, "narrow stage group");
    assert_within_width(
        app.frame("achievement-group-toggle-86102"),
        narrow_group,
        "narrow stage toggle",
    );
    assert_rows_fit(&app, group_id, &row_ids, "narrow");

    app.press("launcher-theme-toggle");
    let dark_content = app.frame("launcher-content");
    let dark_overview = app.frame("achievement-overview");
    assert_within_width(
        dark_overview,
        dark_content,
        "dark narrow achievement overview",
    );
    assert_rows_fit(&app, group_id, &row_ids, "dark narrow");
    Ok(())
}

/// Issue #229 X1 regression: the logical 760x600 viewport with the expanded
/// sidebar is the shipping narrow floor, so every page must switch to its
/// narrow forms instead of keeping the 1920-wide `window()` layout.
#[cfg(target_os = "windows")]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one viewport walk verifies every page's narrow breakpoint and achievement layout"
)]
fn narrow_760x600_logical_viewport_triggers_all_page_breakpoints() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared(
        760.0,
        600.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            seed_filled_workbench(db)?;
            Ok(())
        },
    )?;
    let sidebar = app.frame("launcher-sidebar");
    let content = app.frame("launcher-content");
    assert!(
        (sidebar.size.width.0 - SIDEBAR_EXPANDED_WIDTH).abs() < 0.5,
        "760x600 starts with the expanded sidebar: {sidebar:?}"
    );
    assert!(
        content.size.width.0 < NARROW_CONTENT_WIDTH,
        "760x600 expanded content must be below the narrow threshold: {content:?}"
    );

    app.press("nav-home");
    let copy = app.frame("launcher-home-copy");
    let landscape = app.frame("launcher-home-landscape");
    assert!(
        copy.size.width.0 <= 260.0 && landscape.size.width.0 >= 240.0,
        "760x600 home hero must take its narrow layout: copy={copy:?}, landscape={landscape:?}"
    );

    app.press("nav-wishes");
    let cards = [
        "wish-pool-standard",
        "wish-pool-character",
        "wish-pool-weapon",
        "wish-pool-chronicled",
    ];
    let frames = assert_wish_grid(&app, &cards, 1, "narrow 760x600");
    let content = app.frame("launcher-content");
    for frame in frames {
        assert_within_width(frame, content, "narrow 760x600 wish card");
    }

    app.press("nav-encyclopedia");
    assert_encyclopedia_grid(&app, 2, "narrow 760x600");

    app.press("nav-achievements");
    assert!(
        app.has("achievement-collection-switch"),
        "760x600 achievements must expose the single-column collection selector"
    );
    assert!(
        !app.has("achievement-collection-sidebar"),
        "760x600 achievements must hide the two-column collection sidebar"
    );
    let content = app.frame("launcher-content");
    let switch = app.absolute_frame("achievement-collection-switch");
    let overview = app.absolute_frame("achievement-overview");
    let filter_card = app.absolute_frame("achievement-filter-card");
    let list = app.absolute_frame("achievement-list-card");
    for (frame, label) in [
        (switch, "narrow 760x600 achievement switch"),
        (overview, "narrow 760x600 achievement overview"),
        (filter_card, "narrow 760x600 achievement filter card"),
        (list, "narrow 760x600 achievement list card"),
    ] {
        assert_within_width(frame, content, label);
    }
    let full_width = overview.size.width.0;
    assert!(
        full_width >= content.size.width.0 - 40.0,
        "760x600 achievement overview must fill the content width: overview={overview:?}, content={content:?}"
    );
    for (frame, label) in [
        (switch, "collection selector"),
        (filter_card, "filter card"),
        (list, "achievement list"),
    ] {
        assert!(
            (frame.size.width.0 - full_width).abs() <= 1.0,
            "narrow 760x600 {label} must share the full content width: frame={frame:?}, overview={overview:?}"
        );
    }
    let stacked = [
        ("collection selector", switch),
        ("overview", overview),
        ("filter card", filter_card),
        ("achievement list", list),
    ];
    for pair in stacked.windows(2) {
        let (upper_label, upper) = pair[0];
        let (lower_label, lower) = pair[1];
        assert!(
            upper.origin.y.0 + upper.size.height.0 <= lower.origin.y.0 + 1.0,
            "narrow 760x600 {upper_label} and {lower_label} must stack without overlap: {stacked:?}"
        );
    }
    assert_inside(
        app.absolute_frame("achievement-collection-switch-toggle"),
        switch,
        "narrow 760x600 collection switch toggle",
    );
    assert_within_width(
        app.frame("achievement-row-80001"),
        list,
        "narrow 760x600 achievement row",
    );
    for test_id in [
        "achievement-uiaf-path",
        "achievement-uiaf-pick",
        "achievement-uiaf-import",
    ] {
        assert_within_width(
            app.frame(test_id),
            content,
            &format!("narrow 760x600 {test_id}"),
        );
    }

    for (nav, label) in [
        ("nav-home", "首页"),
        ("nav-game", "游戏管理"),
        ("nav-account", "账号管理"),
        ("nav-profile", "已拥有角色"),
        ("nav-wishes", "祈愿分析"),
        ("nav-inventory", "背包仓库"),
        ("nav-achievements", "成就管理"),
        ("nav-encyclopedia", "游戏资料库"),
        ("nav-plugins", "插件管理"),
        ("nav-settings", "系统设置"),
    ] {
        app.press(nav);
        let shell = app.frame("launcher-page-shell");
        let title = app.frame("launcher-page-title");
        let padding = title.origin.x.0 - shell.origin.x.0;
        let expected_padding = SPACE_3;
        assert!(
            (padding - expected_padding).abs() <= 1.0,
            "{label}: 760x600 shell padding should be {expected_padding}px, got {padding} (shell={shell:?}, title={title:?})"
        );
    }
    Ok(())
}

/// Issue #235 achievements 3/X8: the UIAF import controls share one bounded
/// group at 1040x720, wrap without leaving a lone button at 760x600, and the
/// selected-UID no-record empty state owns the only primary action until a
/// record exists.
#[cfg(target_os = "windows")]
#[test]
fn achievement_toolbar_keeps_import_controls_together_and_guides_empty_states() -> Result<(), String>
{
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &["100000001".to_owned()])?;
    app.press("nav-achievements");

    assert!(app.has("achievements-no-records-empty"));
    assert_eq!(
        app.primary_action_nodes(),
        vec!["achievements-no-records-cta".to_owned()],
        "selected UID without records must offer the empty-state import CTA as the only primary action"
    );

    let content = app.frame("launcher-content");
    let path = app.frame("achievement-uiaf-path");
    let pick = app.frame("achievement-uiaf-pick");
    let import = app.frame("achievement-uiaf-import");
    for frame in [path, pick, import] {
        assert_within_width(frame, content, "1040 achievement import control");
    }
    for (frame, label) in [(pick, "file picker"), (import, "import button")] {
        assert!(
            (frame.origin.y.0 - path.origin.y.0).abs() <= 2.0,
            "1040 achievement {label} must stay on the path input row: path={path:?}, control={frame:?}"
        );
        assert!(
            frame.origin.x.0 >= path.origin.x.0 + path.size.width.0 - 1.0,
            "1040 achievement {label} must sit right of the path input: path={path:?}, control={frame:?}"
        );
    }

    app.set_viewport(760.0, 600.0);
    let narrow_content = app.frame("launcher-content");
    let narrow_path = app.frame("achievement-uiaf-path");
    let narrow_pick = app.frame("achievement-uiaf-pick");
    let narrow_import = app.frame("achievement-uiaf-import");
    for frame in [narrow_path, narrow_pick, narrow_import] {
        assert_within_width(frame, narrow_content, "760x600 achievement import control");
    }
    assert!(
        (narrow_pick.origin.y.0 - narrow_import.origin.y.0).abs() <= 2.0,
        "760x600 achievement file picker and import button must wrap together: pick={narrow_pick:?}, import={narrow_import:?}"
    );
    assert!(
        narrow_pick.origin.x.0 >= narrow_path.origin.x.0 + narrow_path.size.width.0 - 1.0
            || narrow_pick.origin.y.0 > narrow_path.origin.y.0,
        "760x600 achievement picker must follow the path input without overlap: path={narrow_path:?}, pick={narrow_pick:?}"
    );

    app.set_viewport(1040.0, 720.0);
    app.press("achievement-row-toggle-80001");
    assert!(!app.has("achievements-no-records-empty"));
    assert_eq!(
        app.primary_action_nodes(),
        vec!["achievement-uiaf-import".to_owned()],
        "with achievement records the toolbar import button becomes the single primary action"
    );
    Ok(())
}

#[test]
fn mounted_pages_keep_unique_test_ids() -> Result<(), String> {
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &["100000001".to_owned()],
    )?;
    for nav_id in [
        "nav-game",
        "nav-account",
        "nav-profile",
        "nav-wishes",
        "nav-inventory",
        "nav-achievements",
        "nav-plugins",
        "nav-settings",
        "nav-home",
    ] {
        app.press(nav_id);
    }
    Ok(())
}

fn srgb_channel_luminance(channel: f32) -> f64 {
    let c = f64::from(channel);
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(color: Hsla) -> f64 {
    let rgba: Rgba = color.into();
    0.2126 * srgb_channel_luminance(rgba.r)
        + 0.7152 * srgb_channel_luminance(rgba.g)
        + 0.0722 * srgb_channel_luminance(rgba.b)
}

fn contrast_ratio(a: Hsla, b: Hsla) -> f64 {
    let l1 = relative_luminance(a);
    let l2 = relative_luminance(b);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

#[test]
fn theme_tokens_satisfy_wcag_aa_and_surface_hierarchy() {
    let tokens = [
        ("PAPER", PAPER),
        ("SURFACE", SURFACE),
        ("CARD", CARD),
        ("BORDER", BORDER),
        ("INK", INK),
        ("BODY_INK", BODY_INK),
        ("MUTED_INK", MUTED_INK),
        ("ACCENT", ACCENT),
        ("PRIMARY_BG", PRIMARY_BG),
        ("PRIMARY_INK", PRIMARY_INK),
        ("CONTROL", CONTROL),
        ("TABLE_HEADER", TABLE_HEADER),
        ("NAV_ACTIVE_BG", NAV_ACTIVE_BG),
        ("NAV_ACTIVE_INK", NAV_ACTIVE_INK),
        ("TOOLTIP_BG", genshin_go_ui::tokens::TOOLTIP_BG),
        ("TOOLTIP_INK", genshin_go_ui::tokens::TOOLTIP_INK),
    ];

    for (name, token) in tokens {
        assert_ne!(
            token.light, token.dark,
            "core theme token {name} must define distinct light and dark colors"
        );
    }

    let text_pairs = [
        ("INK/PAPER", INK, PAPER),
        ("INK/SURFACE", INK, SURFACE),
        ("INK/CARD", INK, CARD),
        ("BODY_INK/PAPER", BODY_INK, PAPER),
        ("BODY_INK/CARD", BODY_INK, CARD),
        ("MUTED_INK/PAPER", MUTED_INK, PAPER),
        ("MUTED_INK/CARD", MUTED_INK, CARD),
        ("PRIMARY_INK/PRIMARY_BG", PRIMARY_INK, PRIMARY_BG),
        (
            "NAV_ACTIVE_INK/NAV_ACTIVE_BG",
            NAV_ACTIVE_INK,
            NAV_ACTIVE_BG,
        ),
        (
            "TOOLTIP_INK/TOOLTIP_BG",
            genshin_go_ui::tokens::TOOLTIP_INK,
            genshin_go_ui::tokens::TOOLTIP_BG,
        ),
    ];

    for (pair, fg, bg) in text_pairs {
        let light_ratio = contrast_ratio(fg.light, bg.light);
        let dark_ratio = contrast_ratio(fg.dark, bg.dark);
        assert!(
            light_ratio >= 4.5,
            "{pair} light contrast {light_ratio:.2} is below WCAG AA 4.5"
        );
        assert!(
            dark_ratio >= 4.5,
            "{pair} dark contrast {dark_ratio:.2} is below WCAG AA 4.5"
        );
    }

    assert!(
        relative_luminance(CARD.light) > relative_luminance(PAPER.light),
        "light CARD must be brighter than light PAPER"
    );
    assert!(
        relative_luminance(PAPER.dark) < relative_luminance(SURFACE.dark)
            && relative_luminance(SURFACE.dark) < relative_luminance(CARD.dark),
        "dark surface luminance must ascend PAPER < SURFACE < CARD"
    );
}

#[test]
fn layout_contract_presses_do_not_depend_on_settings_persistence() -> Result<(), String> {
    // A directory where `settings.json` would be: any load or save fails.
    let mut app = LayoutHarness::open_prepared(1040.0, 720.0, Vec::new(), None, |db| {
        std::fs::create_dir(db.app_data().settings_path()).map_err(|error| error.to_string())
    })?;

    let mut expanded = None;
    app.assert_sidebar_contract("layout expanded", 1040.0, false, &mut expanded);
    app.set_dark(true);
    app.set_sidebar_collapsed(true);
    app.assert_sidebar_contract("layout collapsed", 1040.0, true, &mut expanded);
    app.press("nav-settings");
    assert!(
        !app.has("settings-notice"),
        "layout contracts must not surface a settings persistence notice"
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn inventory_and_roster_links_open_typed_library_details() -> Result<(), String> {
    const UID: &str = "123450914";

    let mut app = LayoutHarness::open_prepared(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            db.select_uid(UID, true)?;
            let inventory = crate::inventory::archive::Inventory {
                weapons: vec![crate::inventory::archive::Weapon {
                    key: "DullBlade".into(),
                    level: 20,
                    ascension: 1,
                    refinement: 1,
                    location: None,
                    lock: Some(false),
                    extra: std::collections::BTreeMap::default(),
                }],
                artifacts: Vec::new(),
                materials: std::collections::BTreeMap::default(),
            };
            crate::inventory::save_captured_inventory(db, UID, &inventory, 1_760_000_000_000)?;
            crate::roster::save_captured(
                db,
                UID,
                &[crate::roster::Character {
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
                }],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            Ok(())
        },
    )?;

    app.press("nav-inventory");
    app.press("inventory-weapon-link-dullblade-0");
    assert!(app.has("encyclopedia-detail-weapons-dullblade"));
    assert!(app.has("encyclopedia-detail-back"));

    app.press("nav-profile");
    app.press("profile-tab-roster");
    app.press("roster-character-open-Traveler-Anemo");
    assert!(app.has("profile-character-detail-library-link"));
    app.press("profile-character-detail-library-link");
    assert!(app.has("encyclopedia-detail-characters-aether"));
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn inventory_import_feeds_growth_gap_and_stays_scoped_to_each_uid() -> Result<(), String> {
    const UID_A: &str = "123450911";
    const UID_B: &str = "123450912";

    let mut app = LayoutHarness::open_prepared(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            db.select_uid(UID_A, true)?;
            db.select_uid(UID_B, true)?;
            crate::growth::seed_weapon_plan_for_test(db, UID_A, "11515", (1, 0), (20, 1))?;
            crate::growth::seed_weapon_plan_for_test(db, UID_B, "11515", (1, 0), (20, 1))?;
            db.select_uid(UID_A, false)?;
            Ok(())
        },
    )?;

    let path_a = app.root.0.join("good-a.json");
    let path_b = app.root.0.join("good-b.json");
    write_good_materials_fixture(&path_a, UID_A, "2026-10-09T08:00:00+08:00", 1_000_000)?;
    write_good_materials_fixture(&path_b, UID_B, "2026-11-09T08:00:00+08:00", 42)?;

    app.press("nav-inventory");
    app.press("inventory-import-toggle");
    app.type_text("inventory-file", &path_a.to_string_lossy());
    app.press("inventory-import-read");
    app.press(&format!("inventory-import-preview-{UID_A}"));
    app.press("inventory-import-confirm");

    app.press("nav-profile");
    app.press("profile-tab-growth");
    app.press("growth-tab-weapon");
    app.press("growth-plan-weapon-growth-11515");
    assert!(
        app.text("growth-stock-captured-at")
            .contains("2026-10-09 08:00")
    );
    let mora = app.text("growth-material-202");
    assert!(mora.contains("库存 1000000"), "{mora}");
    assert!(mora.contains("缺口 0"), "{mora}");

    app.press("nav-account");
    app.press("account-uid-switcher-toggle");
    app.press(&format!("account-switch-uid-{UID_B}"));
    app.press("nav-inventory");
    app.type_text("inventory-file", &path_b.to_string_lossy());
    app.press("inventory-import-read");
    app.press(&format!("inventory-import-preview-{UID_B}"));
    app.press("inventory-import-confirm");

    app.press("nav-profile");
    app.press("profile-tab-growth");
    app.press("growth-tab-weapon");
    app.press("growth-plan-weapon-growth-11515");
    assert!(
        app.text("growth-stock-captured-at")
            .contains("2026-11-09 08:00")
    );
    let mora = app.text("growth-material-202");
    assert!(mora.contains("库存 42"), "{mora}");
    assert!(mora.contains("缺口 "), "{mora}");
    assert!(!mora.contains("库存 1000000"), "{mora}");
    Ok(())
}

#[test]
fn game_page_never_shows_more_than_one_primary_action() -> Result<(), String> {
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &[],
    )?;
    app.press("nav-game");
    let primary_ids = [
        "game-install-primary-primary",
        "game-install-pick-primary",
        "game-update-primary-primary",
        "game-verify-primary-primary",
        "game-preload-primary-primary",
    ];
    let visible: Vec<_> = primary_ids
        .into_iter()
        .filter(|test_id| app.has(test_id))
        .collect();
    assert!(
        visible.len() <= 1,
        "游戏管理页同一视口出现多个主按钮：{visible:?}"
    );
    Ok(())
}

#[test]
fn workbench_pages_satisfy_shared_ui_contract() -> Result<(), String> {
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &[],
    )?;
    for (nav_id, title, prefix) in [
        ("nav-home", "首页", "home-"),
        ("nav-game", "游戏管理", "game-"),
        ("nav-account", "账号管理", "account-"),
        ("nav-profile", "已拥有角色", "profile-"),
        ("nav-settings", "系统设置", "settings-"),
        ("nav-wishes", "祈愿分析", "wish-"),
        ("nav-inventory", "背包仓库", "inventory-"),
        ("nav-achievements", "成就管理", "achievement-"),
        ("nav-encyclopedia", "游戏资料库", "encyclopedia-"),
        ("nav-plugins", "插件管理", "plugins-"),
    ] {
        app.assert_page_ui_contract(nav_id, title, prefix, PageDataState::Empty);
        if let Some(empty_state) = match nav_id {
            "nav-wishes" => Some("wishes-empty-state"),
            "nav-inventory" => Some("inventory-empty-state"),
            "nav-achievements" => Some("achievements-empty-state"),
            _ => None,
        } {
            assert!(
                app.has(empty_state),
                "{nav_id}: missing page-level empty state {empty_state}"
            );
        }
        if nav_id == "nav-wishes" {
            assert!(
                !app.has("wish-pool-standard")
                    && !app.has("wish-pool-character")
                    && !app.has("wish-pool-weapon")
                    && !app.has("wish-pool-chronicled"),
                "祈愿空态不应渲染 0 抽/0% 的假零卡片"
            );
            assert!(
                !app.has("wish-import-open")
                    && !app.has("wish-export-open")
                    && !app.has("wish-export-menu"),
                "未选 UID 祈愿空态不应显示依赖 UID 的导入/导出动作"
            );
        }
        if nav_id == "nav-account" {
            assert!(
                !app.has("game-sign-in-card"),
                "未授权空态不应挂载空壳 game-sign-in-card"
            );
            assert!(
                app.has("account-overview-empty"),
                "未选择 UID 或账号时应渲染空态"
            );
            assert_eq!(
                app.primary_action_nodes(),
                vec!["account-primary-cta".to_owned()],
                "账号空态只能保留一个主引导 CTA"
            );
            assert!(
                app.text("account-overview-empty")
                    .contains("尚未保存米哈游账号"),
                "账号空态需说明尚未保存米哈游账号"
            );
            assert!(
                !app.has("account-authorization-card"),
                "账号空态不应叠加第二张授权卡"
            );
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one filled-state walk verifies every page contract plus community disclosure state"
)]
fn workbench_pages_satisfy_filled_ui_contract() -> Result<(), String> {
    const UID: &str = "123450541";

    let mut app = LayoutHarness::open_prepared(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            seed_filled_workbench(db)?;
            Ok(())
        },
    )?;

    for (nav_id, title, prefix) in [
        ("nav-home", "首页", "home-"),
        ("nav-game", "游戏管理", "game-"),
        ("nav-account", "账号管理", "account-"),
        ("nav-profile", "已拥有角色", "profile-"),
        ("nav-settings", "系统设置", "settings-"),
        ("nav-wishes", "祈愿分析", "wish-"),
        ("nav-inventory", "背包仓库", "inventory-"),
        ("nav-achievements", "成就管理", "achievement-"),
        ("nav-encyclopedia", "游戏资料库", "encyclopedia-"),
        ("nav-plugins", "插件管理", "plugins-"),
    ] {
        app.assert_page_ui_contract(nav_id, title, prefix, PageDataState::Filled);
        match nav_id {
            "nav-home" => assert!(
                app.text("home-current-uid-value").contains(UID),
                "填充态首页必须显示当前 UID"
            ),
            "nav-account" => {
                assert!(
                    app.has("account-overview-section"),
                    "填充态账号管理页应显示总览区域"
                );
                let sidebar_account = app.text("nav-account");
                assert!(
                    sidebar_account.contains(&format!("UID {UID}")),
                    "侧栏账号卡必须显示完整 UID 以便区分同前缀账号：{sidebar_account:?}"
                );
                assert!(
                    !sidebar_account.contains("123450…"),
                    "侧栏账号卡不得截断掉 UID 尾号：{sidebar_account:?}"
                );
                assert_eq!(app.text("account-active-uid"), format!("UID {UID}"));
                assert!(app.text("account-metric-mora-value").contains("700万"));
                assert!(app.text("account-metric-mora-delta").contains("-169万"));
                assert_eq!(app.text("account-metric-weapons-value"), "2");
                assert!(app.text("account-metric-weapons-delta").contains("+1"));
                assert_eq!(app.text("account-metric-low-artifacts-value"), "1 / 1");
                assert!(
                    app.has("game-sign-in-card"),
                    "已授权填充态应渲染游戏签到卡片"
                );
                assert!(
                    app.text("account-authorization-card").contains("有效"),
                    "已授权填充态应显示有效授权"
                );
                assert_eq!(
                    app.primary_action_nodes(),
                    vec!["account-primary-cta".to_owned()],
                    "账号管理页应只保留页头一个主操作"
                );
                let switcher = app.text("account-uid-switcher-toggle");
                assert!(
                    switcher.contains(&format!("切换 UID · {UID}")),
                    "页头 UID 切换按钮需带动词与当前 UID：{switcher:?}"
                );
                let community = app.text("community-sign-in-today");
                assert!(community.contains("社区签到"), "{community}");
                assert!(community.contains("米游币"), "{community}");
                let game = app.text("game-sign-in-section");
                assert!(game.contains("游戏签到"), "{game}");
                assert!(game.contains("原神 · 天空岛（国服官服）"), "{game}");
                assert!(game.contains("UID 123450541"), "{game}");
                assert!(!game.contains("原神游戏签到"), "{game}");
                let (_, metric_spans) =
                    app.visible_text_spans_matching_prefix("account-metric-mora-card", "__none__")?;
                assert!(!metric_spans.is_empty(), "指标条应渲染文本");
                for (text, spans) in metric_spans {
                    for (_, size, _) in spans {
                        assert!(
                            size < 20.0,
                            "数据概览指标不应使用 20px 大字：{text} ({size}px)"
                        );
                    }
                }
            }
            "nav-profile" => {
                assert_eq!(
                    app.text("profile-active-uid"),
                    format!("当前游戏 UID：{UID}")
                );
                assert!(
                    app.has("roster-character-open-Traveler-Anemo"),
                    "填充态已拥有角色应挂载捕获到的角色"
                );
            }
            "nav-wishes" => {
                assert!(
                    !app.has("wishes-empty-state") && app.has("wish-pool-character"),
                    "有记录祈愿页不应再显示空态"
                );
                assert!(
                    app.has("wish-import-open") && app.has("wish-export-open"),
                    "有记录祈愿页应提供唯一的导入主操作与合并后的导出入口"
                );
            }
            "nav-inventory" => {
                assert!(
                    !app.has("inventory-empty-state") && app.has("inventory-summary"),
                    "有记录背包页不应再显示空态"
                );
            }
            "nav-achievements" => {
                assert!(
                    !app.has("achievements-empty-state") && app.has("achievement-overview"),
                    "有记录成就页不应再显示空态"
                );
            }
            _ => {}
        }
    }

    app.press("nav-account");
    app.press("account-uid-mask-toggle");
    assert_eq!(app.text("account-active-uid"), "UID 12*****41");
    app.press("account-uid-mask-toggle");
    assert_eq!(app.text("account-active-uid"), format!("UID {UID}"));

    app.press("account-metric-wishes-card");
    assert!(app.has("wish-pool-standard"));
    app.press("nav-account");
    app.press("account-metric-characters-card");
    assert!(app.has("roster-character-open-Traveler-Anemo"));
    app.press("nav-account");
    app.press("account-metric-artifacts-card");
    assert!(app.has("inventory-summary"));
    app.press("nav-account");

    assert!(app.has("community-sign-in-calendar-toggle"));
    assert!(app.has("game-sign-in-history-toggle"));
    assert!(!app.has("community-sign-in-calendar"));
    assert!(!app.has("game-sign-in-history"));
    app.press("community-sign-in-calendar-toggle");
    app.press("game-sign-in-history-toggle");
    app.set_viewport(760.0, 900.0);
    app.set_dark(true);
    let content = app.frame("launcher-content");
    for test_id in [
        "community-sign-in-today",
        "community-sign-in-status",
        "community-sign-in-history",
        "community-sign-in-calendar",
        "game-sign-in-section",
        "game-sign-in-status",
        "game-sign-in-history",
    ] {
        assert!(
            app.has(test_id),
            "dark community 760x900: missing test id {test_id}"
        );
        let frame = app.frame(test_id);
        assert!(
            frame.size.width.0 > 0.0 && frame.size.width.0 <= content.size.width.0 + 1.0,
            "dark community 760x900: {test_id} overflows: frame={frame:?}, content={content:?}"
        );
    }
    assert!(app.text("game-sign-in-status").starts_with("今日已签到"));
    Ok(())
}

#[test]
fn achievement_row_distinguishes_title_description_and_meta_styles() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &["123450541".to_owned()])?;
    app.press("nav-achievements");
    let (_, heading_nodes) =
        app.visible_text_spans_matching_prefix("achievement-heading", "toggle-")?;
    let heading = heading_nodes
        .iter()
        .find(|(text, _)| text.contains("的成就合辑"))
        .ok_or_else(|| format!("missing achievement page heading: {heading_nodes:?}"))?;
    assert!(
        heading
            .1
            .iter()
            .all(|&(_, size, weight)| (size - 16.0).abs() < 0.1 && weight == 600),
        "achievement page heading must use the 16px SemiBold card_heading style: {heading:?}"
    );
    let (row_test_id, text_nodes) =
        app.visible_text_spans_matching_prefix("achievement-row-", "toggle-")?;
    let (_, title_spans) = text_nodes
        .iter()
        .find(|(_, spans)| {
            spans
                .iter()
                .any(|&(_, size, weight)| (size - 14.0).abs() < 0.1 && weight >= 600)
        })
        .ok_or_else(|| format!("{row_test_id} missing 14px SemiBold title span: {text_nodes:?}"))?;
    let title_style = title_spans[0];
    let has_distinct_secondary = text_nodes.iter().any(|(text, spans)| {
        !text.trim().is_empty()
            && spans
                .iter()
                .any(|&span| span != title_style && (span.1 <= 13.0 || span.2 < title_style.2))
    });
    assert!(
        has_distinct_secondary,
        "{row_test_id}: description/metadata must differ visually from achievement title {text_nodes:?}"
    );
    Ok(())
}

/// Sorts `samples` and reports the least contended and typical sample.
fn perf_summary(samples: &mut [f64]) -> String {
    samples.sort_by(f64::total_cmp);
    format!(
        "min={:.1}ms median={:.1}ms",
        samples.first().copied().unwrap_or_default(),
        samples.get(samples.len() / 2).copied().unwrap_or_default()
    )
}

/// Manual measurement for issue #185, never part of the normal suite:
/// `cargo test -p genshin-go-workbench --lib -- --ignored perf_data_dense`.
///
/// Prints, per data-dense page, the number of mounted list rows (the focus
/// stops a page would hold) and the wall clock of opening it or changing a
/// filter, measured through the `LayoutHarness` rebuild.
#[cfg(target_os = "windows")]
#[test]
#[ignore = "manual performance measurement for issue #185"]
#[expect(
    clippy::too_many_lines,
    reason = "one manual measurement walks every data-dense page it reports"
)]
fn perf_data_dense_pages_report_mounted_lists_and_filter_cost() -> Result<(), String> {
    use std::time::Instant;

    let elapsed = |start: Instant| start.elapsed().as_secs_f64() * 1000.0;
    let timed = |app: &mut LayoutHarness, action: &mut dyn FnMut(&mut LayoutHarness)| {
        let started = Instant::now();
        action(app);
        elapsed(started)
    };

    // 1. Encyclopedia: one 1000+ member collection detail.
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");
    app.type_text("encyclopedia-search", "天地万象");
    let target = app
        .ids
        .keys()
        .find(|id| id.starts_with("encyclopedia-result-achievement"))
        .cloned()
        .ok_or("missing the 天地万象 search hit")?;
    let open_ms = timed(&mut app, &mut |app| app.press(&target));
    eprintln!(
        "METRIC encyclopedia-collection open_ms={open_ms:.1} member_chips={} page_nodes={}",
        app.mounted("encyclopedia-link-achievements-"),
        app.attached.len()
    );
    drop(app);

    // 2. Encyclopedia: expanding a broad search group.
    let mut app = LayoutHarness::open(1320.0, 870.0, Vec::new(), None, &[])?;
    app.press("nav-encyclopedia");
    app.type_text("encyclopedia-search", "的");
    let expand = "encyclopedia-search-expand-characters";
    if app.has(expand) {
        let summary = app.text("encyclopedia-search-summary");
        let expand_ms = timed(&mut app, &mut |app| app.press(expand));
        eprintln!(
            "METRIC encyclopedia-search expand_ms={expand_ms:.1} summary={summary:?} collapsed_rows=8 expanded_rows={}",
            app.mounted("encyclopedia-result-characters-")
        );
    }
    drop(app);

    // 3. Achievements: 75+ collection sidebar and a filter keystroke.
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &["100000001".to_owned()])?;
    let open_ms = timed(&mut app, &mut |app| app.press("nav-achievements"));
    let mut filter_ms = Vec::new();
    for query in [
        "探索", "冒险", "挑战", "旅途", "世界", "旅行", "寻找", "收集", "解锁", "完成", "隐藏",
        "宝箱",
    ] {
        filter_ms.push(timed(&mut app, &mut |app| {
            app.type_text("achievement-search", query);
        }));
    }
    eprintln!(
        "METRIC achievements open_ms={open_ms:.1} collection_buttons={} rows={} filter={}",
        app.mounted("achievement-collection-"),
        app.mounted("achievement-row-"),
        perf_summary(&mut filter_ms)
    );
    app.type_text("achievement-search", "");
    let mut page_ms = Vec::new();
    for _ in 0..8 {
        if !app.has("achievement-page-next") {
            break;
        }
        page_ms.push(timed(&mut app, &mut |app| {
            app.press("achievement-page-next");
        }));
    }
    eprintln!(
        "METRIC achievements page_turn={} rows_after={}",
        perf_summary(&mut page_ms),
        app.mounted("achievement-row-")
    );
    drop(app);

    // 4. Wishes: 2000 records, then a 5-star progress list and searches.
    let wishes: Vec<crate::wishes::archive::Wish> =
        serde_json::from_value(serde_json::Value::Array(
            (1..=2000)
                .map(|index| {
                    let rarity = if index % 10 == 0 {
                        "5"
                    } else if index % 3 == 0 {
                        "4"
                    } else {
                        "3"
                    };
                    serde_json::json!({
                        "id": index.to_string(),
                        "time": format!("2025-10-09 {:02}:{:02}:00", index % 24, index % 60),
                        "item_id": if rarity == "5" { "10000003" } else { "11301" },
                        "name": format!("测试{index}"),
                        "gacha_type": "301",
                        "uigf_gacha_type": "301",
                        "rank_type": rarity,
                        "item_type": "角色",
                    })
                })
                .collect(),
        ))
        .map_err(|error| error.to_string())?;
    let mut app = LayoutHarness::open_prepared(1040.0, 720.0, Vec::new(), None, move |db| {
        db.select_uid("100000001", true)?;
        let plan = crate::wishes::store::plan("100000001", &wishes, &[]);
        db.write(|tx| crate::wishes::store::insert(tx, &plan))
    })?;
    let open_ms = timed(&mut app, &mut |app| app.press("nav-wishes"));
    let mut filter_ms = Vec::new();
    for index in 1..=12 {
        filter_ms.push(timed(&mut app, &mut |app| {
            app.type_text("wish-search", &format!("测试{index}"));
        }));
    }
    eprintln!(
        "METRIC wishes open_ms={open_ms:.1} progress_rows={} filter={}",
        app.mounted("wish-progress-link-"),
        perf_summary(&mut filter_ms)
    );
    app.type_text("wish-search", "");
    let mut page_ms = Vec::new();
    for _ in 0..8 {
        if !app.has("wish-detail-next") {
            break;
        }
        page_ms.push(timed(&mut app, &mut |app| {
            app.press("wish-detail-next");
        }));
    }
    eprintln!(
        "METRIC wishes page_turn={} rows_after={}",
        perf_summary(&mut page_ms),
        app.mounted("wish-detail-row-")
    );
    drop(app);

    // 5. Inventory: 800 materials, filtered by keystroke.
    let materials = (0..800)
        .map(|index: u32| (format!("TestMaterial{index:03}"), 10 + index))
        .collect();
    let inventory = crate::inventory::archive::Inventory {
        weapons: Vec::new(),
        artifacts: Vec::new(),
        materials,
    };
    let mut app = LayoutHarness::open_prepared(1040.0, 720.0, Vec::new(), None, move |db| {
        db.select_uid("100000001", true)?;
        crate::inventory::save_captured_inventory(db, "100000001", &inventory, 1_760_000_000_000)?;
        Ok(())
    })?;
    let open_ms = timed(&mut app, &mut |app| {
        app.press("nav-inventory");
        app.press("inventory-category-materials");
    });
    let mut switch_ms = Vec::new();
    for _ in 0..6 {
        switch_ms.push(timed(&mut app, &mut |app| {
            app.press("inventory-category-weapons");
            app.press("inventory-category-materials");
        }));
    }
    let mut filter_ms = Vec::new();
    for index in 1..=12 {
        filter_ms.push(timed(&mut app, &mut |app| {
            app.type_text("inventory-search", &format!("TestMaterial{index}"));
        }));
    }
    eprintln!(
        "METRIC inventory open_ms={open_ms:.1} switch={} cards={} filter={}",
        perf_summary(&mut switch_ms),
        app.mounted("inventory-material-card-"),
        perf_summary(&mut filter_ms)
    );
    app.type_text("inventory-search", "");
    let mut page_ms = Vec::new();
    for _ in 0..8 {
        if !app.has("inventory-page-next") {
            break;
        }
        page_ms.push(timed(&mut app, &mut |app| {
            app.press("inventory-page-next");
        }));
    }
    eprintln!(
        "METRIC inventory page_turn={} cards_after={}",
        perf_summary(&mut page_ms),
        app.mounted("inventory-material-card-")
    );
    drop(app);

    // 6. Growth: the character picker over the whole catalog.
    let mut app = LayoutHarness::open(
        1040.0,
        720.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &["100000001".to_owned()],
    )?;
    app.press("nav-profile");
    app.press("profile-tab-growth");
    let mut filter_ms = Vec::new();
    for query in [
        "旅行",
        "奇偶",
        "胡桃",
        "钟离",
        "夜兰",
        "甘雨",
        "刻晴",
        "温迪",
        "可莉",
        "迪卢克",
        "琴",
        "莫娜",
    ] {
        filter_ms.push(timed(&mut app, &mut |app| {
            app.type_text("growth-search", query);
        }));
    }
    eprintln!(
        "METRIC growth picker filter={} plans={}",
        perf_summary(&mut filter_ms),
        app.mounted("growth-plan-")
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn account_sidebar_card_and_uid_space_panel_render_honest_states() -> Result<(), String> {
    let mut app = LayoutHarness::open(1040.0, 720.0, Vec::new(), None, &[])?;
    let sidebar_text = app.text("nav-account");
    assert!(sidebar_text.contains("未登录账号"));
    assert!(sidebar_text.contains("未授权"));

    app.press("launcher-sidebar-toggle");
    let collapsed = app.absolute_frame("nav-account");
    assert_inside(
        collapsed,
        app.absolute_frame("launcher-sidebar"),
        "collapsed nav-account",
    );
    app.press("launcher-sidebar-toggle");

    app.press("nav-account");
    app.press("account-uid-switcher-toggle");
    app.type_text("game-uid", "123456789");
    app.press("account-create-uid");
    assert_eq!(app.text("account-active-uid"), "UID 123456789");
    assert_eq!(app.text("account-stat-adventure-rank"), "—");
    assert_eq!(app.text("account-stat-achievements"), "—");
    assert_eq!(app.text("account-metric-mora-value"), "—");
    assert_eq!(app.text("account-metric-mora-delta"), "导入背包快照后显示");

    let mut one_snap = LayoutHarness::open_prepared(1040.0, 720.0, Vec::new(), None, |db| {
        db.select_uid("123456789", true)?;
        let inv = crate::inventory::archive::Inventory {
            weapons: Vec::new(),
            artifacts: Vec::new(),
            materials: std::collections::BTreeMap::from([("Mora".into(), 1_234_567)]),
        };
        crate::inventory::save_captured_inventory(db, "123456789", &inv, 1_760_000_000_000)?;
        Ok(())
    })?;
    one_snap.press("nav-account");
    assert_eq!(
        one_snap.text("account-metric-mora-delta"),
        "需 2 份快照对比"
    );
    Ok(())
}
