#![expect(
    clippy::expect_used,
    clippy::too_many_lines,
    reason = "preset fixtures and multi-step conversion scenarios fail fast with their context"
)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::inventory::{ArtifactSnapshotEntry, archive::Artifact as GoodArtifact};

fn good_artifact_entry(instance_guid: &str) -> ArtifactSnapshotEntry {
    ArtifactSnapshotEntry::new(
        instance_guid,
        GoodArtifact {
            set_key: "GladiatorsFinale".into(),
            slot_key: "flower".into(),
            rarity: 5,
            main_stat_key: "hp".into(),
            level: 20,
            substats: Vec::new(),
            unactivated_substats: Vec::new(),
            location: None,
            lock: None,
            extra: BTreeMap::new(),
        },
    )
}

use super::{
    AutoWear, Automation, PresetDraft, PresetSlotBinding, Slot, SlotResult, SlotStatus,
    WearOutcome, WearResult, auto_wear, clear_uid, delete_preset, finish_wear,
    list_character_presets, list_presets, read_preset, replace_slots, resolve_wear, save_auto_wear,
    save_automation, save_preset, save_result, update_preset,
};
use genshin_go_core::game_proxy::{
    AGENT_PROTOCOL_VERSION, GameProxyAccess, GameProxyPort, GameProxyStatus, ProxyConnection,
    WearCommand, WearReport, WearSlotReport, WearSlotStatus,
    protocol::{Artifact, ArtifactSlot},
};
use genshin_go_core::local_db::{LocalDb, TempDb};

const UID_A: &str = "123450111";
const UID_B: &str = "123450222";
const GUID_A: &str = "character-a";
const GUID_B: &str = "character-b";

fn binding(slot: Slot, guid: &str) -> PresetSlotBinding {
    PresetSlotBinding {
        slot,
        instance_guid: guid.into(),
        fingerprint: guid.into(),
        set_key: "GladiatorsFinale".into(),
        rarity: 5,
        level: 20,
        main_stat_key: "atk_".into(),
    }
}

fn resolved_binding(slot: Slot, guid: &str, fingerprint: &str) -> PresetSlotBinding {
    PresetSlotBinding {
        slot,
        instance_guid: guid.into(),
        fingerprint: fingerprint.into(),
        set_key: "GladiatorsFinale".into(),
        rarity: 5,
        level: 20,
        main_stat_key: "atk_".into(),
    }
}

fn draft(uid: &str, character_guid: &str, name: &str) -> PresetDraft {
    PresetDraft {
        uid: uid.into(),
        character_guid: character_guid.into(),
        config_id: "10000005".into(),
        character_name: "空".into(),
        name: name.into(),
        slots: vec![
            binding(Slot::Flower, &format!("{name}-flower")),
            binding(Slot::Plume, &format!("{name}-plume")),
        ],
    }
}

#[test]
fn wear_resolution_reports_missing_mismatch_and_transfer_owner() {
    let artifacts = [
        (7001, ArtifactSlot::Flower, "fp-7001", Some(1002)),
        (7005, ArtifactSlot::Plume, "fp-7005", None),
        (7003, ArtifactSlot::Goblet, "fp-7003-changed", None),
    ]
    .into_iter()
    .map(|(guid, slot, fingerprint, equipped_by)| Artifact {
        guid,
        config_id: 2000,
        set_id: 150,
        slot,
        level: 20,
        rarity: 5,
        main_stat: "hp".into(),
        sub_stats: Vec::new(),
        equipped_by,
        locked: false,
        fingerprint: fingerprint.into(),
    })
    .collect::<Vec<_>>();
    let slots = vec![
        resolved_binding(Slot::Flower, "7001", "fp-7001"),
        resolved_binding(Slot::Plume, "7005", "fp-7005"),
        resolved_binding(Slot::Sands, "7002", "fp-7002"),
        resolved_binding(Slot::Goblet, "7003", "fp-7003"),
    ];
    let resolution = resolve_wear(1001, &slots, &artifacts);
    assert_eq!(resolution.affected_guids, [1002]);
    let preview = resolution.preview_slots();
    assert_eq!(preview.len(), 5);
    assert!(
        preview
            .iter()
            .any(|slot| slot.slot == Slot::Flower && slot.ready)
    );
    assert!(
        preview
            .iter()
            .any(|slot| slot.slot == Slot::Plume && slot.ready)
    );
    assert!(
        preview
            .iter()
            .any(|slot| slot.slot == Slot::Sands && !slot.ready)
    );
    assert!(
        preview
            .iter()
            .any(|slot| slot.slot == Slot::Goblet && !slot.ready)
    );
    assert!(
        preview
            .iter()
            .any(|slot| slot.slot == Slot::Circlet && !slot.ready)
    );
    let Some(command) = resolution.command() else {
        panic!("expected resolved commands");
    };
    assert_eq!(command.character_guid, 1001);
    assert_eq!(command.slots.len(), 2);

    let (outcome, results) = finish_wear(
        &resolution,
        &Ok(WearReport {
            slots: vec![
                WearSlotReport {
                    slot: ArtifactSlot::Flower,
                    status: WearSlotStatus::Equipped,
                    detail: String::new(),
                },
                WearSlotReport {
                    slot: ArtifactSlot::Plume,
                    status: WearSlotStatus::Equipped,
                    detail: String::new(),
                },
            ],
        }),
    );
    assert_eq!(outcome, WearOutcome::Partial);
    let status = |slot: Slot| {
        results
            .iter()
            .find(|result| result.slot == slot)
            .map(|result| result.status)
    };
    assert_eq!(status(Slot::Flower), Some(SlotStatus::Equipped));
    assert_eq!(status(Slot::Plume), Some(SlotStatus::Equipped));
    assert_eq!(status(Slot::Sands), Some(SlotStatus::Missing));
    assert_eq!(status(Slot::Goblet), Some(SlotStatus::FingerprintMismatch));
    assert_eq!(status(Slot::Circlet), Some(SlotStatus::Preserved));
}

