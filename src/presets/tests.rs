use super::{
    AutoWear, Automation, PresetDraft, PresetSlotBinding, Slot, SlotResult, SlotStatus,
    WearOutcome, WearResult, auto_wear, clear_uid, delete_preset, finish_wear,
    list_character_presets, list_presets, read_preset, replace_slots, resolve_wear, save_auto_wear,
    save_automation, save_preset, save_result, update_preset,
};
use crate::game_proxy::{
    WearReport, WearSlotReport, WearSlotStatus,
    protocol::{Artifact, ArtifactSlot},
};
use crate::local_db::{LocalDb, TempDb};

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
