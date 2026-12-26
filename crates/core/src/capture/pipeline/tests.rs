use auto_artifactarium::r#gen::protos::{
    AvatarInfo, Equip, Item, Material, PacketHead, PropValue, Reliquary, Weapon as ProtoWeapon,
    equip::Detail as EquipDetail, item::Detail as ItemDetail,
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use prost::Message;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

use super::{Pipeline, export::round_stat, matcher};
use crate::capture::test_wire::{bytes_field, message, varint_field};
use crate::capture::{game_data::GameData, login_keys::DispatchKeys};
use genshin_data::container::TableId;

const FIXTURE: &str = include_str!("../testdata/recorded_inventory.json");
const EXPECTED: &str = include_str!("../testdata/recorded_inventory_expected.json");
const BUNDLED: &[u8] = include_bytes!("../../../../../assets/game-data-v2.json");

#[derive(Deserialize)]
struct Fixture {
    version: u16,
    expected_uid: u32,
    frames: Vec<String>,
}

fn bundled_data() -> Result<GameData, String> {
    GameData::parse(BUNDLED)
}

fn pipeline() -> Result<Pipeline, Box<dyn std::error::Error>> {
    Ok(Pipeline::new(bundled_data()?, &DispatchKeys::load(None)?))
}

fn replay(fixture: &Fixture) -> Result<Pipeline, Box<dyn std::error::Error>> {
    let keys = DispatchKeys::load(None)?;
    assert!(keys.keys().contains_key(&fixture.version));
    let mut pipeline = Pipeline::new(bundled_data()?, &keys);
    for frame in &fixture.frames {
        let frame = BASE64_STANDARD.decode(frame.as_bytes())?;
        pipeline.receive_frame(frame)?;
    }
    Ok(pipeline)
}

fn player_data_packet(outer_tag: u32, props: &[(u32, i64)]) -> Vec<u8> {
    message(props.iter().map(|&(key, value)| {
        let value_message = message([
            varint_field(1, 1),
            varint_field(4, u64::try_from(value).unwrap_or_default()),
        ]);
        let entry = message([
            varint_field(1, u64::from(key)),
            bytes_field(2, &value_message),
        ]);
        bytes_field(outer_tag, &entry)
    }))
}

#[test]
fn player_data_notify_extracts_primogem_and_stays_field_number_agnostic() {
    let props = [
        (10_013, 60),
        (10_015, 19_200),
        (10_016, 7_000_000),
        (10_020, 160),
    ];
    let packet = message([
        bytes_field(1, b"SyntheticTraveler"),
        player_data_packet(9, &props),
    ]);
    match matcher::classify(&packet) {
        Some(matcher::Batch::PlayerProps(parsed)) => {
            assert_eq!(parsed.primogem, Some(19_200));
        }
        _ => panic!("PlayerDataNotify was not classified"),
    }

    let alternate = player_data_packet(42, &props);
    assert!(matches!(
        matcher::classify(&alternate),
        Some(matcher::Batch::PlayerProps(parsed)) if parsed.primogem == Some(19_200)
    ));

    let missing_hcoin = player_data_packet(6, &[(10_013, 60), (10_016, 7_000_000), (10_020, 160)]);
    assert!(matcher::classify(&missing_hcoin).is_none());
    let too_few = player_data_packet(6, &[(10_015, 19_200), (10_016, 7_000_000)]);
    assert!(matcher::classify(&too_few).is_none());
}

#[test]
fn player_data_notify_feeds_primogem_into_the_export_without_items()
-> Result<(), Box<dyn std::error::Error>> {
    let mut pipeline = pipeline()?;
    let packet = message([
        bytes_field(1, b"SyntheticTraveler"),
        player_data_packet(
            6,
            &[
                (10_013, 60),
                (10_015, 19_200),
                (10_016, 7_000_000),
                (10_020, 160),
            ],
        ),
    ]);
    let before = pipeline.generation();
    pipeline.process(&packet);
    let value = serde_json::to_value(pipeline.export())?;
    assert_eq!(value["materials"]["Primogem"], 19_200);
    assert!(pipeline.generation() > before);

    pipeline.receive_frame(handshake_frame())?;
    let cleared = serde_json::to_value(pipeline.export())?;
    assert!(cleared.get("materials").is_none());
    Ok(())
}

#[test]
fn recorded_fixture_exports_known_good() -> Result<(), Box<dyn std::error::Error>> {
    let fixture: Fixture = serde_json::from_str(FIXTURE)?;
    let pipeline = replay(&fixture)?;
    assert_eq!(pipeline.uid(), Some(fixture.expected_uid));
    assert_eq!(pipeline.frames(), u64::try_from(fixture.frames.len())?);
    assert!(pipeline.decrypted() > 0);
    assert!(pipeline.handshake_events() > 0);
    assert!(pipeline.received().items);
    assert!(pipeline.received().characters);
    assert!(pipeline.received().achievements);
    let export = pipeline.export();
    assert!(export.warnings().is_empty(), "{:?}", export.warnings());
    let actual = serde_json::to_value(&export)?;
    let expected: Value = serde_json::from_str(EXPECTED)?;
    assert_eq!(actual, expected);
    Ok(())
}