#[test]
fn presets_round_trip_and_stay_visible_after_reopening() -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::with_uids("genshin-go-presets", &[UID_A, UID_B])?;
    let preset_id = save_preset(&temp, &draft(UID_A, GUID_A, "通用配装"))?;
    save_automation(
        &temp,
        UID_A,
        preset_id,
        &Automation {
            enabled: true,
            scene_ids: vec!["1001".into(), "1002".into()],
            team_members: vec!["character-b".into()],
        },
    )?;
    save_result(
        &temp,
        UID_A,
        preset_id,
        &WearResult {
            outcome: WearOutcome::Partial,
            slots: vec![SlotResult {
                slot: Slot::Flower,
                status: SlotStatus::Missing,
                detail: String::new(),
            }],
            affected_characters: vec!["Amber".into()],
            conflicts: Vec::new(),
            recorded_at: 42,
        },
    )?;
    save_auto_wear(
        &temp,
        UID_A,
        AutoWear {
            enabled: true,
            risk_confirmed: true,
        },
    )?;

    let reopened = LocalDb::open(temp.app_data().clone())?;
    let presets = list_character_presets(&reopened, UID_A, GUID_A)?;
    assert_eq!(presets.len(), 1);
    let preset = &presets[0];
    assert_eq!(preset.name, "通用配装");
    assert_eq!(preset.config_id, "10000005");
    assert_eq!(preset.character_name, "空");
    assert_eq!(preset.slots.len(), 2);
    assert_eq!(
        preset
            .slot(Slot::Flower)
            .map(|slot| slot.instance_guid.as_str()),
        Some("通用配装-flower")
    );
    assert_eq!(
        preset
            .slot(Slot::Flower)
            .map(PresetSlotBinding::expected_fingerprint),
        Some("通用配装-flower")
    );
    assert!(preset.slot(Slot::Sands).is_none());
    assert!(preset.automation.enabled);
    assert_eq!(preset.automation.scene_ids, ["1001", "1002"]);
    assert_eq!(preset.automation.team_members, ["character-b"]);
    let result = preset.result.as_ref().ok_or("missing wear result")?;
    assert_eq!(result.outcome, WearOutcome::Partial);
    assert_eq!(result.slots[0].status, SlotStatus::Missing);
    assert_eq!(result.affected_characters, ["Amber"]);
    assert_eq!(
        auto_wear(&reopened, UID_A)?,
        AutoWear {
            enabled: true,
            risk_confirmed: true,
        }
    );
    assert_eq!(list_presets(&reopened, UID_B)?, Vec::new());
    Ok(())
}

#[test]
fn presets_are_isolated_by_uid_and_character() -> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::with_uids("genshin-go-presets-isolation", &[UID_A, UID_B])?;
    let first = save_preset(&temp, &draft(UID_A, GUID_A, "A 配装"))?;
    let second = save_preset(&temp, &draft(UID_B, GUID_B, "B 配装"))?;
    assert_eq!(list_character_presets(&temp, UID_A, GUID_A)?.len(), 1);
    assert_eq!(list_character_presets(&temp, UID_A, GUID_B)?.len(), 0);
    assert_eq!(list_character_presets(&temp, UID_B, GUID_A)?.len(), 0);
    assert_eq!(
        list_character_presets(&temp, UID_B, GUID_B)?[0].name,
        "B 配装"
    );
    assert!(read_preset(&temp, UID_A, second)?.is_none());
    assert!(read_preset(&temp, UID_A, first)?.is_some());
    Ok(())
}

#[test]
fn read_preset_uses_primary_key_lookup_and_reads_only_the_target_rows()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::with_uids("genshin-go-presets-read-index", &[UID_A])?;
    let target = save_preset(&temp, &draft(UID_A, GUID_A, "目标预设"))?;
    for index in 0..200 {
        save_preset(
            &temp,
            &draft(UID_A, GUID_A, &format!("批量预设 {index:03}")),
        )?;
    }

    let plan: Vec<String> = temp.read(|tx| {
        tx.query_vec(
            &format!("EXPLAIN QUERY PLAN {}", super::store::READ_PRESET_SQL),
            rusqlite::params![UID_A, target],
            |row| row.get::<_, String>(3),
        )
    })?;
    assert!(
        plan.iter()
            .any(|line| line.contains("SEARCH artifact_presets USING INTEGER PRIMARY KEY")),
        "read_preset must use the artifact_presets primary key, plan: {plan:?}"
    );
    assert!(
        plan.iter()
            .all(|line| !line.contains("SCAN artifact_presets")),
        "read_preset must not scan every preset of the UID, plan: {plan:?}"
    );

    genshin_go_core::test_metrics::reset();
    let loaded = read_preset(&temp, UID_A, target)?.ok_or("missing target preset")?;
    assert_eq!(loaded.name, "目标预设");
    assert_eq!(loaded.slots.len(), 2);
    let metrics = genshin_go_core::test_metrics::snapshot();
    assert_eq!(
        metrics.rows, 3,
        "read_preset must read only the target row plus its two slot rows"
    );
    assert_eq!(metrics.queries, 4);
    assert!(read_preset(&temp, UID_B, target)?.is_none());
    Ok(())
}

