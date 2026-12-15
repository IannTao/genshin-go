use super::*;
use crate::launcher::page_harness::{PageHarness, TempDirGuard};
use crate::local_db::{AppDataDir, LocalDb};
use crate::profile::Profile;
use std::{cell::RefCell, rc::Rc};

#[cfg(target_os = "windows")]
#[test]
fn growth_lists_traveler_elements_from_the_pack_and_loads_legacy_plans() -> Result<(), String> {
    const UID: &str = "123450913";

    let root = TempDirGuard::new("growth-page")?;
    let app_data = AppDataDir::new(&root.0)?;
    let db = {
        let db = LocalDb::open(app_data.clone())?;
        db.select_uid(UID, true)?;
        crate::growth::seed_character_plan_for_test(
            &db,
            UID,
            "traveler-702",
            (1, 0, 1),
            (40, 1, 1),
        )?;
        db
    };
    let initial_profile = db.load_profile()?;
    let profile_slot = Rc::new(RefCell::new(None::<Signal<Profile>>));
    let slot = Rc::clone(&profile_slot);
    let db_for_view = db.clone();
    let mut app = PageHarness::open(1200.0, 1100.0, move || {
        let _keyboard = genshin_go_ui::keyboard::KeyboardFocus::install();
        let profile = signal(initial_profile);
        *slot.borrow_mut() = Some(profile);
        let section = crate::growth::section(crate::growth::GrowthContext {
            db: Ok(db_for_view),
            profile,
            plan_revision: signal(0_u64),
            inventory_revision: signal(0_u64),
            encyclopedia: crate::encyclopedia::Encyclopedia::open(&app_data).ok(),
            open_inventory: Rc::new(|| {}),
            open_library: Rc::new(|_| {}),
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
    let _profile = profile_slot.borrow_mut().take();

    assert!(app.has("growth-plan-growth-traveler-702"));
    app.press("growth-plan-growth-traveler-702");
    let editor = app.text("launcher-content");
    assert!(editor.contains("旅行者（火元素）的养成计划"), "{editor}");
    assert!(editor.contains("摩拉 · 需求"), "{editor}");

    app.type_text("growth-search", "旅行者");
    let picker = app.text("launcher-content");
    for element in ["风", "岩", "雷", "水", "火", "冰", "草"] {
        assert!(
            picker.contains(&format!("规划旅行者（{element}元素）")),
            "missing {element} Traveler depot: {picker}"
        );
    }
    app.type_text("growth-search", "奇偶");
    let picker = app.text("launcher-content");
    assert!(picker.contains("规划奇偶·男性"), "{picker}");
    assert!(picker.contains("规划奇偶·女性"), "{picker}");
    Ok(())
}
