//! Golden protobuf vectors extracted from the capture fixtures.
//!
//! The vectors are raw command headers and bodies, written once from the
//! checked-in fixtures. They are the cross-runtime reference for login seed
//! discovery, capture recognition and UID extraction: decoding them must keep
//! producing the same fields after the protobuf runtime changes.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use auto_artifactarium::{
    GamePacket, GameSniffer,
    r#gen::protos::{
        AvatarInfo, Item, PacketHead, equip::Detail as EquipDetail, item::Detail as ItemDetail,
    },
    wire::{self, Field, Value},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use prost::Message;
use serde::Deserialize;

use crate::capture::game_data::GameData;
use crate::capture::login_keys::DispatchKeys;

const LOGIN_FIXTURE: &str = include_str!("testdata/login_handshake.json");
const CAPTURE_FIXTURE: &str = include_str!("testdata/recorded_inventory.json");
const BUNDLED: &[u8] = include_bytes!("../../../../assets/game-data-v2.json");

const LOGIN_HEADER: &[u8] = include_bytes!("testdata/golden/login_header.bin");
const LOGIN_TOKEN: &[u8] = include_bytes!("testdata/golden/login_token_rsp.bin");
const ITEM_WEAPONS: &[u8] = include_bytes!("testdata/golden/recorded_item_weapons.bin");
const ITEM_ARTIFACTS: &[u8] = include_bytes!("testdata/golden/recorded_item_artifacts.bin");
const ROSTER: &[u8] = include_bytes!("testdata/golden/recorded_roster.bin");
const ACHIEVEMENTS: &[u8] = include_bytes!("testdata/golden/recorded_achievements.bin");
const PLAYER_DATA: &[u8] = include_bytes!("testdata/golden/recorded_player_data.bin");

#[derive(Deserialize)]
struct Fixture {
    version: u16,
    frames: Vec<String>,
}

struct Command {
    header: Vec<u8>,
    data: Vec<u8>,
}

fn wire_fields(bytes: &[u8]) -> Vec<Field<'_>> {
    match wire::fields(bytes) {
        Ok(fields) => fields,
        Err(error) => panic!("golden vector is not valid protobuf: {error}"),
    }
}

/// Returns the length-delimited payloads stored under `number`, in wire order.
fn blobs(bytes: &[u8], number: u32) -> Vec<&[u8]> {
    wire_fields(bytes)
        .into_iter()
        .filter_map(|field| match field.value {
            Value::LengthDelimited(value) if field.number == number => Some(value),
            _ => None,
        })
        .collect()
}

fn items(bytes: &[u8]) -> Vec<Item> {
    blobs(bytes, 37)
        .into_iter()
        .map(|blob| match Item::decode(blob) {
            Ok(item) => item,
            Err(error) => panic!("golden item does not decode: {error}"),
        })
        .collect()
}

fn avatars(bytes: &[u8]) -> Vec<AvatarInfo> {
    blobs(bytes, 23)
        .into_iter()
        .map(|blob| match AvatarInfo::decode(blob) {
            Ok(avatar) => avatar,
            Err(error) => panic!("golden avatar does not decode: {error}"),
        })
        .collect()
}

fn achievement_record(bytes: &[u8]) -> BTreeMap<u32, u64> {
    wire_fields(bytes)
        .into_iter()
        .filter_map(|field| match field.value {
            Value::Varint(value) => Some((field.number, value)),
            _ => None,
        })
        .collect()
}

fn fixture(json: &str) -> Result<Fixture, Box<dyn std::error::Error>> {
    Ok(serde_json::from_str(json)?)
}

fn replay(json: &str) -> Result<Vec<Command>, Box<dyn std::error::Error>> {
    let fixture = fixture(json)?;
    let keys = DispatchKeys::load(None)?;
    assert!(keys.keys().contains_key(&fixture.version));
    let mut sniffer = GameSniffer::new().set_initial_keys(keys.keys().clone());
    let mut commands = Vec::new();
    for frame in fixture.frames {
        let frame = BASE64_STANDARD.decode(frame.as_bytes())?;
        if let Some(GamePacket::Commands(decoded)) = sniffer.receive_packet(frame) {
            commands.extend(decoded.into_iter().map(|command| Command {
                header: command.proto_header,
                data: command.proto_data,
            }));
        }
    }
    Ok(commands)
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    fs::write(path, bytes)?;
    Ok(())
}

