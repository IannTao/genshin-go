use crate::game_proxy::protocol::AgentEvent;
use crate::launcher::fixtures::{
    preset_artifact, preset_character, seed_detail_roster, seed_injection_enabled,
};
use crate::launcher::tests::harness::LayoutHarness;
use crate::local_db::LocalDb;
use std::path::PathBuf;
#[test]
fn game_proxy_status_matches_home_character_detail_and_plugin_entry() -> Result<(), String> {
    let mut app = LayoutHarness::open_prepared_proxy(
        1100.0,
        900.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "disconnected",
        |db| {
            seed_injection_enabled(db)?;
            seed_detail_roster(db)
        },
    )?;
    let states = [
        ("injection-disabled", "注入未开启"),
        ("game-not-running", "游戏未运行"),
        ("disconnected", "未连接"),
        ("connected", "已连接"),
        ("version-mismatch", "版本不匹配"),
    ];
    for (key, label) in states {
        app.set_proxy_status(key);
        assert_eq!(app.text("home-preset-badge-text"), label);
    }

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    for (key, label) in states {
        app.set_proxy_status(key);
        assert_eq!(
            app.text("profile-character-detail-proxy-status"),
            format!("状态：{label}")
        );
        if key == "connected" {
            assert!(!app.has("profile-character-detail-readonly"));
            assert!(app.has("profile-character-detail-preset-create"));
            assert!(!app.has("profile-character-detail-preset-create-disabled"));
        } else {
            assert!(
                app.text("profile-character-detail-readonly")
                    .contains("只读模式")
            );
            assert!(!app.has("profile-character-detail-preset-create"));
            assert!(
                app.text("profile-character-detail-preset-create-disabled")
                    .contains("只读")
            );
        }
    }

    app.press("nav-plugins");
    let plugin_states = [
        ("injection-disabled", "注入总开关已关闭，代理未加载"),
        ("game-not-running", "已启用，启动游戏后自动连接"),
        ("disconnected", "已启用，等待游戏内代理连接"),
        ("connected", "已启用，游戏内代理已连接"),
        ("version-mismatch", "已启用，代理版本不匹配"),
    ];
    for (key, expected) in plugin_states {
        app.set_proxy_status(key);
        assert_eq!(app.text("plugins-builtin-agent-status"), expected);
    }
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one seeded UID pair proves detail rendering, return state, and preset isolation"
)]
fn character_detail_keeps_roster_tab_and_scopes_presets_to_the_browsed_uid() -> Result<(), String> {
    const UID_A: &str = "123450111";
    const UID_B: &str = "123450222";

    let mut app = LayoutHarness::open_prepared(
        1040.0,
        900.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        |db| {
            let artifact =
                |slot_key: &str, main_stat_key: &str| crate::inventory::archive::Artifact {
                    set_key: "GladiatorsFinale".into(),
                    slot_key: slot_key.into(),
                    rarity: 5,
                    main_stat_key: main_stat_key.into(),
                    level: 20,
                    substats: Vec::new(),
                    unactivated_substats: Vec::new(),
                    location: Some("Traveler".into()),
                    lock: Some(false),
                    extra: std::collections::BTreeMap::default(),
                };
            let inventory = crate::inventory::archive::Inventory {
                weapons: Vec::new(),
                artifacts: vec![
                    artifact("flower", "hp"),
                    artifact("plume", "atk"),
                    artifact("sands", "atk_"),
                    artifact("goblet", "pyro_dmg_"),
                    artifact("circlet", "critDMG_"),
                ],
                materials: std::collections::BTreeMap::default(),
            };
            crate::inventory::save_captured_inventory(db, UID_A, &inventory, 1_760_000_000_000)?;
            let character = |guid: &str, element: &str, constellation, auto, skill, burst| {
                crate::roster::Character {
                    guid: Some(guid.into()),
                    config_id: Some("10000005".into()),
                    key: "Traveler".into(),
                    element: Some(element.into()),
                    level: 80,
                    ascension: 5,
                    constellation,
                    talent: crate::roster::Talent { auto, skill, burst },
                }
            };
            crate::roster::save_captured(
                db,
                UID_A,
                &[character("guid-anemo", "Anemo", 4, 6, 7, 8)],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            crate::roster::save_captured(
                db,
                UID_B,
                &[character("guid-geo", "Geo", 2, 5, 6, 7)],
                1_760_000_000_000,
                1_760_000_000_200,
            )?;
            let binding =
                |slot: crate::presets::Slot, guid: &str| crate::presets::PresetSlotBinding {
                    slot,
                    instance_guid: guid.into(),
                    fingerprint: guid.into(),
                    set_key: "GladiatorsFinale".into(),
                    rarity: 5,
                    level: 20,
                    main_stat_key: "atk_".into(),
                };
            for (uid, guid, name) in [
                (UID_A, "guid-anemo", "A 配装"),
                (UID_B, "guid-geo", "B 配装"),
            ] {
                crate::presets::save_preset(
                    db,
                    &crate::presets::PresetDraft {
                        uid: uid.into(),
                        character_guid: guid.into(),
                        config_id: "10000005".into(),
                        character_name: "空".into(),
                        name: name.into(),
                        slots: vec![
                            binding(crate::presets::Slot::Flower, &format!("{guid}-flower")),
                            binding(crate::presets::Slot::Sands, &format!("{guid}-sands")),
                        ],
                    },
                )?;
            }
            db.select_uid(UID_A, false)?;
            Ok(())
        },
    )?;

    app.press("nav-profile");
    assert_eq!(
        app.text("profile-active-uid"),
        format!("当前游戏 UID：{UID_A}")
    );
    assert!(app.has("profile-roster-panel"));
    app.press("profile-tab-growth");
    app.press("profile-tab-roster");
    app.press("roster-character-open-Traveler-Anemo");

    assert!(app.has("profile-character-detail"));
    assert_eq!(app.text("profile-character-detail-name"), "角色详情：空");
    assert_eq!(
        app.text("profile-character-detail-element"),
        "元素：风 · 稀有度：5 星"
    );
    assert_eq!(
        app.text("profile-character-detail-level"),
        "等级 80 · 突破 5"
    );
    assert_eq!(app.text("profile-character-detail-constellation"), "命座 4");
    assert_eq!(app.text("profile-character-detail-talents"), "天赋 6/7/8");
    assert!(
        app.text("profile-character-detail-artifact-time")
            .starts_with("采集时间：")
    );
    assert_eq!(
        app.text("profile-character-detail-artifact-flower"),
        "生之花 · 角斗士的终幕礼 · +20 · 生命值"
    );
    assert_eq!(
        app.text("profile-character-detail-artifact-sands"),
        "时之沙 · 角斗士的终幕礼 · +20 · 攻击力百分比"
    );
    assert_eq!(app.text("profile-character-detail-preset-0-name"), "A 配装");
    let slots = app.text("profile-character-detail-preset-0-slots");
    assert!(slots.contains("生之花：角斗士的终幕礼 +20 攻击力百分比"));
    assert!(slots.contains("时之沙：角斗士的终幕礼 +20 攻击力百分比"));
    assert!(slots.contains("死之羽：空位"));
    assert!(!app.has("profile-character-detail-preset-1-name"));

    app.press("profile-character-detail-back");
    assert_eq!(
        app.text("profile-active-uid"),
        format!("当前游戏 UID：{UID_A}")
    );
    assert!(app.has("profile-roster-panel"));
    assert!(app.has("roster-character-open-Traveler-Anemo"));
    assert!(!app.has("profile-character-detail-name"));

    app.press("nav-account");
    app.press("account-uid-switcher-toggle");
    app.press(&format!("account-switch-uid-{UID_B}"));
    app.press("nav-profile");
    assert_eq!(
        app.text("profile-active-uid"),
        format!("当前游戏 UID：{UID_B}")
    );
    app.press("roster-character-open-Traveler-Geo");
    assert_eq!(app.text("profile-character-detail-name"), "角色详情：空");
    assert_eq!(
        app.text("profile-character-detail-artifact-empty"),
        "暂无包含圣遗物的背包快照"
    );
    assert!(
        !app.has("profile-character-detail-artifact-flower"),
        "no snapshot should not render five empty slot rows"
    );
    assert_eq!(app.text("profile-character-detail-preset-0-name"), "B 配装");
    assert!(!app.has("profile-character-detail-preset-1-name"));

    app.press("profile-character-detail-back");
    assert_eq!(
        app.text("profile-active-uid"),
        format!("当前游戏 UID：{UID_B}")
    );
    assert!(app.has("profile-roster-panel"));
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one seeded inventory proves creation, validation, filtering, ordering, persistence, and UID isolation"
)]
fn preset_editor_creates_with_empty_slots_and_keeps_results_after_reopen() -> Result<(), String> {
    const UID_A: &str = "123450311";
    const UID_B: &str = "123450322";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            let inventory = crate::inventory::archive::Inventory {
                weapons: Vec::new(),
                artifacts: vec![
                    preset_artifact(
                        "AlphaSet",
                        "flower",
                        20,
                        "hp",
                        Some("Traveler"),
                        &[("critRate_", 6.6)],
                    ),
                    preset_artifact("BetaSet", "flower", 4, "hp", None, &[("critDMG_", 7.0)]),
                    preset_artifact("AlphaSet", "plume", 20, "atk", Some("Traveler"), &[]),
                    preset_artifact("AlphaSet", "sands", 12, "atk_", Some("Traveler"), &[]),
                    preset_artifact("AlphaSet", "goblet", 16, "pyro_dmg_", Some("Traveler"), &[]),
                    preset_artifact("AlphaSet", "circlet", 8, "critDMG_", Some("Traveler"), &[]),
                ],
                materials: std::collections::BTreeMap::default(),
            };
            crate::inventory::save_captured_inventory(db, UID_A, &inventory, 1_760_000_000_000)?;
            crate::roster::save_captured(
                db,
                UID_A,
                &[preset_character("guid-anemo", "Anemo")],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            crate::roster::save_captured(
                db,
                UID_B,
                &[preset_character("guid-geo", "Geo")],
                1_760_000_000_000,
                1_760_000_000_200,
            )?;
            db.select_uid(UID_A, false)?;
            Ok(())
        },
    )?;

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert!(app.has("profile-character-detail-preset-create"));
    app.press("profile-character-detail-preset-create");
    assert_eq!(app.text("profile-preset-editor-name"), "");
    app.type_text("profile-preset-editor-name", "开荒配装");

    app.press("profile-preset-editor-save");
    assert!(
        app.text("profile-preset-error")
            .contains("至少需要绑定一件圣遗物")
    );

    app.press("profile-preset-editor-current-flower");
    assert!(
        app.text("profile-preset-editor-slot-flower-selected")
            .contains("未识别的圣遗物 +20 生命值")
    );
    app.press("profile-preset-editor-current-sands");
    assert!(
        app.text("profile-preset-editor-slot-sands-selected")
            .contains("未识别的圣遗物 +12 攻击力百分比")
    );
    app.press("profile-preset-editor-clear-sands");
    assert!(
        app.text("profile-preset-editor-slot-sands-summary")
            .contains("空位（穿戴时保留当前装备）")
    );

    app.press("profile-preset-editor-warehouse-flower");
    assert_eq!(
        app.text("profile-preset-picker-title"),
        "从仓库选择：生之花"
    );
    let first = app.text("profile-preset-picker-artifact-0-summary");
    assert!(first.contains("未识别的圣遗物 · +20 · 主词条：生命值"));
    assert!(first.contains("暴击率 +6.6"));
    app.press("profile-preset-picker-sort");
    assert!(
        app.text("profile-preset-picker-artifact-0-summary")
            .contains("未识别的圣遗物 · +4 · 主词条：生命值")
    );
    app.press("profile-preset-picker-filter-0");
    assert!(
        app.text("profile-preset-picker-artifact-0-summary")
            .contains("未识别的圣遗物 · +20")
    );
    assert!(!app.has("profile-preset-picker-artifact-1-summary"));
    app.press("profile-preset-picker-artifact-0-select");
    assert!(app.has("profile-preset-editor"));
    assert!(!app.has("profile-preset-picker"));
    assert!(
        app.text("profile-preset-editor-slot-flower-selected")
            .contains("未识别的圣遗物 +20 生命值")
    );

    app.press("profile-preset-editor-save");
    assert!(!app.has("profile-preset-editor"));
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "开荒配装"
    );
    let slots = app.text("profile-character-detail-preset-0-slots");
    assert!(slots.contains("生之花：未识别的圣遗物 +20 生命值"));
    assert!(slots.contains("时之沙：空位（穿戴时保留当前装备）"));

    let mut app = app.reopen(1200.0, 1100.0)?;
    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "开荒配装"
    );
    assert!(
        app.text("profile-character-detail-preset-0-slots")
            .contains("生之花：未识别的圣遗物 +20 生命值")
    );

    app.press("nav-account");
    app.press("account-uid-switcher-toggle");
    app.press(&format!("account-switch-uid-{UID_B}"));
    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Geo");
    assert!(app.has("profile-character-detail-preset-empty"));
    assert!(!app.has("profile-character-detail-preset-0-name"));

    app.press("nav-account");
    app.press(&format!("account-switch-uid-{UID_A}"));
    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "开荒配装"
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one seeded preset proves duplicate-name rejection, missing bindings, replacement, clearing, and delete confirmation"
)]
fn preset_editor_rejects_duplicate_names_and_edits_or_deletes_existing_presets()
-> Result<(), String> {
    const UID: &str = "123450411";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            let inventory = crate::inventory::archive::Inventory {
                weapons: Vec::new(),
                artifacts: vec![
                    preset_artifact("AlphaSet", "flower", 20, "hp", Some("Traveler"), &[]),
                    preset_artifact("AlphaSet", "sands", 20, "atk_", Some("Traveler"), &[]),
                ],
                materials: std::collections::BTreeMap::default(),
            };
            crate::inventory::save_captured_inventory(db, UID, &inventory, 1_760_000_000_000)?;
            crate::roster::save_captured(
                db,
                UID,
                &[preset_character("guid-anemo", "Anemo")],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let binding = |slot, guid: &str| crate::presets::PresetSlotBinding {
                slot,
                instance_guid: guid.into(),
                fingerprint: guid.into(),
                set_key: "AlphaSet".into(),
                rarity: 5,
                level: 20,
                main_stat_key: "hp".into(),
            };
            crate::presets::save_preset(
                db,
                &crate::presets::PresetDraft {
                    uid: UID.into(),
                    character_guid: "guid-anemo".into(),
                    config_id: "10000005".into(),
                    character_name: "Traveler".into(),
                    name: "已有配装".into(),
                    slots: vec![
                        binding(crate::presets::Slot::Flower, "missing-flower"),
                        binding(crate::presets::Slot::Sands, "missing-sands"),
                    ],
                },
            )?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "已有配装"
    );
    assert!(
        app.text("profile-character-detail-preset-0-slots")
            .contains("（缺失）")
    );

    app.press("profile-character-detail-preset-create");
    app.type_text("profile-preset-editor-name", "已有配装");
    app.press("profile-preset-editor-current-flower");
    app.press("profile-preset-editor-save");
    assert!(
        app.text("profile-preset-error")
            .contains("已存在同名圣遗物预设")
    );
    app.type_text("profile-preset-editor-name", "新配装");
    app.press("profile-preset-editor-save");
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "已有配装"
    );
    assert_eq!(app.text("profile-character-detail-preset-1-name"), "新配装");

    app.press("profile-character-detail-preset-0-edit");
    assert!(app.has("profile-preset-editor"));
    let flower = app.text("profile-preset-editor-slot-flower-selected");
    assert!(flower.contains("（缺失）"));
    app.press("profile-preset-editor-warehouse-flower");
    assert!(!app.has("profile-preset-picker-artifact-1-summary"));
    app.press("profile-preset-picker-artifact-0-select");
    assert!(
        !app.text("profile-preset-editor-slot-flower-selected")
            .contains("（缺失）")
    );
    app.press("profile-preset-editor-clear-sands");
    app.press("profile-preset-editor-save");
    let slots = app.text("profile-character-detail-preset-0-slots");
    assert!(!slots.contains("（缺失）"));
    assert!(slots.contains("时之沙：空位（穿戴时保留当前装备）"));

    app.press("profile-character-detail-preset-0-delete");
    assert!(app.text("profile-preset-delete-body").contains("已有配装"));
    app.press("profile-preset-delete-cancel");
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "已有配装"
    );
    app.press("profile-character-detail-preset-0-delete");
    app.press("profile-preset-delete-confirm");
    assert_eq!(app.text("profile-character-detail-preset-0-name"), "新配装");
    assert!(!app.has("profile-character-detail-preset-1-name"));

    let mut app = app.reopen(1200.0, 1100.0)?;
    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(app.text("profile-character-detail-preset-0-name"), "新配装");
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn preset_actions_are_read_only_when_the_agent_is_offline_or_mismatched() -> Result<(), String> {
    const UID: &str = "123450511";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "version-mismatch",
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[preset_character("guid-anemo", "Anemo")],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            crate::presets::save_preset(
                db,
                &crate::presets::PresetDraft {
                    uid: UID.into(),
                    character_guid: "guid-anemo".into(),
                    config_id: "10000005".into(),
                    character_name: "Traveler".into(),
                    name: "离线配装".into(),
                    slots: vec![crate::presets::PresetSlotBinding {
                        slot: crate::presets::Slot::Flower,
                        instance_guid: "offline-flower".into(),
                        fingerprint: "offline-flower".into(),
                        set_key: "AlphaSet".into(),
                        rarity: 5,
                        level: 20,
                        main_stat_key: "hp".into(),
                    }],
                },
            )?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "离线配装"
    );
    assert!(app.has("profile-character-detail-preset-readonly"));
    assert!(!app.has("profile-character-detail-preset-create"));
    assert!(app.has("profile-character-detail-preset-create-disabled"));
    assert!(!app.has("profile-character-detail-preset-0-edit"));
    assert!(!app.has("profile-character-detail-preset-0-delete"));

    app.set_proxy_status("connected");
    assert!(app.has("profile-character-detail-preset-create"));
    assert!(app.has("profile-character-detail-preset-0-edit"));
    assert!(app.has("profile-character-detail-preset-0-delete"));

    app.set_proxy_status("disconnected");
    assert!(!app.has("profile-character-detail-preset-0-edit"));
    assert_eq!(
        app.text("profile-character-detail-preset-0-name"),
        "离线配装"
    );
    Ok(())
}