fn serialized(message: &impl Message) -> Vec<u8> {
    message.encode_to_vec()
}

fn item_packet(field: u32, items: &[Item]) -> Vec<u8> {
    message(
        items
            .iter()
            .map(|item| bytes_field(field, &serialized(item))),
    )
}

fn weapon(guid: u64, item_id: u32, level: u32, promote: u32, affix: u32) -> Item {
    let weapon = ProtoWeapon {
        level,
        promote_level: promote,
        affix_map: HashMap::from([(1, affix)]),
        ..Default::default()
    };
    let equip = Equip {
        detail: Some(EquipDetail::Weapon(weapon)),
        ..Default::default()
    };
    item(guid, item_id, equip)
}

fn artifact(guid: u64, item_id: u32, level: u32, main: u32, append: &[u32]) -> Item {
    let reliquary = Reliquary {
        level,
        main_prop_id: main,
        append_prop_id_list: append.to_vec(),
        ..Default::default()
    };
    let equip = Equip {
        detail: Some(EquipDetail::Reliquary(reliquary)),
        ..Default::default()
    };
    item(guid, item_id, equip)
}

fn item(guid: u64, item_id: u32, equip: Equip) -> Item {
    Item {
        item_id,
        guid,
        detail: Some(ItemDetail::Equip(equip)),
    }
}

fn material(guid: u64, item_id: u32) -> Item {
    Item {
        item_id,
        guid,
        detail: None,
    }
}

fn materials(start: u64) -> Vec<Item> {
    (0..5).map(|index| material(start + index, 202)).collect()
}

#[test]
fn unmapped_material_items_keep_their_game_id_as_a_safe_fallback()
-> Result<(), Box<dyn std::error::Error>> {
    let data = bundled_data()?;
    let mut resolver = data.resolver();
    let mut item = material(1, 999_999);
    item.detail = Some(ItemDetail::Material(Material {
        count: 7,
        ..Default::default()
    }));
    let items = BTreeMap::from([(1, item)]);
    let (_, _, materials) = super::export::export_items(&items, &BTreeMap::new(), &mut resolver);
    assert_eq!(materials.get("999999"), Some(&7));
    assert!(
        resolver
            .warnings()
            .iter()
            .any(|warning| warning.contains("材料"))
    );
    Ok(())
}

fn avatar(
    guid: u64,
    avatar_id: u32,
    avatar_type: u32,
    level: i64,
    ascension: i64,
    constellations: usize,
    skills: &[(u32, u32)],
) -> AvatarInfo {
    let mut avatar = AvatarInfo {
        avatar_id,
        guid,
        avatar_type,
        ..Default::default()
    };
    avatar.prop_map.insert(
        4001,
        PropValue {
            val: level,
            ..Default::default()
        },
    );
    avatar.prop_map.insert(
        1002,
        PropValue {
            val: ascension,
            ..Default::default()
        },
    );
    avatar.talent_id_list = (0..constellations)
        .map(|id| u32::try_from(id).unwrap_or_default())
        .collect();
    for &(id, level) in skills {
        avatar.skill_level_map.insert(id, level);
    }
    avatar
}

fn avatar_packet(field: u32, avatars: &[AvatarInfo]) -> Vec<u8> {
    message(
        avatars
            .iter()
            .map(|avatar| bytes_field(field, &serialized(avatar))),
    )
}

fn achievement_packet(
    outer_tag: u32,
    id_tag: u32,
    timestamp_tag: u32,
    records: &[(u32, Option<u64>)],
) -> Vec<u8> {
    message(records.iter().enumerate().map(|(index, &(id, timestamp))| {
        let mut record = vec![
            varint_field(2, if timestamp.is_some() { 2 } else { 1 }),
            varint_field(id_tag, u64::from(id)),
            varint_field(19, u64::try_from(index).unwrap_or_default()),
        ];
        if let Some(timestamp) = timestamp {
            record.push(varint_field(timestamp_tag, timestamp));
        }
        bytes_field(outer_tag, &message(record))
    }))
}

