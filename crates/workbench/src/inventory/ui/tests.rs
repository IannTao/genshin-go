use super::*;
use crate::launcher::fixtures::{
    backup_paths_from_message, preset_artifact, seed_sign_in_account, write_good_materials_fixture,
};
use crate::launcher::page_harness::{PageHarness, SAMPLE_DAY, TempDirGuard, TestMiyoushe};
use crate::local_db::{AppDataDir, LocalDb};
use std::{
    ops::{Deref, DerefMut},
    rc::Rc,
};

struct InventoryHarness {
    ui: PageHarness,
    root: TempDirGuard,
}

impl Deref for InventoryHarness {
    type Target = PageHarness;

    fn deref(&self) -> &Self::Target {
        &self.ui
    }
}

impl DerefMut for InventoryHarness {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.ui
    }
}

impl InventoryHarness {
    fn open_prepared(
        width: f32,
        height: f32,
        prepare: impl FnOnce(&LocalDb) -> Result<(), String>,
    ) -> Result<Self, String> {
        let root = TempDirGuard::new("inventory-page")?;
        let app_data = AppDataDir::new(&root.0)?;
        let db = {
            let db = LocalDb::open(app_data)?;
            prepare(&db)?;
            db
        };
        let initial_profile = db.load_profile()?;
        let switch_uids = initial_profile.uids.clone();
        let app_data = AppDataDir::new(&root.0)?;
        let db_for_view = db.clone();
        let ui = PageHarness::open(width, height, move || {
            let _keyboard = genshin_go_ui::keyboard::KeyboardFocus::install();
            let profile = signal(initial_profile);
            let section = crate::inventory::section(crate::inventory::InventoryContext {
                db: Ok(db_for_view.clone()),
                profile,
                revision: signal(0_u64),
                encyclopedia: crate::encyclopedia::Encyclopedia::open(&app_data).ok(),
                miyoushe: Rc::new(TestMiyoushe::new(SAMPLE_DAY)),
                open_profile: Rc::new(|| {}),
                open_library: Rc::new(|_| {}),
            });
            let controls = view().children(switch_uids.into_iter().map(move |uid| {
                let db = db_for_view.clone();
                view()
                    .test_id(&format!("test-switch-uid-{uid}"))
                    .w(px(0.0))
                    .h(px(0.0))
                    .on_press(move || {
                        if let Ok(next) = db.select_uid(&uid, false) {
                            profile.set(next);
                        }
                    })
                    .into_element()
            }));
            view()
                .w_full()
                .h_full()
                .flex_col()
                .child(
                    view()
                        .test_id("launcher-content")
                        .w_full()
                        .min_w(px(0.0))
                        .p(px(16.0))
                        .child(section),
                )
                .child(controls)
        });
        Ok(Self { ui, root })
    }

    fn switch_uid(&mut self, uid: &str) {
        self.press(&format!("test-switch-uid-{uid}"));
    }
}