#[cfg(target_os = "windows")]
fn wear_character(guid: &str, key: &str, element: &str) -> crate::roster::Character {
    crate::roster::Character {
        guid: Some(guid.into()),
        config_id: Some("10000005".into()),
        key: key.into(),
        element: Some(element.into()),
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
fn wear_binding(
    slot: crate::presets::Slot,
    guid: &str,
    fingerprint: &str,
) -> crate::presets::PresetSlotBinding {
    crate::presets::PresetSlotBinding {
        slot,
        instance_guid: guid.into(),
        fingerprint: fingerprint.into(),
        set_key: "AlphaSet".into(),
        rarity: 5,
        level: 20,
        main_stat_key: "hp".into(),
    }
}

#[cfg(target_os = "windows")]
fn save_wear_preset(
    db: &LocalDb,
    uid: &str,
    name: &str,
    slots: Vec<crate::presets::PresetSlotBinding>,
) -> Result<(), String> {
    save_wear_preset_for(db, uid, "1001", "10000005", "Traveler", name, slots).map(|_| ())
}

#[cfg(target_os = "windows")]
fn save_wear_preset_for(
    db: &LocalDb,
    uid: &str,
    character_guid: &str,
    config_id: &str,
    character_name: &str,
    name: &str,
    slots: Vec<crate::presets::PresetSlotBinding>,
) -> Result<i64, String> {
    crate::presets::save_preset(
        db,
        &crate::presets::PresetDraft {
            uid: uid.into(),
            character_guid: character_guid.into(),
            config_id: config_id.into(),
            character_name: character_name.into(),
            name: name.into(),
            slots,
        },
    )
}

#[cfg(target_os = "windows")]
fn enable_auto_wear_for_preset(db: &LocalDb, uid: &str, preset_id: i64) -> Result<(), String> {
    crate::presets::save_automation(
        db,
        uid,
        preset_id,
        &crate::presets::Automation {
            enabled: true,
            scene_ids: Vec::new(),
            team_members: Vec::new(),
        },
    )
}

#[cfg(target_os = "windows")]
fn enable_global_auto_wear(db: &LocalDb) -> Result<(), String> {
    crate::presets::save_global_auto_wear(
        db,
        crate::presets::AutoWear {
            enabled: true,
            risk_confirmed: true,
        },
    )
}

#[cfg(target_os = "windows")]
#[test]
fn preset_wear_reaches_current_and_other_character_and_keeps_empty_slots() -> Result<(), String> {
    const UID: &str = "123450711";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &format!("connected:{UID}"),
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[
                    wear_character("1001", "Traveler", "Anemo"),
                    wear_character("1002", "Amber", "Pyro"),
                ],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            save_wear_preset(
                db,
                UID,
                "转移配装",
                vec![
                    wear_binding(crate::presets::Slot::Flower, "7001", "fp-7001"),
                    wear_binding(crate::presets::Slot::Plume, "7005", "fp-7005"),
                ],
            )?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert!(app.has("profile-character-detail-preset-0-wear"));
    assert!(!app.has("profile-character-detail-preset-0-wear-disabled"));

    app.press("profile-character-detail-preset-0-wear");
    assert!(app.has("profile-character-detail-preset-0-wear-picker"));
    app.press("profile-character-detail-preset-0-wear-confirm");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：完成"
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-flower")
            .contains("已装备")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-plume")
            .contains("已装备")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-sands")
            .contains("空位：保留原装备")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-affected")
            .contains("安柏")
    );
    assert!(
        app.text("profile-character-detail-refreshed-flower")
            .contains("已装备")
    );

    app.press("profile-character-detail-preset-0-wear");
    app.press("profile-character-detail-preset-0-wear-target-1");
    app.press("profile-character-detail-preset-0-wear-confirm");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：完成"
    );

    let mut reopened = app.reopen(1200.0, 1100.0)?;
    reopened.press("nav-profile");
    reopened.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        reopened.text("profile-character-detail-preset-0-result"),
        "上次穿戴：完成"
    );
    assert!(
        reopened
            .text("profile-character-detail-preset-0-result-slot-flower")
            .contains("已装备")
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn preset_wear_reports_every_slot_and_persists_partial_and_failed_outcomes() -> Result<(), String> {
    const UID: &str = "123450712";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &format!("connected:{UID}"),
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[
                    wear_character("1001", "Traveler", "Anemo"),
                    wear_character("1002", "Amber", "Pyro"),
                ],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            save_wear_preset(
                db,
                UID,
                "按件混合",
                vec![
                    wear_binding(crate::presets::Slot::Flower, "7001", "fp-7001"),
                    wear_binding(crate::presets::Slot::Plume, "7005", "fp-7005"),
                    wear_binding(crate::presets::Slot::Sands, "7002", "fp-7002"),
                    wear_binding(crate::presets::Slot::Goblet, "7003", "fp-7003"),
                    wear_binding(crate::presets::Slot::Circlet, "7004", "fp-7004"),
                ],
            )?;
            save_wear_preset(
                db,
                UID,
                "全部失败",
                vec![
                    wear_binding(crate::presets::Slot::Sands, "7002", "fp-7002"),
                    wear_binding(crate::presets::Slot::Goblet, "7003", "fp-7003"),
                    wear_binding(crate::presets::Slot::Circlet, "7004", "fp-7004"),
                ],
            )?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    app.press("profile-character-detail-preset-0-wear");
    app.press("profile-character-detail-preset-0-wear-confirm");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：部分装备"
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-flower")
            .contains("已装备")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-plume")
            .contains("已装备")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-sands")
            .contains("缺失")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-goblet")
            .contains("指纹不符")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-slot-circlet")
            .contains("游戏拒绝写入该实例")
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-affected")
            .contains("安柏")
    );

    app.press("profile-character-detail-preset-1-wear");
    app.press("profile-character-detail-preset-1-wear-confirm");
    assert_eq!(
        app.text("profile-character-detail-preset-1-result"),
        "上次穿戴：失败"
    );

    let mut reopened = app.reopen(1200.0, 1100.0)?;
    reopened.press("nav-profile");
    reopened.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        reopened.text("profile-character-detail-preset-0-result"),
        "上次穿戴：部分装备"
    );
    assert_eq!(
        reopened.text("profile-character-detail-preset-1-result"),
        "上次穿戴：失败"
    );
    assert!(
        reopened
            .text("profile-character-detail-preset-0-result-slot-goblet")
            .contains("指纹不符")
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one fixture proves version mismatch, UID mismatch, missing UID, and invalid target gating"
)]
fn preset_wear_entry_disables_with_uid_proxy_and_target_reasons() -> Result<(), String> {
    const UID: &str = "123450713";

    let prepare = |db: &LocalDb| {
        seed_injection_enabled(db)?;
        crate::roster::save_captured(
            db,
            UID,
            &[
                wear_character("1001", "Traveler", "Anemo"),
                crate::roster::Character {
                    guid: None,
                    config_id: None,
                    key: "Traveler".into(),
                    element: Some("Geo".into()),
                    level: 80,
                    ascension: 5,
                    constellation: 4,
                    talent: crate::roster::Talent {
                        auto: 6,
                        skill: 7,
                        burst: 8,
                    },
                },
            ],
            1_760_000_000_000,
            1_760_000_000_100,
        )?;
        save_wear_preset(
            db,
            UID,
            "禁用检查",
            vec![wear_binding(
                crate::presets::Slot::Flower,
                "7001",
                "fp-7001",
            )],
        )?;
        db.select_uid(UID, false)?;
        Ok(())
    };

    let mut mismatched = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "version-mismatch",
        prepare,
    )?;
    mismatched.press("nav-profile");
    mismatched.press("roster-character-open-Traveler-Anemo");
    assert!(!mismatched.has("profile-character-detail-preset-0-wear"));
    assert!(
        mismatched
            .text("profile-character-detail-preset-0-wear-disabled")
            .contains("只读模式")
    );

    let mut different_uid = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected:999999999",
        prepare,
    )?;
    different_uid.press("nav-profile");
    different_uid.press("roster-character-open-Traveler-Anemo");
    assert!(!different_uid.has("profile-character-detail-preset-0-wear"));
    assert!(
        different_uid
            .text("profile-character-detail-preset-0-wear-disabled")
            .contains("不一致")
    );

    let mut no_uid = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        prepare,
    )?;
    no_uid.press("nav-profile");
    no_uid.press("roster-character-open-Traveler-Anemo");
    assert!(!no_uid.has("profile-character-detail-preset-0-wear"));
    assert!(
        no_uid
            .text("profile-character-detail-preset-0-wear-disabled")
            .contains("未上报")
    );

    let mut invalid_target = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        &format!("connected:{UID}"),
        prepare,
    )?;
    invalid_target.press("nav-profile");
    invalid_target.press("roster-character-open-Traveler-Anemo");
    invalid_target.press("profile-character-detail-preset-0-wear");
    invalid_target.press("profile-character-detail-preset-0-wear-target-1");
    assert!(
        invalid_target
            .text("profile-character-detail-preset-0-wear-target-invalid")
            .contains("游戏角色不属于当前 UID")
    );
    assert!(!invalid_target.has("profile-character-detail-preset-0-wear-confirm"));
    invalid_target.press("profile-character-detail-preset-0-wear-cancel");
    assert!(!invalid_target.has("profile-character-detail-preset-0-wear-picker"));
    Ok(())
}