#[test]
fn presets_validate_names_slots_and_instance_uniqueness() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = TempDb::with_uids("genshin-go-presets-validation", &[UID_A])?;
    let mut invalid = draft(UID_A, GUID_A, "重复");
    invalid.slots = vec![
        binding(Slot::Flower, "same-instance"),
        binding(Slot::Plume, "same-instance"),
    ];
    let Err(duplicate_instance) = save_preset(&temp, &invalid) else {
        return Err("expected duplicate instance to be rejected".into());
    };
    assert_eq!(
        duplicate_instance,
        "同一件圣遗物不能绑定到同一个预设的两个部位"
    );

    let mut same_slot = draft(UID_A, GUID_A, "同部位");
    same_slot.slots = vec![binding(Slot::Flower, "one"), binding(Slot::Flower, "two")];
    assert!(save_preset(&temp, &same_slot).is_err());

    let mut empty = draft(UID_A, GUID_A, "空预设");
    empty.slots.clear();
    assert!(save_preset(&temp, &empty).is_err());

    let preset_id = save_preset(&temp, &draft(UID_A, GUID_A, "重名"))?;
    assert!(save_preset(&temp, &draft(UID_A, GUID_A, " 重名 ")).is_err());
    assert!(save_preset(&temp, &draft(UID_A, GUID_A, "   ")).is_err());

    replace_slots(
        &temp,
        UID_A,
        preset_id,
        &[binding(Slot::Goblet, "replacement")],
    )?;
    let replaced = read_preset(&temp, UID_A, preset_id)?.ok_or("missing redesigned preset")?;
    assert_eq!(replaced.slots.len(), 1);
    assert_eq!(replaced.slots[0].slot, Slot::Goblet);
    Ok(())
}

#[test]
fn editing_renames_and_replaces_slots_without_touching_other_uids()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::with_uids("genshin-go-presets-edit", &[UID_A, UID_B])?;
    let preset_id = save_preset(&temp, &draft(UID_A, GUID_A, "旧名称"))?;
    save_preset(&temp, &draft(UID_A, GUID_A, "已占用"))?;

    let mut slots = vec![binding(Slot::Goblet, "goblet-one")];
    slots.push(binding(Slot::Circlet, "circlet-one"));
    update_preset(&temp, UID_A, preset_id, " 新名称 ", &slots)?;
    let updated = read_preset(&temp, UID_A, preset_id)?.ok_or("missing edited preset")?;
    assert_eq!(updated.name, "新名称");
    assert_eq!(updated.slots.len(), 2);
    assert_eq!(
        updated
            .slot(Slot::Goblet)
            .map(|binding| binding.instance_guid.as_str()),
        Some("goblet-one")
    );

    assert_eq!(
        update_preset(&temp, UID_A, preset_id, " 已占用 ", &slots),
        Err("同一角色下已存在同名圣遗物预设".into())
    );
    assert_eq!(
        update_preset(&temp, UID_A, preset_id, "  ", &slots),
        Err("请输入圣遗物预设名称".into())
    );
    assert_eq!(
        update_preset(&temp, UID_A, preset_id, "新名称", &[]),
        Err("圣遗物预设至少需要绑定一件圣遗物".into())
    );
    assert_eq!(
        update_preset(
            &temp,
            UID_A,
            preset_id,
            "新名称",
            &[binding(Slot::Flower, "same"), binding(Slot::Plume, "same")],
        ),
        Err("同一件圣遗物不能绑定到同一个预设的两个部位".into())
    );
    assert_eq!(
        update_preset(&temp, UID_B, preset_id, "跨 UID", &slots),
        Err("圣遗物预设不存在".into())
    );
    assert_eq!(
        read_preset(&temp, UID_A, preset_id)?
            .ok_or("missing kept preset")?
            .slots
            .len(),
        2
    );
    Ok(())
}

#[test]
fn deleting_one_uid_history_cascades_its_presets_and_auto_wear()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::with_uids("genshin-go-presets-cascade", &[UID_A, UID_B])?;
    let preset_a = save_preset(&temp, &draft(UID_A, GUID_A, "A 配装"))?;
    let preset_b = save_preset(&temp, &draft(UID_B, GUID_B, "B 配装"))?;
    save_automation(&temp, UID_A, preset_a, &Automation::default())?;
    save_result(
        &temp,
        UID_A,
        preset_a,
        &WearResult {
            outcome: WearOutcome::Complete,
            slots: Vec::new(),
            affected_characters: Vec::new(),
            conflicts: Vec::new(),
            recorded_at: 1,
        },
    )?;
    save_auto_wear(
        &temp,
        UID_A,
        AutoWear {
            enabled: true,
            risk_confirmed: true,
        },
    )?;
    save_auto_wear(
        &temp,
        UID_B,
        AutoWear {
            enabled: false,
            risk_confirmed: true,
        },
    )?;

    temp.delete_uid_history(UID_A)?;
    assert_eq!(list_presets(&temp, UID_A)?, Vec::new());
    assert_eq!(auto_wear(&temp, UID_A)?, AutoWear::default());
    assert_eq!(list_presets(&temp, UID_B)?.len(), 1);
    assert_eq!(list_presets(&temp, UID_B)?[0].id, preset_b);
    assert_eq!(
        auto_wear(&temp, UID_B)?,
        AutoWear {
            enabled: false,
            risk_confirmed: true,
        }
    );
    assert!(read_preset(&temp, UID_A, preset_a)?.is_none());
    Ok(())
}