#[cfg(target_os = "windows")]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one seeded inventory proves browsing, search, sorting, GOOD import, backup, history, cancellation, and UID isolation"
)]
fn inventory_browses_searches_sorts_imports_and_keeps_per_uid_history() -> Result<(), String> {
    const UID_A: &str = "123450901";
    const UID_B: &str = "123450902";
    const CAPTURED_MS: i64 = 1_760_000_000_000;

    let mut app = InventoryHarness::open_prepared(1200.0, 1100.0, |db| {
        let inventory = crate::inventory::archive::Inventory {
            weapons: vec![
                crate::inventory::archive::Weapon {
                    key: "DullBlade".into(),
                    level: 20,
                    ascension: 1,
                    refinement: 1,
                    location: None,
                    lock: Some(false),
                    extra: std::collections::BTreeMap::default(),
                },
                crate::inventory::archive::Weapon {
                    key: "Absolution".into(),
                    level: 60,
                    ascension: 3,
                    refinement: 1,
                    location: Some("Traveler".into()),
                    lock: Some(true),
                    extra: std::collections::BTreeMap::default(),
                },
                crate::inventory::archive::Weapon {
                    key: "AmosBow".into(),
                    level: 70,
                    ascension: 4,
                    refinement: 1,
                    location: None,
                    lock: Some(false),
                    extra: std::collections::BTreeMap::default(),
                },
            ],
            artifacts: vec![preset_artifact(
                "GladiatorsFinale",
                "flower",
                20,
                "hp",
                Some("Traveler"),
                &[("critRate_", 6.6)],
            )],
            materials: std::collections::BTreeMap::from([("Mora".into(), 100)]),
        };
        crate::inventory::save_captured_inventory(db, UID_A, &inventory, CAPTURED_MS)?;
        db.select_uid(UID_B, true)?;
        db.select_uid(UID_A, false)?;
        Ok(())
    })?;

    let path = app.root.0.join("good-materials.json");
    write_good_materials_fixture(&path, UID_A, "2026-10-09T08:00:00+08:00", 500)?;

    let initial_raw = crate::inventory::archive::CaptureTime::from_millis(CAPTURED_MS)?.original;
    let initial_time = crate::profile::snapshot_time_from_raw(&initial_raw)
        .ok_or_else(|| format!("invalid capture time: {initial_raw}"))?;
    let status = app.text("inventory-status-strip");
    assert!(status.contains(&initial_time.display), "{status}");
    assert!(status.contains(&initial_time.relative), "{status}");
    assert!(status.contains("内置抓包"), "{status}");
    assert!(!status.contains("格式"), "{status}");
    assert!(!status.contains("+00:00"), "{status}");
    assert!(!status.contains("时区"), "{status}");
    assert!(app.has("inventory-stale-badge"));
    assert!(app.has("inventory-stale-import"));
    app.press("inventory-stale-import");
    assert!(app.has("inventory-import-panel"));
    app.press("inventory-import-toggle");
    assert!(!app.has("inventory-import-panel"));
    assert!(app.text("inventory-summary").contains("武器 · 共 3 项"));
    assert!(app.text("inventory-weapon-title-0").contains("赦罪"));
    assert!(
        app.text("inventory-weapon-detail-0")
            .contains("装备于 旅行者")
    );
    assert!(!app.text("inventory-weapon-detail-0").contains("Traveler"));

    app.type_text("inventory-search", "弓");
    assert!(app.text("inventory-summary").contains("共 1 项"));
    assert!(app.text("inventory-weapon-title-0").contains("阿莫斯之弓"));
    app.type_text("inventory-search", "5星");
    assert!(app.text("inventory-summary").contains("共 2 项"));

    app.press("inventory-category-artifacts");
    assert!(
        app.text("inventory-artifact-title-0")
            .contains("角斗士的终幕礼")
    );
    assert!(
        app.text("inventory-artifact-detail-0")
            .contains("装备于 旅行者")
    );
    assert!(!app.text("inventory-artifact-detail-0").contains("Traveler"));
    app.press("inventory-sort-name");
    assert!(app.text("inventory-summary").contains("名称"));

    app.press("inventory-category-materials");
    app.type_text("inventory-search", "");
    assert_eq!(app.text("inventory-material-title-0"), "摩拉");
    assert_eq!(app.text("inventory-material-subtitle-0"), "数量 100");

    app.press("inventory-import-toggle");
    app.type_text("inventory-file", &path.to_string_lossy());
    app.press("inventory-import-read");
    assert_eq!(
        app.text("inventory-import-message"),
        "",
        "GOOD file should load without error"
    );
    assert_eq!(
        app.text("inventory-import-source"),
        "来源：导入的背包快照文件"
    );
    assert!(!app.text("inventory-import-source").contains("格式"));
    assert!(app.text("inventory-import-uid").contains(UID_A));
    assert!(
        app.text("inventory-import-captured-at")
            .contains("2026-10-09 08:00（UTC+8）")
    );
    assert_eq!(app.text("inventory-import-timezone"), "时区：UTC+8");
    assert_eq!(app.text("inventory-import-coverage"), "覆盖类别：材料");

    app.press(&format!("inventory-import-preview-{UID_A}"));
    assert!(
        app.text("inventory-import-preview-summary")
            .contains("材料 1 种")
    );
    app.press("inventory-import-cancel");
    assert!(
        app.text("inventory-import-message")
            .contains("已取消背包快照导入")
    );
    assert!(
        app.has("inventory-material-subtitle-0"),
        "inventory ids after cancel: {:?}",
        app.ids
            .keys()
            .filter(|id| id.starts_with("inventory-"))
            .collect::<Vec<_>>()
    );
    assert_eq!(app.text("inventory-material-subtitle-0"), "数量 100");

    app.type_text("inventory-file", &path.to_string_lossy());
    app.press("inventory-import-read");
    app.press(&format!("inventory-import-preview-{UID_A}"));
    app.press("inventory-import-confirm");
    let message = app.text("inventory-import-message");
    assert!(message.contains(&format!("已导入 UID {UID_A} 的背包快照")));
    let backups = backup_paths_from_message(&message);
    assert!(!backups.is_empty() && backups.iter().all(|path| path.is_file()));
    app.press("inventory-category-weapons");
    assert!(app.has("inventory-weapon-title-0"));
    app.press("inventory-category-artifacts");
    assert!(
        app.text("inventory-artifact-title-0")
            .contains("角斗士的终幕礼")
    );
    app.press("inventory-category-materials");
    assert_eq!(app.text("inventory-material-subtitle-0"), "数量 500");

    assert!(!app.has("inventory-history-panel"));
    app.press("inventory-history-toggle");
    assert!(app.has("inventory-history-panel"));
    app.press("inventory-history-1");
    assert!(app.text("inventory-status-strip").contains("2025-"));
    assert!(app.text("inventory-status-strip").contains("UTC+8"));
    app.press("inventory-history-0");
    assert!(
        app.text("inventory-status-strip")
            .contains("2026-10-09 08:00（UTC+8）")
    );

    app.switch_uid(UID_B);
    assert!(!app.has("inventory-summary"));
    assert!(app.text("launcher-content").contains("暂无背包快照"));
    app.switch_uid(UID_A);
    assert!(app.has("inventory-summary"));
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn inventory_empty_states_offer_single_primary_cta() -> Result<(), String> {
    const UID: &str = "123450921";

    let no_uid = InventoryHarness::open_prepared(1200.0, 1100.0, |_| Ok(()))?;
    assert!(no_uid.has("inventory-empty-state"));
    assert!(no_uid.has("inventory-empty-cta"));
    let primaries = no_uid.primary_action_nodes();
    assert_eq!(
        primaries.len(),
        1,
        "未选 UID 空态应只有一个主引导按钮：{primaries:?}"
    );
    assert!(no_uid.text("launcher-content").contains("前往账号管理"));

    let mut empty_snapshot = InventoryHarness::open_prepared(1200.0, 1100.0, |db| {
        db.select_uid(UID, true)?;
        Ok(())
    })?;
    assert!(empty_snapshot.has("inventory-empty-snapshot"));
    assert!(empty_snapshot.has("inventory-empty-import"));
    assert!(
        empty_snapshot
            .text("launcher-content")
            .contains("暂无背包快照")
    );
    let primaries = empty_snapshot.primary_action_nodes();
    assert_eq!(
        primaries.len(),
        1,
        "已选 UID 无快照空态应只有一个主引导按钮：{primaries:?}"
    );
    empty_snapshot.press("inventory-empty-import");
    assert!(empty_snapshot.has("inventory-import-panel"));
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn inventory_miyoushe_sync_requires_the_browsed_uid_and_keeps_equipment_visible()
-> Result<(), String> {
    const UID_A: &str = "100000001";
    const UID_B: &str = "100000002";

    let mut app = InventoryHarness::open_prepared(1200.0, 1100.0, |db| {
        seed_sign_in_account(db)?;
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
            artifacts: vec![preset_artifact(
                "GladiatorsFinale",
                "flower",
                20,
                "hp",
                Some("Traveler"),
                &[],
            )],
            materials: std::collections::BTreeMap::default(),
        };
        crate::inventory::save_captured_inventory(db, UID_A, &inventory, 1_760_000_000_000)?;
        db.select_uid(UID_B, true)?;
        db.select_uid(UID_A, false)?;
        Ok(())
    })?;

    app.press("inventory-sync-toggle");
    assert!(app.has("inventory-sync-materials"));
    app.press("inventory-sync-materials");
    app.run_tasks();
    let status = app.text("inventory-sync-status");
    assert!(
        status.contains(&format!("已从米游社同步 UID {UID_A} 的 2 种材料")),
        "{status}"
    );
    let backups = backup_paths_from_message(&status);
    assert!(!backups.is_empty() && backups.iter().all(|path| path.is_file()));

    app.press("inventory-category-weapons");
    assert_eq!(app.text("inventory-weapon-title-0"), "无锋剑");
    app.press("inventory-category-artifacts");
    assert!(
        app.text("inventory-artifact-title-0")
            .contains("角斗士的终幕礼")
    );
    app.press("inventory-category-materials");
    assert_eq!(app.text("inventory-material-title-0"), "摩拉");
    assert_eq!(app.text("inventory-material-subtitle-0"), "数量 500");

    app.switch_uid(UID_B);
    assert!(!app.has("inventory-sync-materials"));
    assert!(app.has("inventory-sync-unavailable"));
    assert!(!app.has("inventory-summary"));
    Ok(())
}