#[cfg(target_os = "windows")]
fn seed_auto_wear_fixture(db: &LocalDb, uid: &str) -> Result<(), String> {
    seed_injection_enabled(db)?;
    crate::roster::save_captured(
        db,
        uid,
        &[
            wear_character("1001", "Traveler", "Anemo"),
            wear_character("1002", "Amber", "Pyro"),
            wear_character("1003", "Kaeya", "Cryo"),
            wear_character("1004", "Lisa", "Electro"),
            wear_character("1005", "Barbara", "Hydro"),
        ],
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    save_wear_preset(
        db,
        uid,
        "自动配装",
        vec![
            wear_binding(crate::presets::Slot::Flower, "7001", "fp-7001"),
            wear_binding(crate::presets::Slot::Plume, "7005", "fp-7005"),
        ],
    )?;
    db.select_uid(uid, false)?;
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_first_enable_risk_confirmation_and_offline_switch_gating() -> Result<(), String> {
    const UID: &str = "123450811";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "disconnected",
        |db| seed_auto_wear_fixture(db, UID),
    )?;

    // Global switch defaults off and cannot be enabled while offline.
    assert!(app.text("home-preset-auto-wear-state").contains("已关闭"));
    app.press("home-preset-auto-wear");
    assert!(!app.has("home-auto-wear-confirm-dialog"));
    assert!(app.text("home-preset-auto-wear-state").contains("已关闭"));

    // First online enable opens an independent risk confirmation dialog.
    app.set_proxy_status("connected");
    app.press("home-preset-auto-wear");
    assert!(app.has("home-auto-wear-confirm-dialog"));
    let body = app.text("home-auto-wear-confirm-body");
    assert!(body.contains("写入游戏内装备状态"));
    assert!(body.contains("移动其他角色正在使用的圣遗物"));
    assert!(body.contains("部分成功"));
    assert!(body.contains("启动器与游戏同时运行"));

    // Declining keeps the switch off and does not persist confirmation.
    app.press("home-auto-wear-confirm-cancel");
    assert!(!app.has("home-auto-wear-confirm-dialog"));
    assert_eq!(app.text("home-preset-auto-wear-state"), "已关闭");

    // Re-trying shows the dialog again; accepting persists across restarts.
    app.press("home-preset-auto-wear");
    assert!(app.has("home-auto-wear-confirm-dialog"));
    app.press("home-auto-wear-confirm-accept");
    assert!(!app.has("home-auto-wear-confirm-dialog"));
    assert_eq!(app.text("home-preset-auto-wear-state"), "已开启");

    // Closing and re-enabling does not repeat the risk confirmation.
    app.press("home-preset-auto-wear");
    assert_eq!(app.text("home-preset-auto-wear-state"), "已关闭");
    app.press("home-preset-auto-wear");
    assert!(!app.has("home-auto-wear-confirm-dialog"));
    assert_eq!(app.text("home-preset-auto-wear-state"), "已开启");

    // Turn on per-preset switch while online, then go offline: both switches can turn off but not on.
    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    app.press("profile-character-detail-preset-0-auto-toggle");
    assert_eq!(
        app.text("profile-character-detail-preset-0-automation"),
        "自动穿戴：已开启"
    );

    app.set_proxy_status("disconnected");
    app.press("profile-character-detail-preset-0-auto-toggle");
    assert!(
        app.text("profile-character-detail-preset-0-automation")
            .contains("未开启")
    );
    app.press("profile-character-detail-preset-0-auto-toggle");
    assert!(
        app.text("profile-character-detail-preset-0-automation")
            .contains("未开启")
    );

    app.press("nav-home");
    assert!(app.text("home-preset-auto-wear-state").contains("已开启"));
    app.press("home-preset-auto-wear");
    assert!(app.text("home-preset-auto-wear-state").contains("已关闭"));
    app.press("home-preset-auto-wear");
    assert!(app.text("home-preset-auto-wear-state").contains("已关闭"));

    // Confirmation state stays persisted across reopen.
    let mut reopened = app.reopen(1200.0, 1100.0)?;
    reopened.set_proxy_status("connected");
    reopened.press("home-preset-auto-wear");
    assert!(!reopened.has("home-auto-wear-confirm-dialog"));
    assert_eq!(reopened.text("home-preset-auto-wear-state"), "已开启");
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_four_switch_combinations_only_run_when_both_enabled() -> Result<(), String> {
    const UID: &str = "123450812";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| seed_auto_wear_fixture(db, UID),
    )?;

    // 1) global off + preset off -> does not run.
    app.push_proxy_events(&[
        AgentEvent::UidReadable { uid: 123_450_812 },
        AgentEvent::SceneChanged { scene_id: 1001 },
    ]);
    assert_eq!(app.wear_commands(), Vec::new());

    // 2) global off + preset on -> does not run, preserves preset toggle.
    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    app.press("profile-character-detail-preset-0-auto-toggle");
    assert!(
        app.text("profile-character-detail-preset-0-automation")
            .contains("已开启")
    );
    app.push_proxy_events(&[AgentEvent::SceneChanged { scene_id: 1002 }]);
    assert_eq!(app.wear_commands(), Vec::new());

    // 3) global on + preset off -> does not run.
    app.press("profile-character-detail-preset-0-auto-toggle");
    app.press("nav-home");
    app.press("home-preset-auto-wear");
    app.press("home-auto-wear-confirm-accept");
    app.push_proxy_events(&[AgentEvent::SceneChanged { scene_id: 1003 }]);
    assert_eq!(app.wear_commands(), Vec::new());

    // 4) global on + preset on -> runs on next trigger and shows on home & preset card.
    app.press("nav-profile");
    app.press("profile-character-detail-preset-0-auto-toggle");
    app.push_proxy_events(&[AgentEvent::SceneChanged { scene_id: 1004 }]);
    assert_eq!(app.wear_commands().len(), 1);
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：完成"
    );
    app.press("nav-home");
    let home_result = app.text("home-preset-auto-result-value");
    assert!(home_result.contains(UID));
    assert!(home_result.contains("自动配装"));
    assert!(home_result.contains("完成"));
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_scene_and_team_conditions_ui_and_matching() -> Result<(), String> {
    const UID: &str = "123450813";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_auto_wear_fixture(db, UID)?;
            crate::presets::save_global_auto_wear(
                db,
                crate::presets::AutoWear {
                    enabled: true,
                    risk_confirmed: true,
                },
            )
        },
    )?;

    app.push_proxy_events(&[
        AgentEvent::UidReadable { uid: 123_450_813 },
        AgentEvent::SceneChanged { scene_id: 2001 },
    ]);
    assert_eq!(app.wear_commands(), Vec::new());

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    app.press("profile-character-detail-preset-0-auto-toggle");
    app.press("profile-character-detail-preset-0-auto-config");

    // Current scene add + dedup, manual add + dedup + remove.
    app.press("profile-character-detail-preset-0-scene-add-current");
    app.press("profile-character-detail-preset-0-scene-add-current");
    assert_eq!(
        app.text("profile-character-detail-preset-0-auto-scenes"),
        "场景条件：2001"
    );
    app.type_text("profile-character-detail-preset-0-scene-input", "3002");
    app.press("profile-character-detail-preset-0-scene-add");
    app.type_text("profile-character-detail-preset-0-scene-input", "3002");
    app.press("profile-character-detail-preset-0-scene-add");
    assert_eq!(
        app.text("profile-character-detail-preset-0-auto-scenes"),
        "场景条件：2001、3002"
    );
    app.press("profile-character-detail-preset-0-scene-remove-2001");
    assert_eq!(
        app.text("profile-character-detail-preset-0-auto-scenes"),
        "场景条件：3002"
    );

    // Team condition: up to 3 teammates, order-independent set matching.
    app.press("profile-character-detail-preset-0-team-member-0"); // Amber (1002)
    app.press("profile-character-detail-preset-0-team-member-1"); // Kaeya (1003)
    app.press("profile-character-detail-preset-0-team-member-2"); // Lisa (1004)
    app.press("profile-character-detail-preset-0-team-member-3"); // 4th rejected
    assert!(
        app.text("profile-preset-error")
            .contains("最多选择 3 名队友")
    );
    app.press("profile-character-detail-preset-0-team-member-2"); // deselect Lisa -> {1001, 1002, 1003}
    let team_label = app.text("profile-character-detail-preset-0-auto-team");
    assert!(team_label.contains("安柏") && team_label.contains("凯亚"));

    // Scene matches but team differs -> no wear.
    app.push_proxy_events(&[
        AgentEvent::SceneChanged { scene_id: 3002 },
        AgentEvent::TeamChanged {
            members: vec![1001, 1002],
        },
    ]);
    assert_eq!(app.wear_commands(), Vec::new());

    // Team matches in different order but scene differs -> no wear.
    app.push_proxy_events(&[
        AgentEvent::SceneChanged { scene_id: 9999 },
        AgentEvent::TeamChanged {
            members: vec![1003, 1001, 1002],
        },
    ]);
    assert_eq!(app.wear_commands(), Vec::new());

    // Both scene and order-independent team match -> wears once.
    app.push_proxy_events(&[AgentEvent::SceneChanged { scene_id: 3002 }]);
    assert_eq!(app.wear_commands().len(), 1);
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_triggers_on_uid_coalesces_changes_and_deduplicates_signatures() -> Result<(), String> {
    const UID: &str = "123450814";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[
                    wear_character("1001", "Traveler", "Anemo"),
                    wear_character("1002", "Amber", "Pyro"),
                ],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let preset_id = crate::presets::save_preset(
                db,
                &crate::presets::PresetDraft {
                    uid: UID.into(),
                    character_guid: "1001".into(),
                    config_id: "10000005".into(),
                    character_name: "空".into(),
                    name: "部分结果配装".into(),
                    slots: vec![
                        wear_binding(crate::presets::Slot::Flower, "7001", "fp-7001"),
                        wear_binding(crate::presets::Slot::Sands, "7002", "fp-7002"),
                    ],
                },
            )?;
            crate::presets::save_automation(
                db,
                UID,
                preset_id,
                &crate::presets::Automation {
                    enabled: true,
                    scene_ids: Vec::new(),
                    team_members: Vec::new(),
                },
            )?;
            crate::presets::save_global_auto_wear(
                db,
                crate::presets::AutoWear {
                    enabled: true,
                    risk_confirmed: true,
                },
            )?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    // First readable UID evaluates once.
    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_814 }]);
    assert_eq!(app.wear_commands().len(), 1);
    assert!(
        app.text("home-preset-auto-result-value")
            .contains("部分装备")
    );

    // Duplicate UID event does not re-execute.
    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_814 }]);
    assert_eq!(app.wear_commands().len(), 1);

    // Consecutive scene/team events coalesce into a single evaluation.
    app.push_proxy_events(&[
        AgentEvent::SceneChanged { scene_id: 2001 },
        AgentEvent::SceneChanged { scene_id: 2002 },
        AgentEvent::TeamChanged {
            members: vec![1002, 1001],
        },
    ]);
    assert_eq!(app.wear_commands().len(), 2);

    // Same team set in another order and bounce back to the same scene do not re-execute.
    app.push_proxy_events(&[AgentEvent::TeamChanged {
        members: vec![1001, 1002],
    }]);
    app.push_proxy_events(&[
        AgentEvent::SceneChanged { scene_id: 3001 },
        AgentEvent::SceneChanged { scene_id: 2002 },
    ]);
    assert_eq!(app.wear_commands().len(), 2);

    // Both home and preset card keep the automatic result after reopening.
    let mut reopened = app.reopen(1200.0, 1100.0)?;
    assert!(
        reopened
            .text("home-preset-auto-result-value")
            .contains("部分装备")
    );
    reopened.press("nav-profile");
    reopened.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        reopened.text("profile-character-detail-preset-0-result"),
        "上次穿戴：部分装备"
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_uses_actual_login_uid_ignores_browsed_uid_and_stops_on_exit() -> Result<(), String> {
    const ACTUAL_UID: &str = "123450815";
    const BROWSED_UID: &str = "123450816";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            // ACTUAL_UID intentionally has no achievements or roster synced to prove
            // automatic wear does not wait for profile or achievement synchronization.
            let actual_preset = crate::presets::save_preset(
                db,
                &crate::presets::PresetDraft {
                    uid: ACTUAL_UID.into(),
                    character_guid: "1001".into(),
                    config_id: "10000005".into(),
                    character_name: "空".into(),
                    name: "实际账号配装".into(),
                    slots: vec![wear_binding(
                        crate::presets::Slot::Flower,
                        "7001",
                        "fp-7001",
                    )],
                },
            )?;
            crate::presets::save_automation(
                db,
                ACTUAL_UID,
                actual_preset,
                &crate::presets::Automation {
                    enabled: true,
                    scene_ids: Vec::new(),
                    team_members: Vec::new(),
                },
            )?;
            crate::roster::save_captured(
                db,
                BROWSED_UID,
                &[wear_character("2001", "Amber", "Pyro")],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let browsed_preset = crate::presets::save_preset(
                db,
                &crate::presets::PresetDraft {
                    uid: BROWSED_UID.into(),
                    character_guid: "2001".into(),
                    config_id: "10000021".into(),
                    character_name: "安柏".into(),
                    name: "浏览账号配装".into(),
                    slots: vec![wear_binding(crate::presets::Slot::Plume, "7005", "fp-7005")],
                },
            )?;
            crate::presets::save_automation(
                db,
                BROWSED_UID,
                browsed_preset,
                &crate::presets::Automation {
                    enabled: true,
                    scene_ids: Vec::new(),
                    team_members: Vec::new(),
                },
            )?;
            crate::presets::save_global_auto_wear(
                db,
                crate::presets::AutoWear {
                    enabled: true,
                    risk_confirmed: true,
                },
            )?;
            db.select_uid(BROWSED_UID, false)?;
            Ok(())
        },
    )?;

    // User is actively browsing BROWSED_UID while ACTUAL_UID logs in.
    app.press("nav-profile");
    assert_eq!(
        app.text("profile-active-uid"),
        format!("当前游戏 UID：{BROWSED_UID}")
    );
    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_815 }]);
    let commands = app.wear_commands();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].character_guid, 1001);

    app.press("nav-home");
    let home_result = app.text("home-preset-auto-result-value");
    assert!(home_result.contains(ACTUAL_UID));
    assert!(home_result.contains("实际账号配装"));
    assert!(!home_result.contains("浏览账号配装"));

    // Exiting the launcher disconnects the proxy pipe and stops further execution.
    let control = app.proxy_control();
    assert!(!control.is_disconnected());
    app.quit();
    assert!(control.is_disconnected());
    app.push_proxy_events(&[
        AgentEvent::SceneChanged { scene_id: 9001 },
        AgentEvent::TeamChanged {
            members: vec![1001, 1002],
        },
    ]);
    assert_eq!(control.wear_commands().len(), 1);
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_shared_instance_conflict_abandons_group_and_persists() -> Result<(), String> {
    const UID: &str = "123450817";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[
                    wear_character("1001", "Traveler", "Anemo"),
                    wear_character("1002", "Amber", "Pyro"),
                ],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let first = save_wear_preset_for(
                db,
                UID,
                "1001",
                "10000005",
                "Traveler",
                "共享甲",
                vec![
                    wear_binding(crate::presets::Slot::Flower, "7001", "fp-7001"),
                    wear_binding(crate::presets::Slot::Plume, "7005", "fp-7005"),
                ],
            )?;
            let second = save_wear_preset_for(
                db,
                UID,
                "1002",
                "10000021",
                "Amber",
                "共享乙",
                vec![wear_binding(
                    crate::presets::Slot::Flower,
                    "7001",
                    "fp-7001",
                )],
            )?;
            enable_auto_wear_for_preset(db, UID, first)?;
            enable_auto_wear_for_preset(db, UID, second)?;
            enable_global_auto_wear(db)?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_817 }]);
    assert_eq!(app.wear_commands(), Vec::new());

    let home_result = app.text("home-preset-auto-result-value");
    assert!(home_result.contains("整组放弃"));
    assert!(home_result.contains("共享甲"));
    assert!(home_result.contains("共享乙"));
    assert!(home_result.contains("共享 1 件圣遗物"));

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：冲突放弃"
    );
    let first_conflict = app.text("profile-character-detail-preset-0-result-conflicts");
    assert!(first_conflict.contains("共享乙"));
    assert!(first_conflict.contains("共享 1 件圣遗物"));
    assert_eq!(
        app.text("profile-character-detail-preset-0-result-slot-flower"),
        "生之花：冲突：整组放弃，未写入游戏"
    );

    app.press("profile-character-detail-back");
    app.press("roster-character-open-Amber-Pyro");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：冲突放弃"
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-conflicts")
            .contains("共享甲")
    );

    let mut reopened = app.reopen(1200.0, 1100.0)?;
    let reopened_home = reopened.text("home-preset-auto-result-value");
    assert!(reopened_home.contains("整组放弃"));
    assert!(reopened_home.contains("共享 1 件圣遗物"));
    reopened.press("nav-profile");
    reopened.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        reopened.text("profile-character-detail-preset-0-result"),
        "上次穿戴：冲突放弃"
    );
    assert!(
        reopened
            .text("profile-character-detail-preset-0-result-conflicts")
            .contains("共享乙")
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_same_character_conflict_abandons_group_with_reason() -> Result<(), String> {
    const UID: &str = "123450818";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[wear_character("1001", "Traveler", "Anemo")],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let first = save_wear_preset_for(
                db,
                UID,
                "1001",
                "10000005",
                "Traveler",
                "同角色甲",
                vec![wear_binding(
                    crate::presets::Slot::Flower,
                    "7001",
                    "fp-7001",
                )],
            )?;
            let second = save_wear_preset_for(
                db,
                UID,
                "1001",
                "10000005",
                "Traveler",
                "同角色乙",
                vec![wear_binding(crate::presets::Slot::Plume, "7005", "fp-7005")],
            )?;
            enable_auto_wear_for_preset(db, UID, first)?;
            enable_auto_wear_for_preset(db, UID, second)?;
            enable_global_auto_wear(db)?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_818 }]);
    assert_eq!(app.wear_commands(), Vec::new());

    let home_result = app.text("home-preset-auto-result-value");
    assert!(home_result.contains("整组放弃"));
    assert!(home_result.contains("同一角色命中"));
    assert!(home_result.contains("同角色甲"));
    assert!(home_result.contains("同角色乙"));

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：冲突放弃"
    );
    let first_conflict = app.text("profile-character-detail-preset-0-result-conflicts");
    assert!(first_conflict.contains("同角色乙"));
    assert!(first_conflict.contains("同一角色命中"));
    assert!(
        app.text("profile-character-detail-preset-1-result-conflicts")
            .contains("同角色甲")
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_non_conflicting_presets_apply_independently_without_rollback() -> Result<(), String> {
    const UID: &str = "123450819";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[
                    wear_character("1001", "Traveler", "Anemo"),
                    wear_character("1002", "Amber", "Pyro"),
                ],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let success = save_wear_preset_for(
                db,
                UID,
                "1001",
                "10000005",
                "Traveler",
                "独立成功",
                vec![wear_binding(
                    crate::presets::Slot::Flower,
                    "7001",
                    "fp-7001",
                )],
            )?;
            let failure = save_wear_preset_for(
                db,
                UID,
                "1002",
                "10000021",
                "Amber",
                "独立失败",
                vec![wear_binding(
                    crate::presets::Slot::Circlet,
                    "7004",
                    "fp-7004",
                )],
            )?;
            enable_auto_wear_for_preset(db, UID, success)?;
            enable_auto_wear_for_preset(db, UID, failure)?;
            enable_global_auto_wear(db)?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_819 }]);
    let commands = app.wear_commands();
    assert_eq!(commands.len(), 2);
    assert_eq!(commands[0].character_guid, 1001);
    assert_eq!(commands[1].character_guid, 1002);

    let home_result = app.text("home-preset-auto-result-value");
    assert!(!home_result.contains("整组放弃"));
    assert!(home_result.contains("独立成功"));
    assert!(home_result.contains("完成"));
    assert!(home_result.contains("独立失败"));
    assert!(home_result.contains("失败"));

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：完成"
    );
    app.press("profile-character-detail-back");
    app.press("roster-character-open-Amber-Pyro");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：失败"
    );

    let mut reopened = app.reopen(1200.0, 1100.0)?;
    let reopened_home = reopened.text("home-preset-auto-result-value");
    assert!(reopened_home.contains("独立成功"));
    assert!(reopened_home.contains("完成"));
    assert!(reopened_home.contains("独立失败"));
    assert!(reopened_home.contains("失败"));
    reopened.press("nav-profile");
    reopened.press("roster-character-open-Amber-Pyro");
    assert_eq!(
        reopened.text("profile-character-detail-preset-0-result"),
        "上次穿戴：失败"
    );
    Ok(())
}