#[test]
#[ignore = "writes the committed golden vectors; run only when the capture fixtures change"]
fn regenerate_golden_vectors() -> Result<(), Box<dyn std::error::Error>> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("capture")
        .join("testdata")
        .join("golden");
    fs::create_dir_all(&directory)?;

    let login = replay(LOGIN_FIXTURE)?;
    let login = login.first().ok_or("login fixture has no command")?;
    write(&directory.join("login_header.bin"), &login.header)?;
    write(&directory.join("login_token_rsp.bin"), &login.data)?;

    let capture = replay(CAPTURE_FIXTURE)?;
    let names = [
        "login_token_rsp.bin",
        "recorded_item_weapons.bin",
        "recorded_item_artifacts.bin",
        "recorded_roster.bin",
        "recorded_achievements.bin",
        "recorded_player_data.bin",
    ];
    for (name, command) in names.iter().zip(&capture) {
        write(&directory.join(name), &command.data)?;
    }
    Ok(())
}

#[test]
fn login_header_vector_decodes_the_sent_time() -> Result<(), Box<dyn std::error::Error>> {
    let header = PacketHead::decode(LOGIN_HEADER)?;
    assert_eq!(header.sent_ms, 1_700_000_000_000);
    Ok(())
}

#[test]
fn login_token_vector_carries_the_reviewed_fields() {
    let fields = wire_fields(LOGIN_TOKEN);
    let value = |number: u32| {
        fields
            .iter()
            .find(|field| field.number == number)
            .map(|field| field.value)
    };
    assert_eq!(value(9), Some(Value::Varint(800_000_001)));
    assert_eq!(value(14), Some(Value::Varint(0)));
    assert_eq!(value(440), Some(Value::Varint(4)));
    let Some(Value::LengthDelimited(seed)) = value(477) else {
        panic!("login token has no seed field");
    };
    let seed = match BASE64_STANDARD.decode(seed) {
        Ok(seed) => seed,
        Err(error) => panic!("login seed is not base64: {error}"),
    };
    assert_eq!(seed.len(), 256);
    assert!(GameSniffer::new().verify_login_seed(4, &seed));
    assert_eq!(
        GameSniffer::new().discover_login_seeds(LOGIN_TOKEN),
        Some(vec![123_456_789])
    );
}

#[test]
fn recorded_item_vectors_decode_to_the_same_inventory() {
    let base = u64::from(800_000_001_u32) << 32;

    let weapons = items(ITEM_WEAPONS);
    assert_eq!(weapons.len(), 10);
    let Some(ItemDetail::Equip(equip)) = weapons[0].detail.as_ref() else {
        panic!("first item is not equipment");
    };
    let Some(EquipDetail::Weapon(weapon)) = equip.detail.as_ref() else {
        panic!("first item is not a weapon");
    };
    assert_eq!(weapons[0].item_id, 11101);
    assert_eq!(weapons[0].guid, base + 1);
    assert!(equip.is_locked);
    assert_eq!(weapon.level, 20);
    assert_eq!(weapon.promote_level, 1);
    assert_eq!(weapon.affix_map.get(&1), Some(&2));

    let counts = [100_000, 12, 8, 5, 3];
    for (item, count) in weapons[5..].iter().zip(counts) {
        let Some(ItemDetail::Material(material)) = item.detail.as_ref() else {
            panic!("material item {} has no material detail", item.item_id);
        };
        assert_eq!(material.count, count);
    }
    assert_eq!(weapons[5].item_id, 202);
    assert_eq!(weapons[6].item_id, 112_014);
    assert_eq!(weapons[9].guid, base + 105);

    let artifacts = items(ITEM_ARTIFACTS);
    assert_eq!(artifacts.len(), 10);
    let Some(ItemDetail::Equip(equip)) = artifacts[0].detail.as_ref() else {
        panic!("first artifact item is not equipment");
    };
    let Some(EquipDetail::Reliquary(reliquary)) = equip.detail.as_ref() else {
        panic!("first artifact item is not a reliquary");
    };
    assert_eq!(artifacts[0].item_id, 20412);
    assert!(equip.is_locked);
    assert_eq!(reliquary.level, 5);
    let data = match GameData::parse(BUNDLED) {
        Ok(data) => data,
        Err(error) => panic!("bundled game data does not parse: {error}"),
    };
    let mut resolver = data.resolver();
    assert_eq!(resolver.main_prop(reliquary.main_prop_id), Some("hp_"));
    assert_eq!(
        reliquary.append_prop_id_list,
        vec![101_031, 101_032, 101_031]
    );
    assert_eq!(reliquary.unactivated_prop_id_list, vec![101_051]);

    let counts = [5_000, 2, 1, 1, 1];
    for (item, count) in artifacts[5..].iter().zip(counts) {
        let Some(ItemDetail::Material(material)) = item.detail.as_ref() else {
            panic!("material item {} has no material detail", item.item_id);
        };
        assert_eq!(material.count, count);
    }
}