#[test]
fn explicit_uid_cleanup_removes_presets_without_touching_other_uids()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::with_uids("genshin-go-presets-clear", &[UID_A, UID_B])?;
    save_preset(&temp, &draft(UID_A, GUID_A, "A 配装"))?;
    save_preset(&temp, &draft(UID_B, GUID_B, "B 配装"))?;
    save_auto_wear(
        &temp,
        UID_A,
        AutoWear {
            enabled: true,
            risk_confirmed: true,
        },
    )?;

    clear_uid(&temp, UID_A)?;
    assert_eq!(list_presets(&temp, UID_A)?, Vec::new());
    assert_eq!(auto_wear(&temp, UID_A)?, AutoWear::default());
    assert_eq!(list_presets(&temp, UID_B)?.len(), 1);
    Ok(())
}

#[test]
fn deleting_a_preset_removes_its_bindings_and_automation() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = TempDb::with_uids("genshin-go-presets-delete", &[UID_A])?;
    let preset_id = save_preset(&temp, &draft(UID_A, GUID_A, "A 配装"))?;
    save_automation(
        &temp,
        UID_A,
        preset_id,
        &Automation {
            enabled: true,
            scene_ids: vec!["1".into()],
            team_members: Vec::new(),
        },
    )?;
    delete_preset(&temp, UID_A, preset_id)?;
    let bindings: i64 = temp.read(|tx| {
        tx.query_row(
            "SELECT COUNT(*) FROM artifact_preset_slots WHERE preset_id = ?1",
            [preset_id],
            |row| row.get(0),
        )
    })?;
    let automation: i64 = temp.read(|tx| {
        tx.query_row(
            "SELECT COUNT(*) FROM artifact_preset_automation WHERE preset_id = ?1",
            [preset_id],
            |row| row.get(0),
        )
    })?;
    assert_eq!((bindings, automation), (0, 0));
    Ok(())
}

#[test]
fn global_auto_wear_persists_per_data_dir_and_survives_uid_history_delete()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::with_uids("genshin-go-global-auto-wear", &[UID_A, UID_B])?;
    let initial = super::global_auto_wear(&temp)?;
    assert!(!initial.enabled);
    assert!(!initial.risk_confirmed);
    assert!(initial.last_summary.is_none());

    super::save_global_auto_wear(
        &temp,
        AutoWear {
            enabled: true,
            risk_confirmed: true,
        },
    )?;
    let summary = super::AutoWearSummary {
        uid: UID_A.into(),
        scene_id: Some(1001),
        entries: vec![super::AutoWearEntry {
            preset_id: 1,
            preset_name: "深渊输出".into(),
            character_name: "空".into(),
            outcome: WearOutcome::Partial,
            affected_characters: vec!["安柏".into()],
            conflicts: Vec::new(),
        }],
        recorded_at: 99,
    };
    super::save_global_auto_wear_summary(&temp, Some(&summary))?;

    temp.delete_uid_history(UID_A)?;
    let reopened = LocalDb::open(temp.app_data().clone())?;
    let loaded = super::global_auto_wear(&reopened)?;
    assert!(loaded.enabled);
    assert!(loaded.risk_confirmed);
    assert_eq!(loaded.last_summary, Some(summary));
    Ok(())
}

#[test]
fn scene_and_team_conditions_normalize_deduplicate_and_match_sets()
-> Result<(), Box<dyn std::error::Error>> {
    use super::auto_wear::{
        add_scene_id, matches_conditions, normalize_scene_ids, normalize_team_members,
        remove_scene_id, toggle_team_member,
    };

    let scenes = normalize_scene_ids(&[" 01001 ".into(), "1001".into(), "2002".into()])?;
    assert_eq!(scenes, ["1001", "2002"]);
    assert!(normalize_scene_ids(&["abc".into()]).is_err());
    let scenes = add_scene_id(&scenes, "2002")?;
    assert_eq!(scenes, ["1001", "2002"]);
    let scenes = add_scene_id(&scenes, "3003")?;
    assert_eq!(scenes, ["1001", "2002", "3003"]);
    assert_eq!(remove_scene_id(&scenes, "2002"), ["1001", "3003"]);

    let team = normalize_team_members(
        "1001",
        &[
            "1001".into(),
            "1002".into(),
            "1002".into(),
            "1003".into(),
            "1004".into(),
        ],
    )?;
    assert_eq!(team, ["1002", "1003", "1004"]);
    assert!(toggle_team_member("1001", &team, "1005").is_err());
    let reduced = toggle_team_member("1001", &team, "1003")?;
    assert_eq!(reduced, ["1002", "1004"]);

    let make_preset = |scene_ids: &[&str], team_members: &[&str]| super::Preset {
        id: 1,
        uid: UID_A.into(),
        character_guid: "1001".into(),
        config_id: "10000005".into(),
        character_name: "空".into(),
        name: "自动配装".into(),
        slots: vec![binding(Slot::Flower, "7001")],
        automation: Automation {
            enabled: true,
            scene_ids: scene_ids.iter().map(|s| (*s).to_owned()).collect(),
            team_members: team_members.iter().map(|s| (*s).to_owned()).collect(),
        },
        result: None,
    };

    let unrestricted = make_preset(&[], &[]);
    assert!(matches_conditions(&unrestricted, None, &[]));
    assert!(matches_conditions(&unrestricted, Some(999), &[1001]));

    let scene_only = make_preset(&["1001", "2002"], &[]);
    assert!(matches_conditions(&scene_only, Some(2002), &[]));
    assert!(!matches_conditions(&scene_only, Some(3003), &[]));
    assert!(!matches_conditions(&scene_only, None, &[]));

    let team_only = make_preset(&[], &["1002", "1003"]);
    assert!(matches_conditions(&team_only, None, &[1003, 1001, 1002]));
    assert!(!matches_conditions(&team_only, None, &[1001, 1002]));
    assert!(!matches_conditions(
        &team_only,
        None,
        &[1001, 1002, 1003, 1004]
    ));
    assert!(!matches_conditions(&team_only, None, &[1002, 1003]));

    let both = make_preset(&["1001"], &["1002"]);
    assert!(matches_conditions(&both, Some(1001), &[1002, 1001]));
    assert!(!matches_conditions(&both, Some(1001), &[1001, 1003]));
    assert!(!matches_conditions(&both, Some(2002), &[1002, 1001]));
    Ok(())
}