#[cfg(target_os = "windows")]
#[test]
fn auto_wear_missing_shared_instance_still_conflicts() -> Result<(), String> {
    const UID: &str = "123450820";

    let mut app = LayoutHarness::open_prepared_proxy(
        1200.0,
        1100.0,
        Vec::new(),
        Some(PathBuf::from(r"D:\Genshin")),
        "connected",
        |db| {
            seed_injection_enabled(db)?;
            crate::roster::save_captured(
                db,
                UID,
                &[
                    wear_character("1001", "Traveler", "Anemo"),
                    wear_character("1002", "Amber", "Pyro"),
                ],
                1_760_000_000_000,
                1_760_000_000_100,
            )?;
            let first = save_wear_preset_for(
                db,
                UID,
                "1001",
                "10000005",
                "Traveler",
                "缺失甲",
                vec![wear_binding(
                    crate::presets::Slot::Flower,
                    "7999",
                    "fp-7999",
                )],
            )?;
            let second = save_wear_preset_for(
                db,
                UID,
                "1002",
                "10000021",
                "Amber",
                "缺失乙",
                vec![wear_binding(crate::presets::Slot::Plume, "7999", "fp-7999")],
            )?;
            enable_auto_wear_for_preset(db, UID, first)?;
            enable_auto_wear_for_preset(db, UID, second)?;
            enable_global_auto_wear(db)?;
            db.select_uid(UID, false)?;
            Ok(())
        },
    )?;

    app.push_proxy_events(&[AgentEvent::UidReadable { uid: 123_450_820 }]);
    assert_eq!(app.wear_commands(), Vec::new());

    let home_result = app.text("home-preset-auto-result-value");
    assert!(home_result.contains("整组放弃"));
    assert!(home_result.contains("共享 1 件圣遗物"));

    app.press("nav-profile");
    app.press("roster-character-open-Traveler-Anemo");
    assert_eq!(
        app.text("profile-character-detail-preset-0-result"),
        "上次穿戴：冲突放弃"
    );
    assert!(
        app.text("profile-character-detail-preset-0-result-conflicts")
            .contains("共享 1 件圣遗物")
    );
    Ok(())
}