#[test]
fn recorded_roster_vector_decodes_to_the_same_characters() {
    let base = u64::from(800_000_001_u32) << 32;
    let roster = avatars(ROSTER);
    assert_eq!(roster.len(), 4);

    let jean = &roster[0];
    assert_eq!(jean.avatar_id, 10_000_003);
    assert_eq!(jean.guid, base + 1001);
    assert_eq!(jean.avatar_type, 1);
    assert_eq!(jean.prop_map.get(&4001).map(|prop| prop.val), Some(90));
    assert_eq!(jean.prop_map.get(&1002).map(|prop| prop.val), Some(6));
    assert_eq!(jean.talent_id_list, vec![0, 1, 2]);
    assert_eq!(jean.skill_level_map.get(&10_031), Some(&9));
    assert_eq!(jean.skill_level_map.get(&10_034), Some(&7));
    assert_eq!(jean.equip_guid_list, vec![base + 1, base + 11]);

    assert_eq!(roster[1].avatar_id, 10_000_014);
    assert_eq!(roster[1].prop_map.get(&4001).map(|prop| prop.val), Some(70));
    assert_eq!(roster[2].avatar_id, 10_000_002);
    assert_eq!(roster[2].avatar_type, 2);
    assert_eq!(roster[3].avatar_id, 10_000_006);
    assert_eq!(roster[3].skill_level_map.get(&10_041), Some(&2));
}

#[test]
fn recorded_achievement_vector_decodes_to_the_same_records() {
    let records = blobs(ACHIEVEMENTS, 91);
    assert_eq!(records.len(), 6);
    assert_eq!(
        achievement_record(records[0]),
        BTreeMap::from([(2, 2), (37, 80_001), (61, 0), (83, 1_600_000_000)])
    );
    assert_eq!(
        achievement_record(records[1]),
        BTreeMap::from([(2, 2), (37, 82_003), (61, 1), (83, 1_725_000_000)])
    );
    assert_eq!(
        achievement_record(records[2]),
        BTreeMap::from([(2, 2), (37, 84_512), (61, 2)])
    );
    assert_eq!(
        achievement_record(records[3]),
        BTreeMap::from([(2, 2), (37, 86_101), (61, 3), (83, 1_700_000_000)])
    );
    assert_eq!(
        achievement_record(records[4]),
        BTreeMap::from([(2, 2), (37, 87_007), (61, 4)])
    );
    assert_eq!(
        achievement_record(records[5]),
        BTreeMap::from([(2, 2), (37, 83_009), (61, 5)])
    );
}

#[test]
fn recorded_player_data_vector_carries_the_synthetic_primogem_property() {
    let fields = wire_fields(PLAYER_DATA);
    let nickname = fields
        .iter()
        .find(|field| field.number == 1)
        .and_then(|field| match field.value {
            Value::LengthDelimited(bytes) => std::str::from_utf8(bytes).ok(),
            _ => None,
        });
    assert_eq!(nickname, Some("SyntheticTraveler"));
    let entries: Vec<BTreeMap<u32, u64>> = blobs(PLAYER_DATA, 6)
        .into_iter()
        .filter_map(|blob| {
            let fields = wire_fields(blob);
            let mut key: Option<u32> = None;
            let mut value: Option<u64> = None;
            for field in fields {
                match field.value {
                    Value::Varint(raw) if field.number == 1 => {
                        key = u32::try_from(raw).ok();
                    }
                    Value::LengthDelimited(bytes) => {
                        let value_fields = wire_fields(bytes);
                        value = value_fields
                            .iter()
                            .find(|field| field.number == 4)
                            .and_then(|field| match field.value {
                                Value::Varint(raw) => Some(raw),
                                _ => None,
                            });
                    }
                    _ => {}
                }
            }
            Some(BTreeMap::from([(key?, value?)]))
        })
        .collect();
    assert!(
        entries
            .iter()
            .any(|entry| entry.get(&10_015) == Some(&19_200))
    );
}