#[test]
fn trigger_tracker_handles_first_uid_and_dedup() {
    use super::auto_wear::{TriggerSignature, TriggerTracker};
    use genshin_go_core::game_proxy::protocol::AgentEvent;

    let mut tracker = TriggerTracker::default();
    assert_eq!(
        tracker.observe(
            true,
            false,
            Some(UID_A.into()),
            Some(3),
            vec![1001, 1002],
            &[]
        ),
        None
    );

    let first = tracker.observe(
        true,
        true,
        Some(UID_A.into()),
        Some(3),
        vec![1002, 1001],
        &[AgentEvent::UidReadable { uid: 123_450_111 }],
    );
    assert_eq!(
        first,
        Some(TriggerSignature::new(
            UID_A.into(),
            Some(3),
            vec![1001, 1002]
        ))
    );

    // Repeating the same UID or reordering the same team does not re-trigger.
    assert_eq!(
        tracker.observe(
            true,
            true,
            Some(UID_A.into()),
            Some(3),
            vec![1001, 1002],
            &[AgentEvent::UidReadable { uid: 123_450_111 }],
        ),
        None
    );
    assert_eq!(
        tracker.observe(
            true,
            true,
            Some(UID_A.into()),
            Some(3),
            vec![1002, 1001],
            &[AgentEvent::TeamChanged {
                members: vec![1002, 1001],
            }],
        ),
        None
    );
}

#[test]
fn trigger_tracker_coalesces_changes_and_stops_after_shutdown() {
    use super::auto_wear::{TriggerSignature, TriggerTracker};
    use genshin_go_core::game_proxy::protocol::AgentEvent;

    let mut tracker = TriggerTracker::default();
    let _ = tracker.observe(
        true,
        true,
        Some(UID_A.into()),
        Some(3),
        vec![1001, 1002],
        &[AgentEvent::UidReadable { uid: 123_450_111 }],
    );

    let coalesced = tracker.observe(
        true,
        true,
        Some(UID_A.into()),
        Some(2002),
        vec![1003, 1001],
        &[
            AgentEvent::SceneChanged { scene_id: 2001 },
            AgentEvent::SceneChanged { scene_id: 2002 },
            AgentEvent::TeamChanged {
                members: vec![1003, 1001],
            },
        ],
    );
    assert_eq!(
        coalesced,
        Some(TriggerSignature::new(
            UID_A.into(),
            Some(2002),
            vec![1001, 1003]
        ))
    );

    // Rapid bounce back to the already-evaluated signature is suppressed.
    assert_eq!(
        tracker.observe(
            true,
            true,
            Some(UID_A.into()),
            Some(2002),
            vec![1001, 1003],
            &[
                AgentEvent::SceneChanged { scene_id: 9999 },
                AgentEvent::SceneChanged { scene_id: 2002 },
            ],
        ),
        None
    );

    tracker.stop();
    assert_eq!(
        tracker.observe(
            true,
            true,
            Some(UID_A.into()),
            Some(3003),
            vec![1001],
            &[AgentEvent::SceneChanged { scene_id: 3003 }],
        ),
        None
    );
}

#[test]
fn automatic_wear_conflict_detection_covers_shared_same_character_and_clean_groups() {
    use super::auto_wear::detect_conflicts;

    let preset = |id: i64, character_guid: &str, name: &str, instances: &[&str]| super::Preset {
        id,
        uid: UID_A.into(),
        character_guid: character_guid.into(),
        config_id: "10000005".into(),
        character_name: name.into(),
        name: name.into(),
        slots: instances
            .iter()
            .enumerate()
            .map(|(index, instance)| binding(Slot::ALL[index], instance))
            .collect(),
        automation: Automation::default(),
        result: None,
    };

    let shared = detect_conflicts(
        &[
            preset(1, "1001", "甲", &["7001", "7005"]),
            preset(2, "1002", "乙", &["7005", "7006"]),
        ],
        &[(1001, "旅行者".into()), (1002, "安柏".into())],
    );
    assert_eq!(shared[0].len(), 1);
    assert_eq!(shared[0][0].other_preset_id, 2);
    assert_eq!(shared[0][0].other_character_name, "安柏");
    assert_eq!(shared[0][0].shared_instances, 1);
    assert!(!shared[0][0].same_character);
    assert!(shared[0][0].description().contains("共享 1 件圣遗物"));
    assert_eq!(shared[1][0].shared_instances, 1);

    let same_character = detect_conflicts(
        &[
            preset(3, "1001", "丙", &["7101"]),
            preset(4, "1001", "丁", &["7102"]),
        ],
        &[],
    );
    assert_eq!(same_character[0].len(), 1);
    assert!(same_character[0][0].same_character);
    assert_eq!(same_character[0][0].shared_instances, 0);
    assert!(same_character[0][0].description().contains("同一角色命中"));

    let clean = detect_conflicts(
        &[
            preset(5, "1001", "戊", &["7201"]),
            preset(6, "1002", "己", &["7202"]),
        ],
        &[],
    );
    assert!(clean.iter().all(Vec::is_empty));

    // Bindings for instances absent from the live warehouse still count as occupied.
    let missing = detect_conflicts(
        &[
            preset(7, "1001", "庚", &["7999"]),
            preset(8, "1002", "辛", &["7999"]),
        ],
        &[],
    );
    assert_eq!(missing[0][0].shared_instances, 1);
    assert_eq!(missing[1][0].shared_instances, 1);
}