fn handshake_frame() -> Vec<u8> {
    let mut frame = vec![0; 14 + 20 + 8];
    frame[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
    frame[14] = 0x45;
    frame[16..18].copy_from_slice(&(20_u16 + 8 + 4).to_be_bytes());
    frame[22] = 64;
    frame[23] = 17;
    frame[26..30].copy_from_slice(&[127, 0, 0, 1]);
    frame[30..34].copy_from_slice(&[127, 0, 0, 1]);
    frame[34..36].copy_from_slice(&50_000_u16.to_be_bytes());
    frame[36..38].copy_from_slice(&22_101_u16.to_be_bytes());
    frame[38..40].copy_from_slice(&(8_u16 + 4).to_be_bytes());
    frame.extend_from_slice(&0xFF_u32.to_be_bytes());
    frame
}

#[test]
fn split_item_batches_merge_by_guid_and_replace_refreshed_items()
-> Result<(), Box<dyn std::error::Error>> {
    let mut pipeline = pipeline()?;
    let base = u64::from(800_000_001_u32) << 32;
    let mut first = vec![
        weapon(base + 1, 11101, 20, 1, 2),
        weapon(base + 2, 11301, 40, 2, 0),
        weapon(base + 3, 11302, 1, 0, 0),
        weapon(base + 4, 11303, 50, 3, 1),
        weapon(base + 5, 11501, 90, 6, 0),
    ];
    first.extend(materials(base + 100));
    pipeline.process(&item_packet(37, &first));
    let mut second = vec![
        artifact(base + 11, 20412, 5, 15_002, &[101_031]),
        artifact(base + 12, 20412, 1, 14_001, &[]),
        artifact(base + 13, 20412, 21, 15_009, &[]),
        artifact(base + 14, 20412, 3, 15_004, &[]),
        artifact(base + 15, 20412, 10, 15_006, &[]),
    ];
    second.extend(materials(base + 200));
    pipeline.process(&item_packet(37, &second));

    let refreshed = vec![
        weapon(base + 1, 11101, 21, 2, 2),
        weapon(base + 2, 11301, 40, 2, 0),
        weapon(base + 3, 11302, 1, 0, 0),
        weapon(base + 4, 11303, 50, 3, 1),
        weapon(base + 5, 11501, 90, 6, 0),
    ];
    let mut refreshed = refreshed;
    refreshed.extend(materials(base + 300));
    pipeline.process(&item_packet(37, &refreshed));

    let export = pipeline.export();
    let value = serde_json::to_value(&export)?;
    assert_eq!(value["weapons"].as_array().map(Vec::len), Some(5));
    assert_eq!(value["artifacts"].as_array().map(Vec::len), Some(5));
    assert_eq!(value["weapons"][0]["level"], 21);
    Ok(())
}

#[test]
fn new_login_session_clears_previous_aggregation() -> Result<(), Box<dyn std::error::Error>> {
    let mut pipeline = pipeline()?;
    let base = u64::from(800_000_001_u32) << 32;
    let mut items = vec![
        weapon(base + 1, 11101, 20, 1, 2),
        weapon(base + 2, 11301, 40, 2, 0),
        weapon(base + 3, 11302, 1, 0, 0),
        weapon(base + 4, 11303, 50, 3, 1),
        weapon(base + 5, 11501, 90, 6, 0),
    ];
    items.extend(materials(base + 100));
    pipeline.process(&item_packet(37, &items));
    assert_eq!(
        serde_json::to_value(pipeline.export())?["weapons"]
            .as_array()
            .map(Vec::len),
        Some(5)
    );

    pipeline.receive_frame(handshake_frame())?;
    let export = pipeline.export();
    let value = serde_json::to_value(&export)?;
    assert_eq!(value["weapons"].as_array().map(Vec::len), Some(0));
    assert!(value.get("metadata").is_none());
    Ok(())
}

#[test]
fn command_header_uid_adopts_the_session_without_a_token_response()
-> Result<(), Box<dyn std::error::Error>> {
    let mut pipeline = pipeline()?;
    let header = |uid: u32| {
        PacketHead {
            user_id: uid,
            ..Default::default()
        }
        .encode_to_vec()
    };
    let base = u64::from(249_917_230_u32) << 32;
    let mut items = vec![
        weapon(base + 1, 11101, 20, 1, 2),
        weapon(base + 2, 11301, 40, 2, 0),
        weapon(base + 3, 11302, 1, 0, 0),
        weapon(base + 4, 11303, 50, 3, 1),
        weapon(base + 5, 11501, 90, 6, 0),
    ];
    items.extend(materials(base + 100));

    pipeline.observe_header(&header(249_917_230));
    assert_eq!(pipeline.uid(), Some(249_917_230));
    pipeline.process(&item_packet(37, &items));
    assert!(pipeline.received().items);

    // The same account keeps the aggregation.
    pipeline.observe_header(&header(249_917_230));
    assert!(pipeline.received().items);

    // A different account starts a clean session.
    pipeline.observe_header(&header(800_000_001));
    assert_eq!(pipeline.uid(), Some(800_000_001));
    assert!(!pipeline.received().items);
    Ok(())
}

#[test]
fn only_formal_characters_are_exported_with_their_growth_values()
-> Result<(), Box<dyn std::error::Error>> {
    let mut pipeline = pipeline()?;
    let characters = [
        avatar(
            1001,
            10_000_003,
            1,
            90,
            6,
            3,
            &[(10031, 9), (10032, 8), (10034, 7)],
        ),
        avatar(
            1002,
            10_000_014,
            1,
            70,
            5,
            1,
            &[(10060, 6), (10061, 4), (10062, 3)],
        ),
        avatar(1003, 10_000_002, 2, 80, 5, 2, &[(10024, 6)]),
        avatar(1004, 10_000_006, 1, 50, 4, 0, &[(10041, 2)]),
    ];
    pipeline.process(&avatar_packet(23, &characters));
    let value = serde_json::to_value(pipeline.export())?;
    let exported = value["characters"].as_array().ok_or("missing characters")?;
    assert_eq!(exported.len(), 3);
    assert_eq!(exported[0]["key"], "Jean");
    assert_eq!(exported[0]["level"], 90);
    assert_eq!(exported[0]["ascension"], 6);
    assert_eq!(exported[0]["constellation"], 3);
    assert_eq!(
        exported[0]["talent"],
        serde_json::json!({"auto": 9, "skill": 8, "burst": 7})
    );
    assert_eq!(exported[2]["key"], "Lisa");
    assert_eq!(
        exported[2]["talent"],
        serde_json::json!({"auto": 2, "skill": 1, "burst": 1})
    );
    Ok(())
}

#[test]
fn stat_rounding_is_half_up_for_percentages_and_flat_values() {
    assert_eq!(round_stat(true, 3.89), 3.9);
    assert_eq!(round_stat(true, 7.75), 7.8);
    assert_eq!(round_stat(true, 5.25), 5.3);
    assert_eq!(round_stat(true, 5.24), 5.2);
    assert_eq!(round_stat(false, 298.7), 299.0);
    assert_eq!(round_stat(false, 19.4), 19.0);
    assert_eq!(round_stat(false, 23.5), 24.0);
    assert_eq!(round_stat(false, 62.5), 63.0);
}

#[test]
fn achievements_infer_obfuscated_fields_and_require_a_timestamp() {
    let packet = complete_achievement_packet(
        47,
        11,
        29,
        &[
            (87_007, Some(1_725_000_000)),
            (82_003, None),
            (80_001, Some(1_600_000_000)),
            (84_512, None),
            (86_101, Some(1_700_000_000)),
            (83_009, None),
        ],
    );
    assert!(matches!(
        matcher::classify(&packet),
        Some(matcher::Batch::Achievements(batch))
            if batch.complete && batch.completed == vec![80_001, 86_101, 87_007]
    ));

    let alternate = complete_achievement_packet(
        5,
        73,
        4,
        &[
            (81_001, Some(1_650_000_000)),
            (81_002, Some(1_650_000_001)),
            (81_003, None),
            (81_004, None),
            (81_005, Some(1_650_000_002)),
        ],
    );
    assert!(matches!(
        matcher::classify(&alternate),
        Some(matcher::Batch::Achievements(batch))
            if batch.complete && batch.completed == vec![81_001, 81_002, 81_005]
    ));

    let duplicates = achievement_packet(
        5,
        7,
        9,
        &[
            (80_001, Some(1_650_000_000)),
            (80_001, Some(1_650_000_001)),
            (80_001, Some(1_650_000_002)),
            (80_001, Some(1_650_000_003)),
            (80_001, Some(1_650_000_004)),
        ],
    );
    assert!(matcher::classify(&duplicates).is_none());

    let complete_empty = complete_achievement_packet(
        8,
        71,
        3,
        &[
            (80_001, None),
            (80_002, None),
            (80_003, None),
            (80_004, None),
            (80_005, None),
        ],
    );
    assert!(matches!(
        matcher::classify(&complete_empty),
        Some(matcher::Batch::Achievements(batch))
            if batch.complete && batch.completed.is_empty()
    ));

    let partial = achievement_update_packet(
        8,
        71,
        3,
        &[
            (80_001, 1_600_000_000),
            (80_002, 1_600_000_001),
            (80_003, 1_600_000_002),
            (80_004, 1_600_000_003),
            (80_005, 1_600_000_004),
        ],
    );
    assert!(matches!(
        matcher::classify(&partial),
        Some(matcher::Batch::Achievements(batch))
            if !batch.complete && batch.completed.len() == 5
    ));
}

/// Builds a full-list packet with enough filler entries to pass the catalog
/// threshold while keeping the requested completed IDs.
fn complete_achievement_packet(
    outer_tag: u32,
    id_tag: u32,
    timestamp_tag: u32,
    records: &[(u32, Option<u64>)],
) -> Vec<u8> {
    let mut padded = records.to_vec();
    let mut id = 90_000;
    while padded.len() < matcher::MIN_COMPLETE_ACHIEVEMENTS {
        padded.push((id, None));
        id += 1;
    }
    achievement_packet(outer_tag, id_tag, timestamp_tag, &padded)
}

/// Builds a full-list packet with explicit statuses so an entry can be finished
/// without carrying a date.
fn achievement_packet_with_status(
    outer_tag: u32,
    id_tag: u32,
    status_tag: u32,
    timestamp_tag: u32,
    records: &[(u32, u64, Option<u64>)],
) -> Vec<u8> {
    let mut padded = records.to_vec();
    let mut id = 90_000;
    while padded.len() < matcher::MIN_COMPLETE_ACHIEVEMENTS {
        padded.push((id, 1, None));
        id += 1;
    }
    message(
        padded
            .iter()
            .enumerate()
            .map(|(index, &(id, status, timestamp))| {
                let mut record = vec![
                    varint_field(status_tag, status),
                    varint_field(id_tag, u64::from(id)),
                    varint_field(19, u64::try_from(index).unwrap_or_default()),
                ];
                if let Some(timestamp) = timestamp {
                    record.push(varint_field(timestamp_tag, timestamp));
                }
                bytes_field(outer_tag, &message(record))
            }),
    )
}

fn achievement_update_packet(
    outer_tag: u32,
    id_tag: u32,
    timestamp_tag: u32,
    records: &[(u32, u64)],
) -> Vec<u8> {
    message(records.iter().enumerate().map(|(index, &(id, timestamp))| {
        let record = message([
            varint_field(19, u64::try_from(index).unwrap_or_default()),
            varint_field(id_tag, u64::from(id)),
            varint_field(timestamp_tag, timestamp),
        ]);
        bytes_field(outer_tag, &record)
    }))
}

#[test]
fn mismatched_shapes_and_noise_are_not_classified() {
    assert!(matcher::classify(&[]).is_none());
    assert!(matcher::classify(&[0x80]).is_none());

    let mut items = vec![
        weapon(1, 11101, 20, 1, 2),
        weapon(2, 11301, 40, 2, 0),
        weapon(3, 11302, 1, 0, 0),
        weapon(4, 11303, 50, 3, 1),
        weapon(5, 11501, 90, 6, 0),
    ];
    items.extend(materials(100));
    let items = item_packet(37, &items);
    assert!(matches!(
        matcher::classify(&items),
        Some(matcher::Batch::Items(_))
    ));

    let characters = [
        avatar(1001, 10_000_003, 1, 90, 6, 3, &[]),
        avatar(1002, 10_000_014, 1, 70, 5, 1, &[]),
        avatar(1003, 10_000_006, 1, 50, 4, 0, &[]),
        avatar(1004, 10_000_002, 2, 80, 5, 2, &[]),
    ];
    let characters = avatar_packet(23, &characters);
    assert!(matches!(
        matcher::classify(&characters),
        Some(matcher::Batch::Characters(_))
    ));
}

#[test]
fn missing_mappings_warn_and_keep_remaining_records() -> Result<(), Box<dyn std::error::Error>> {
    let mut data = bundled_data()?;
    data.tables_mut().weapons.remove(&TableId::new(11301));
    data.tables_mut().sub_affixes.remove(&TableId::new(101_021));
    let mut pipeline = Pipeline::new(data, &DispatchKeys::load(None)?);
    let base = u64::from(800_000_001_u32) << 32;
    let mut items = vec![
        weapon(base + 1, 11101, 20, 1, 2),
        weapon(base + 2, 11301, 40, 2, 0),
        weapon(base + 3, 11302, 1, 0, 0),
        weapon(base + 4, 11303, 50, 3, 1),
        weapon(base + 5, 11501, 90, 6, 0),
        artifact(base + 11, 20412, 5, 15_002, &[101_031, 101_021]),
        artifact(base + 12, 20412, 1, 14_001, &[101_022]),
        artifact(base + 13, 20412, 21, 15_009, &[]),
        artifact(base + 14, 20412, 3, 15_004, &[]),
        artifact(base + 15, 20412, 10, 99_999, &[]),
    ];
    items.extend(materials(base + 100));
    pipeline.process(&item_packet(37, &items));

    let export = pipeline.export();
    let value = serde_json::to_value(&export)?;
    let weapons = value["weapons"].as_array().ok_or("missing weapons")?;
    assert_eq!(weapons.len(), 4);
    assert!(weapons.iter().all(|weapon| weapon["key"] != "CoolSteel"));
    assert_eq!(value["artifacts"].as_array().map(Vec::len), Some(4));
    let warnings = export.warnings();
    assert!(warnings.iter().any(|warning| warning.contains("武器")));
    assert!(warnings.iter().any(|warning| warning.contains("副词条")));
    assert!(warnings.iter().any(|warning| warning.contains("主词条")));
    Ok(())
}

#[test]
fn artifacts_aggregate_substats_and_keep_each_roll() -> Result<(), Box<dyn std::error::Error>> {
    let mut pipeline = pipeline()?;
    let base = u64::from(800_000_001_u32) << 32;
    let mut items = vec![
        artifact_with_rolls(base + 11, &[101_031, 101_032, 101_031], &[101_051]),
        artifact(base + 12, 20412, 1, 14_001, &[101_021, 101_022]),
        artifact(base + 13, 20412, 21, 15_009, &[]),
        artifact(base + 14, 20412, 3, 15_004, &[]),
        artifact(base + 15, 20412, 10, 15_006, &[]),
    ];
    items.extend(materials(base + 100));
    pipeline.process(&item_packet(37, &items));

    let value = serde_json::to_value(pipeline.export())?;
    let first = &value["artifacts"][0];
    assert_eq!(first["mainStatKey"], "hp_");
    assert_eq!(first["level"], 4);
    assert_eq!(
        first["substats"],
        serde_json::json!([{
            "key": "hp_",
            "value": 3.8,
            "initialValue": 1.2,
            "rolls": [1.17, 1.46, 1.17]
        }])
    );
    assert_eq!(
        first["unactivatedSubstats"],
        serde_json::json!([{
            "key": "atk",
            "value": 2.0,
            "initialValue": 2.0,
            "rolls": [1.56]
        }])
    );
    Ok(())
}

fn artifact_with_rolls(guid: u64, append: &[u32], unactivated: &[u32]) -> Item {
    let reliquary = Reliquary {
        level: 5,
        main_prop_id: 15_002,
        append_prop_id_list: append.to_vec(),
        unactivated_prop_id_list: unactivated.to_vec(),
        ..Default::default()
    };
    let equip = Equip {
        is_locked: true,
        detail: Some(EquipDetail::Reliquary(reliquary)),
    };
    item(guid, 20412, equip)
}

#[test]
fn locations_require_a_formal_character_mapping() -> Result<(), Box<dyn std::error::Error>> {
    let mut pipeline = pipeline()?;
    let base = u64::from(800_000_001_u32) << 32;
    let mut characters = vec![
        avatar(1001, 10_000_003, 1, 90, 6, 3, &[]),
        avatar(1002, 10_000_014, 1, 70, 5, 1, &[]),
        avatar(1003, 10_000_006, 1, 50, 4, 0, &[]),
        avatar(1004, 10_000_002, 2, 80, 5, 2, &[]),
    ];
    characters[0].equip_guid_list = vec![base + 11];
    characters[3].equip_guid_list = vec![base + 12];
    pipeline.process(&avatar_packet(23, &characters));
    let mut items = vec![artifact(base + 11, 20412, 5, 15_002, &[])];
    items.extend((0..4).map(|index| artifact(base + 12 + index, 20412, 1, 14_001, &[])));
    items.extend(materials(base + 100));
    pipeline.process(&item_packet(37, &items));

    let value = serde_json::to_value(pipeline.export())?;
    assert_eq!(value["artifacts"][0]["location"], "Jean");
    assert_eq!(value["artifacts"][1]["location"], "");
    Ok(())
}

#[test]
fn complete_lists_use_status_for_finished_entries_without_dates() {
    let packet = achievement_packet_with_status(
        47,
        11,
        2,
        29,
        &[
            (80_001, 2, None),
            (80_002, 3, None),
            (80_003, 1, Some(1_600_000_000)),
        ],
    );
    assert!(matches!(
        matcher::classify(&packet),
        Some(matcher::Batch::Achievements(batch))
            if batch.complete && batch.completed == vec![80_001, 80_002, 80_003]
    ));
}

#[test]
fn complete_empty_achievement_list_is_recorded_as_received()
-> Result<(), Box<dyn std::error::Error>> {
    let mut pipeline = pipeline()?;
    let packet = complete_achievement_packet(
        8,
        71,
        3,
        &[
            (80_001, None),
            (80_002, None),
            (80_003, None),
            (80_004, None),
            (80_005, None),
        ],
    );
    pipeline.process(&packet);
    assert!(pipeline.received().achievements);
    assert_eq!(pipeline.export().achievements.len(), 0);
    Ok(())
}

#[test]
fn complete_lists_advance_scans_and_partial_updates_never_do()
-> Result<(), Box<dyn std::error::Error>> {
    let mut pipeline = pipeline()?;
    let partial = achievement_update_packet(
        8,
        71,
        3,
        &[
            (80_001, 1_600_000_000),
            (80_002, 1_600_000_001),
            (80_003, 1_600_000_002),
            (80_004, 1_600_000_003),
            (80_005, 1_600_000_004),
        ],
    );
    pipeline.process(&partial);
    let export = pipeline.export();
    assert!(!export.achievement_capture.complete);
    assert_eq!(export.achievement_capture.scan, 0);
    assert_eq!(export.achievements.len(), 5);

    let complete = complete_achievement_packet(
        47,
        11,
        29,
        &[
            (80_001, Some(1_725_000_000)),
            (82_003, None),
            (84_512, None),
        ],
    );
    pipeline.process(&complete);
    let export = pipeline.export();
    assert!(export.achievement_capture.complete);
    assert_eq!(export.achievement_capture.scan, 1);
    assert_eq!(export.achievements, vec![80_001]);

    pipeline.receive_frame(handshake_frame())?;
    assert!(!pipeline.export().achievement_capture.complete);
    assert_eq!(pipeline.export().achievement_capture.scan, 1);
    Ok(())
}

#[test]
fn main_props_come_from_the_loaded_table_instead_of_hardcoded_ids()
-> Result<(), Box<dyn std::error::Error>> {
    let data = bundled_data()?;
    let mut resolver = data.resolver();
    for (id, key) in [
        (10_001, "hp"),
        (13_002, "hp_"),
        (15_003, "atk"),
        (15_004, "atk_"),
        (15_005, "def"),
        (15_006, "def_"),
        (10_007, "enerRech_"),
        (13_010, "eleMas"),
        (30_960, "critRate_"),
        (30_950, "critDMG_"),
        (30_940, "heal_"),
        (15_008, "pyro_dmg_"),
        (50_950, "electro_dmg_"),
        (50_940, "cryo_dmg_"),
        (50_930, "hydro_dmg_"),
        (50_920, "anemo_dmg_"),
        (50_910, "geo_dmg_"),
        (15_014, "dendro_dmg_"),
        (50_900, "dendro_dmg_"),
        (50_890, "physical_dmg_"),
    ] {
        assert_eq!(resolver.main_prop(id), Some(key), "main prop {id}");
    }
    assert_eq!(resolver.main_prop(10_009), None);
    Ok(())
}

#[test]
fn dendro_artifact_main_prop_exports_without_a_missing_warning()
-> Result<(), Box<dyn std::error::Error>> {
    let data = bundled_data()?;
    let mut resolver = data.resolver();
    let items = BTreeMap::from([(1, artifact(1, 20_412, 20, 15_014, &[]))]);
    let (_, artifacts, _) = super::export::export_items(&items, &BTreeMap::new(), &mut resolver);
    let exported = artifacts.first().ok_or("missing exported artifact")?;
    assert_eq!(exported.main_stat_key, "dendro_dmg_");
    assert!(resolver.warnings().is_empty(), "{:?}", resolver.warnings());
    Ok(())
}

#[test]
fn a_replayed_handshake_discards_every_category_from_the_previous_session()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture: Fixture = serde_json::from_str(FIXTURE)?;
    let mut pipeline = replay(&fixture)?;
    assert!(pipeline.received().items);
    assert!(pipeline.received().characters);
    assert!(pipeline.received().achievements);

    pipeline.receive_frame(handshake_frame())?;
    let value = serde_json::to_value(pipeline.export())?;
    assert!(pipeline.uid().is_none());
    assert!(!pipeline.received().items);
    assert!(!pipeline.received().characters);
    assert!(!pipeline.received().achievements);
    assert!(value.get("metadata").is_none());
    assert_eq!(value["characters"].as_array().map(Vec::len), Some(0));
    assert_eq!(value["weapons"].as_array().map(Vec::len), Some(0));
    assert_eq!(value["artifacts"].as_array().map(Vec::len), Some(0));
    assert_eq!(value["achievements"].as_array().map(Vec::len), Some(0));
    Ok(())
}

#[test]
fn exported_document_has_good_envelope() -> Result<(), Box<dyn std::error::Error>> {
    let pipeline = pipeline()?;
    let value = serde_json::to_value(pipeline.export())?;
    assert_eq!(value["format"], "GOOD");
    assert_eq!(value["version"], 3);
    assert_eq!(value["source"], "Genshin-Go");
    assert!(value.get("metadata").is_none());
    Ok(())
}

fn stored_compressed_frame(sequence: u32, key: &[u8], command_id: u16, body: &[u8]) -> Vec<u8> {
    let header = message([
        varint_field(6, 1_700_000_000_000),
        varint_field(8, u64::try_from(body.len()).unwrap_or_default()),
    ]);
    let Ok(header_len) = u16::try_from(header.len()) else {
        panic!("header too long");
    };
    let Ok(data_len) = u32::try_from(body.len()) else {
        panic!("body too long");
    };
    let mut command = vec![0x45, 0x67];
    command.extend_from_slice(&command_id.to_be_bytes());
    command.extend_from_slice(&header_len.to_be_bytes());
    command.extend_from_slice(&data_len.to_be_bytes());
    command.extend_from_slice(&header);
    command.extend_from_slice(body);
    command.extend_from_slice(&[0x89, 0xAB]);
    for (index, byte) in command.iter_mut().enumerate() {
        *byte ^= key[index % key.len()];
    }

    let Ok(content_len) = u32::try_from(command.len()) else {
        panic!("command too long");
    };
    let mut segment = 0x51CE_4E5A_u32.to_le_bytes().to_vec();
    segment.extend_from_slice(&[0; 4]);
    segment.extend_from_slice(&[81, 0]);
    segment.extend_from_slice(&1024_u16.to_le_bytes());
    segment.extend_from_slice(&0_u32.to_le_bytes());
    segment.extend_from_slice(&sequence.to_le_bytes());
    segment.extend_from_slice(&0_u32.to_le_bytes());
    segment.extend_from_slice(&content_len.to_le_bytes());
    segment.extend_from_slice(&[0; 4]);
    segment.extend_from_slice(&command);

    let Ok(total_len) = u16::try_from(20 + 8 + segment.len()) else {
        panic!("UDP frame too long");
    };
    let Ok(udp_len) = u16::try_from(8 + segment.len()) else {
        panic!("UDP payload too long");
    };
    let mut frame = Vec::new();
    frame.extend_from_slice(&[0; 6]);
    frame.extend_from_slice(&[0; 6]);
    frame.extend_from_slice(&[0x08, 0x00]);
    frame.extend_from_slice(&[0x45, 0x00]);
    frame.extend_from_slice(&total_len.to_be_bytes());
    frame.extend_from_slice(&[0, 0, 0x40, 0x00, 64, 17, 0, 0]);
    frame.extend_from_slice(&[127, 0, 0, 1]);
    frame.extend_from_slice(&[127, 0, 0, 1]);
    frame.extend_from_slice(&22_101_u16.to_be_bytes());
    frame.extend_from_slice(&50_000_u16.to_be_bytes());
    frame.extend_from_slice(&udp_len.to_be_bytes());
    frame.extend_from_slice(&[0, 0]);
    frame.extend_from_slice(&segment);
    frame
}