#[test]
fn automatic_wear_conflict_summary_lists_both_presets_and_shared_count() {
    let summary = super::AutoWearSummary {
        uid: UID_A.into(),
        scene_id: Some(1001),
        entries: vec![
            super::AutoWearEntry {
                preset_id: 1,
                preset_name: "甲配装".into(),
                character_name: "旅行者".into(),
                outcome: WearOutcome::Conflict,
                affected_characters: Vec::new(),
                conflicts: vec![super::PresetConflict {
                    other_preset_id: 2,
                    other_preset_name: "乙配装".into(),
                    other_character_name: "安柏".into(),
                    shared_instances: 2,
                    same_character: false,
                }],
            },
            super::AutoWearEntry {
                preset_id: 2,
                preset_name: "乙配装".into(),
                character_name: "安柏".into(),
                outcome: WearOutcome::Conflict,
                affected_characters: Vec::new(),
                conflicts: Vec::new(),
            },
        ],
        recorded_at: 1,
    };

    let text = summary.display_text();
    assert!(text.contains("整组放弃"));
    assert!(text.contains("甲配装"));
    assert!(text.contains("乙配装"));
    assert!(text.contains("共享 2 件圣遗物"));
    assert!(text.contains("同组其他预设冲突，整组未执行"));
}

#[derive(Default)]
struct FakeWearPort {
    commands: RefCell<Vec<WearCommand>>,
}

impl GameProxyPort for FakeWearPort {
    fn status(&self) -> GameProxyStatus {
        GameProxyStatus::Connected(ProxyConnection {
            agent_version: "0.1.0".into(),
            game_build: "7.2.0".into(),
            protocol_version: AGENT_PROTOCOL_VERSION.into(),
        })
    }

    fn artifacts(&self) -> Result<Vec<Artifact>, String> {
        Ok([(7001, ArtifactSlot::Flower), (7002, ArtifactSlot::Plume)]
            .into_iter()
            .map(|(guid, slot)| Artifact {
                guid,
                config_id: 2000,
                set_id: 150,
                slot,
                level: 20,
                rarity: 5,
                main_stat: "hp".into(),
                sub_stats: Vec::new(),
                equipped_by: None,
                locked: false,
                fingerprint: format!("fp-{guid}"),
            })
            .collect())
    }

    fn wear(&self, command: WearCommand) -> Result<WearReport, String> {
        let slots = command
            .slots
            .iter()
            .map(|slot| WearSlotReport {
                slot: slot.slot,
                status: WearSlotStatus::Equipped,
                detail: String::new(),
            })
            .collect();
        self.commands.borrow_mut().push(command);
        Ok(WearReport { slots })
    }
}

fn save_auto_wear_preset(
    temp: &TempDb,
    name: &str,
    automation: &Automation,
) -> Result<(), Box<dyn std::error::Error>> {
    let preset_id = save_preset(
        temp,
        &PresetDraft {
            uid: UID_A.into(),
            character_guid: "1001".into(),
            config_id: "10000005".into(),
            character_name: "空".into(),
            name: name.into(),
            slots: vec![
                resolved_binding(Slot::Flower, "7001", "fp-7001"),
                resolved_binding(Slot::Plume, "7002", "fp-7002"),
            ],
        },
    )?;
    save_automation(temp, UID_A, preset_id, automation)?;
    Ok(())
}

#[test]
fn scene_trigger_executes_resolved_wear_through_the_proxy_port()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::with_uids("genshin-go-auto-wear-exec", &[UID_A])?;
    save_auto_wear_preset(
        &temp,
        "场景套",
        &Automation {
            enabled: true,
            scene_ids: vec!["100".into()],
            team_members: Vec::new(),
        },
    )?;

    let port = Rc::new(FakeWearPort::default());
    let proxy = GameProxyAccess::new(port.clone(), Rc::new(|| true), Rc::new(|| true));
    let signature = super::auto_wear::TriggerSignature::new(UID_A.into(), Some(100), vec![1001]);
    let summary = super::auto_wear::execute_trigger(&temp, &proxy, None, &signature)?
        .ok_or("场景命中时应执行自动穿戴")?;
    assert_eq!(summary.entries.len(), 1);
    assert_eq!(summary.entries[0].outcome, WearOutcome::Complete);

    let commands = port.commands.borrow();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].character_guid, 1001);
    assert_eq!(commands[0].slots.len(), 2);
    drop(commands);

    let other_scene = super::auto_wear::TriggerSignature::new(UID_A.into(), Some(200), vec![1001]);
    assert!(super::auto_wear::execute_trigger(&temp, &proxy, None, &other_scene)?.is_none());
    assert_eq!(port.commands.borrow().len(), 1);
    Ok(())
}

#[test]
fn team_trigger_executes_resolved_wear_and_ignores_other_teams()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = TempDb::with_uids("genshin-go-auto-wear-team", &[UID_A])?;
    save_auto_wear_preset(
        &temp,
        "队伍套",
        &Automation {
            enabled: true,
            scene_ids: Vec::new(),
            team_members: vec!["1002".into()],
        },
    )?;

    let port = Rc::new(FakeWearPort::default());
    let proxy = GameProxyAccess::new(port.clone(), Rc::new(|| true), Rc::new(|| true));
    let not_matching =
        super::auto_wear::TriggerSignature::new(UID_A.into(), None, vec![1001, 2002]);
    assert!(super::auto_wear::execute_trigger(&temp, &proxy, None, &not_matching)?.is_none());
    assert!(port.commands.borrow().is_empty());

    let signature = super::auto_wear::TriggerSignature::new(UID_A.into(), None, vec![1001, 1002]);
    let summary = super::auto_wear::execute_trigger(&temp, &proxy, None, &signature)?
        .ok_or("队伍命中时应执行自动穿戴")?;
    assert_eq!(summary.entries.len(), 1);
    assert_eq!(summary.entries[0].outcome, WearOutcome::Complete);
    let commands = port.commands.borrow();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].character_guid, 1001);
    assert_eq!(commands[0].slots.len(), 2);
    Ok(())
}

#[test]
fn optimizer_assignments_convert_to_preset_draft_and_round_trip()
-> Result<(), Box<dyn std::error::Error>> {
    use artifact_engine::{ArtifactId, ArtifactSetKey, SlotAssignment, SlotKey, StatKey};

    use super::draft::{
        PresetDraftHint, PresetDraftMetadata, bindings_from_assignments, convert_assignments,
        preset_draft_from_conversion, validate_preset_draft,
    };
    let slot_main = |slot: super::Slot| match slot {
        super::Slot::Flower => "hp",
        super::Slot::Plume => "atk",
        super::Slot::Sands => "atk_",
        super::Slot::Goblet => "pyro_dmg_",
        super::Slot::Circlet => "critRate_",
    };
    let assignment = |slot: super::Slot, id: &str| SlotAssignment {
        slot: match slot {
            super::Slot::Flower => SlotKey::Flower,
            super::Slot::Plume => SlotKey::Plume,
            super::Slot::Sands => SlotKey::Sands,
            super::Slot::Goblet => SlotKey::Goblet,
            super::Slot::Circlet => SlotKey::Circlet,
        },
        artifact_id: ArtifactId::new(id).expect("artifact id"),
        set_key: ArtifactSetKey::from_key("GladiatorsFinale").expect("set key"),
        rarity: 5,
        level: 20,
        main_stat: StatKey::from_key(slot_main(slot)).expect("stat key"),
        borrowed_from: None,
        main_stat_match: 1.0,
        weighted_rolls: 4.0,
        normalized_score: 61.0,
    };
    let assignments: Vec<SlotAssignment> = vec![
        assignment(super::Slot::Circlet, "artifact-circlet"),
        assignment(super::Slot::Flower, "artifact-flower"),
        assignment(super::Slot::Sands, "artifact-sands"),
        assignment(super::Slot::Plume, "artifact-plume"),
        assignment(super::Slot::Goblet, "artifact-goblet"),
    ];
    let warehouse: Vec<ArtifactSnapshotEntry> = [
        "artifact-flower",
        "artifact-plume",
        "artifact-sands",
        "artifact-goblet",
        "artifact-circlet",
    ]
    .into_iter()
    .map(good_artifact_entry)
    .collect();

    let conversion = convert_assignments(&assignments, "1001", &warehouse, &[])?;
    assert!(!conversion.has_missing());
    assert!(!conversion.has_conflict());
    assert_eq!(conversion.hints.len(), 0);
    assert_eq!(conversion.slots.len(), 5);
    let expected_slots = [
        (super::Slot::Flower, "artifact-flower", "hp"),
        (super::Slot::Plume, "artifact-plume", "atk"),
        (super::Slot::Sands, "artifact-sands", "atk_"),
        (super::Slot::Goblet, "artifact-goblet", "pyro_dmg_"),
        (super::Slot::Circlet, "artifact-circlet", "critRate_"),
    ];
    for (binding, (slot, guid, main)) in conversion.slots.iter().zip(expected_slots) {
        assert_eq!(binding.slot, slot);
        assert_eq!(binding.instance_guid, guid);
        assert_eq!(binding.fingerprint, guid);
        assert_eq!(binding.expected_fingerprint(), guid);
        assert_eq!(binding.set_key, "GladiatorsFinale");
        assert_eq!(binding.rarity, 5);
        assert_eq!(binding.level, 20);
        assert_eq!(binding.main_stat_key, main);
    }
    assert_eq!(bindings_from_assignments(&assignments)?, conversion.slots);

    let metadata = PresetDraftMetadata {
        uid: " 123450111 ",
        character_guid: " 1001 ",
        config_id: "10000005",
        character_name: "空",
        name: " 优化配装 ",
    };
    let draft = preset_draft_from_conversion(&conversion, metadata)?;
    validate_preset_draft(&draft)?;
    assert_eq!(draft.uid, UID_A);
    assert_eq!(draft.character_guid, "1001");
    assert_eq!(draft.name, "优化配装");
    let temp = TempDb::with_uids("genshin-go-preset-draft", &[UID_A])?;
    let preset_id = save_preset(&temp, &draft)?;
    let loaded = read_preset(&temp, UID_A, preset_id)?.ok_or("missing saved preset")?;
    assert_eq!(loaded.slots, conversion.slots);

    let mut duplicate_slot = assignments.clone();
    duplicate_slot[1].slot = duplicate_slot[0].slot;
    assert!(bindings_from_assignments(&duplicate_slot).is_err());
    let mut duplicate_instance = assignments.clone();
    duplicate_instance[1].artifact_id = duplicate_instance[0].artifact_id.clone();
    assert!(bindings_from_assignments(&duplicate_instance).is_err());
    assert!(bindings_from_assignments(&[]).is_err());
    let bad_metadata = PresetDraftMetadata {
        name: "   ",
        ..metadata
    };
    assert!(preset_draft_from_conversion(&conversion, bad_metadata).is_err());
    for bad_metadata in [
        PresetDraftMetadata {
            uid: "  ",
            ..metadata
        },
        PresetDraftMetadata {
            character_guid: "",
            ..metadata
        },
        PresetDraftMetadata {
            config_id: " ",
            ..metadata
        },
        PresetDraftMetadata {
            character_name: "",
            ..metadata
        },
    ] {
        assert!(preset_draft_from_conversion(&conversion, bad_metadata).is_err());
    }
    let empty_draft = PresetDraft {
        slots: Vec::new(),
        ..draft
    };
    assert!(validate_preset_draft(&empty_draft).is_err());
    let _ = PresetDraftHint::MissingSlot {
        slot: super::Slot::Flower,
    };
    Ok(())
}