#[test]
fn compressed_7_3_login_and_moved_data_fields_sync() -> Result<(), Box<dyn std::error::Error>> {
    use rsa::{PublicKey, pkcs1::DecodeRsaPrivateKey};

    let keys = DispatchKeys::load(None)?;
    let Some((_, key)) = keys.keys().iter().max_by_key(|(version, _)| **version) else {
        panic!("内置密钥表为空");
    };
    let private = rsa::PrivateKey::from_pkcs1_pem(include_str!(
        "../../../../../vendor/auto-artifactarium/keys/private_key_4.pem"
    ))?;
    let encrypted = PublicKey::from(&private).pkcs1v15_encrypt(&123_456_789_u64.to_be_bytes())?;
    let token = message([
        bytes_field(5, b"900000002"),
        varint_field(9, 800_000_001),
        varint_field(11, 0),
        varint_field(14, 123_456_789),
        bytes_field(253, BASE64_STANDARD.encode(encrypted).as_bytes()),
        varint_field(551, 4),
    ]);

    let base = u64::from(800_000_001_u32) << 32;
    let mut items = vec![
        weapon(base + 1, 11101, 20, 1, 2),
        weapon(base + 2, 11301, 40, 2, 0),
        weapon(base + 3, 11302, 1, 0, 0),
        weapon(base + 4, 11303, 50, 3, 1),
        weapon(base + 5, 11501, 90, 6, 0),
    ];
    items.extend(materials(base + 100));
    let characters = [
        avatar(1001, 10_000_003, 1, 90, 6, 3, &[(10031, 9)]),
        avatar(1002, 10_000_014, 1, 70, 5, 1, &[(10060, 6)]),
        avatar(1003, 10_000_002, 2, 80, 5, 2, &[(10024, 6)]),
        avatar(1004, 10_000_006, 1, 50, 4, 0, &[(10041, 2)]),
    ];
    let achievements = complete_achievement_packet(
        47,
        11,
        29,
        &[
            (87_007, Some(1_725_000_000)),
            (82_003, None),
            (80_001, Some(1_600_000_000)),
            (84_512, None),
            (86_101, Some(1_700_000_000)),
            (83_009, None),
        ],
    );

    let mut pipeline = Pipeline::new(bundled_data()?, &keys);
    for (sequence, (command_id, body)) in [
        (105_u16, token),
        (37, item_packet(14, &items)),
        (23, avatar_packet(3, &characters)),
        (8, achievements),
    ]
    .into_iter()
    .enumerate()
    {
        let Ok(sequence) = u32::try_from(sequence) else {
            panic!("too many frames");
        };
        pipeline.receive_frame(stored_compressed_frame(sequence, key, command_id, &body))?;
    }

    assert_eq!(pipeline.uid(), Some(800_000_001));
    assert!(pipeline.decrypted() >= 4);
    assert!(pipeline.received().items);
    assert!(pipeline.received().characters);
    assert!(pipeline.received().achievements);
    let export = serde_json::to_value(pipeline.export())?;
    assert_eq!(export["weapons"].as_array().map(Vec::len), Some(5));
    assert_eq!(export["characters"].as_array().map(Vec::len), Some(3));
    let Some(achievements) = export["achievements"].as_array() else {
        panic!("missing achievements export");
    };
    assert_ne!(achievements.len(), 0);
    Ok(())
}