#[test]
fn preset_conversion_reports_missing_borrow_and_shared_conflicts()
-> Result<(), Box<dyn std::error::Error>> {
    use artifact_engine::{
        ArtifactId, ArtifactSetKey, CharacterKey, SlotAssignment, SlotKey, StatKey,
    };

    use super::draft::{PresetDraftHint, convert_assignments};

    let assignment = |slot: SlotKey, id: &str, borrowed: Option<&str>| SlotAssignment {
        slot,
        artifact_id: ArtifactId::new(id).expect("artifact id"),
        set_key: ArtifactSetKey::from_key("GladiatorsFinale").expect("set key"),
        rarity: 5,
        level: 20,
        main_stat: StatKey::Hp,
        borrowed_from: borrowed.map(|name| CharacterKey::from_key(name).expect("character")),
        main_stat_match: 1.0,
        weighted_rolls: 4.0,
        normalized_score: 61.0,
    };
    let assignments = vec![
        assignment(SlotKey::Flower, "present", Some("Owner")),
        assignment(SlotKey::Plume, "missing-warehouse", None),
        assignment(SlotKey::Sands, "shared-same", None),
        assignment(SlotKey::Goblet, "shared-other", None),
    ];
    let warehouse: Vec<ArtifactSnapshotEntry> = ["present", "shared-same", "shared-other"]
        .into_iter()
        .map(good_artifact_entry)
        .collect();
    let existing_presets = vec![
        super::Preset {
            id: 1,
            uid: UID_A.into(),
            character_guid: "1001".into(),
            config_id: "10000005".into(),
            character_name: "空".into(),
            name: "本角色旧预设".into(),
            slots: vec![binding(Slot::Sands, "shared-same")],
            automation: Automation::default(),
            result: None,
        },
        super::Preset {
            id: 2,
            uid: UID_A.into(),
            character_guid: "1002".into(),
            config_id: "10000006".into(),
            character_name: "安柏".into(),
            name: "另一角色预设".into(),
            slots: vec![binding(Slot::Goblet, "shared-other")],
            automation: Automation::default(),
            result: None,
        },
    ];
    let conversion = convert_assignments(&assignments, "1001", &warehouse, &existing_presets)?;
    assert!(conversion.has_missing());
    assert!(conversion.has_conflict());
    assert_eq!(conversion.slots.len(), 4);
    assert!(conversion.hints.contains(&PresetDraftHint::MissingSlot {
        slot: Slot::Circlet,
    }));
    assert!(
        conversion
            .hints
            .contains(&PresetDraftHint::MissingArtifact {
                slot: Slot::Plume,
                instance_guid: "missing-warehouse".into(),
            })
    );
    assert!(
        conversion
            .hints
            .contains(&PresetDraftHint::BorrowedArtifact {
                slot: Slot::Flower,
                owner: "Owner".into(),
            })
    );
    assert!(
        conversion
            .hints
            .contains(&PresetDraftHint::SharedWithPreset {
                slot: Slot::Sands,
                preset_id: 1,
                preset_name: "本角色旧预设".into(),
                character_name: "空".into(),
                same_character: true,
            })
    );
    assert!(
        conversion
            .hints
            .contains(&PresetDraftHint::SharedWithPreset {
                slot: Slot::Goblet,
                preset_id: 2,
                preset_name: "另一角色预设".into(),
                character_name: "安柏".into(),
                same_character: false,
            })
    );

    // An empty warehouse snapshot does not emit false missing-artifact hints.
    let no_warehouse = convert_assignments(&assignments, "", &[], &[])?;
    assert!(
        no_warehouse
            .hints
            .iter()
            .all(|hint| !matches!(hint, PresetDraftHint::MissingArtifact { .. }))
    );
    assert!(no_warehouse.has_missing());
    assert!(!no_warehouse.has_conflict());
    Ok(())
}
