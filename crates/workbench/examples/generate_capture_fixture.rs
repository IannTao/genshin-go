//! Regenerates the synthetic capture fixture used by `capture::pipeline`.
//!
//! Run with `cargo run --example generate_capture_fixture`.
//!
//! The fixture replays a login handshake followed by item, character, and
//! achievement commands. Data commands deliberately use rotating command IDs
//! and outer field numbers so the pipeline cannot rely on either.

use std::{collections::BTreeMap, fs, path::Path};

use auto_artifactarium::r#gen::protos::{
    AvatarInfo, Equip, Item, Material, PropValue, Reliquary, Unk, Weapon as ProtoWeapon,
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use protobuf::{CodedOutputStream, Message};
use rsa::{PublicKey, pkcs1::DecodeRsaPrivateKey};
use serde_json::json;

const KEY_BYTES: usize = 4096;
const CONV: u32 = 0x51ce_4e5a;
const UID: u64 = 800_000_001;

fn token_body(
    uid: u64,
    retcode: u32,
    key_id: u32,
    seed: u64,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pem = fs::read_to_string(
        root.join("vendor")
            .join("auto-artifactarium")
            .join("keys")
            .join("private_key_4.pem"),
    )?;
    let private = rsa::PrivateKey::from_pkcs1_pem(&pem)?;
    let encrypted = PublicKey::from(&private).pkcs1v15_encrypt(&seed.to_be_bytes())?;

    let mut body = Vec::new();
    let mut output = CodedOutputStream::vec(&mut body);
    output.write_string(5, "900000002")?;
    output.write_uint64(9, uid)?;
    output.write_uint32(14, retcode)?;
    output.write_uint32(440, key_id)?;
    output.write_bytes(477, BASE64_STANDARD.encode(encrypted).as_bytes())?;
    output.flush()?;
    drop(output);
    Ok(body)
}

fn command(command_id: u16, proto_header: &[u8], proto_data: &[u8]) -> Vec<u8> {
    let Ok(header_len) = u16::try_from(proto_header.len()) else {
        panic!("protobuf header too long");
    };
    let Ok(data_len) = u32::try_from(proto_data.len()) else {
        panic!("protobuf body too long");
    };
    let mut bytes = vec![0x45, 0x67];
    bytes.extend_from_slice(&command_id.to_be_bytes());
    bytes.extend_from_slice(&header_len.to_be_bytes());
    bytes.extend_from_slice(&data_len.to_be_bytes());
    bytes.extend_from_slice(proto_header);
    bytes.extend_from_slice(proto_data);
    bytes.extend_from_slice(&[0x89, 0xAB]);
    bytes
}

fn udp_frame(payload: &[u8], incoming: bool) -> Vec<u8> {
    let (source, destination) = if incoming {
        (22101_u16, 50000_u16)
    } else {
        (50000_u16, 22101_u16)
    };
    let mut frame = Vec::new();
    let Ok(()) = etherparse::PacketBuilder::ethernet2([0; 6], [0; 6])
        .ipv4([127, 0, 0, 1], [127, 0, 0, 1], 64)
        .udp(source, destination)
        .write(&mut frame, payload)
    else {
        panic!("could not build Ethernet frame");
    };
    frame
}

fn control_frame(code: u32, conv: Option<u32>, incoming: bool) -> Vec<u8> {
    let mut payload = code.to_be_bytes().to_vec();
    if let Some(conv) = conv {
        payload.extend_from_slice(&conv.to_be_bytes());
    }
    udp_frame(&payload, incoming)
}

fn kcp_frame(sequence: u32, command: &[u8]) -> Vec<u8> {
    let mut segment = CONV.to_le_bytes().to_vec();
    segment.extend_from_slice(&[0; 4]);
    segment.extend_from_slice(&[81, 0, 0, 4]);
    segment.extend_from_slice(&0u32.to_le_bytes());
    segment.extend_from_slice(&sequence.to_le_bytes());
    segment.extend_from_slice(&0u32.to_le_bytes());
    let Ok(command_len) = u32::try_from(command.len()) else {
        panic!("command too long");
    };
    segment.extend_from_slice(&command_len.to_le_bytes());
    segment.extend_from_slice(&[0; 4]);
    segment.extend_from_slice(command);
    udp_frame(&segment, true)
}

fn weapon(guid: u64, item_id: u32, level: u32, promote_level: u32, affix: u32, lock: bool) -> Item {
    let mut weapon = ProtoWeapon::new();
    weapon.level = level;
    weapon.promote_level = promote_level;
    weapon.affix_map.insert(1, affix);
    let mut equip = Equip::new();
    equip.is_locked = lock;
    equip.set_weapon(weapon);
    item(guid, item_id, equip)
}

fn artifact(
    guid: u64,
    item_id: u32,
    level: u32,
    main_prop_id: u32,
    append: &[u32],
    unactivated: &[u32],
    lock: bool,
) -> Item {
    let mut reliquary = Reliquary::new();
    reliquary.level = level;
    reliquary.main_prop_id = main_prop_id;
    reliquary.append_prop_id_list = append.to_vec();
    reliquary.unactivated_prop_id_list = unactivated.to_vec();
    let mut equip = Equip::new();
    equip.is_locked = lock;
    equip.set_reliquary(reliquary);
    item(guid, item_id, equip)
}

fn item(guid: u64, item_id: u32, equip: Equip) -> Item {
    let mut item = Item::new();
    item.item_id = item_id;
    item.guid = guid;
    item.set_equip(equip);
    item
}

fn material(guid: u64, item_id: u32, count: u32) -> Item {
    let mut item = Item::new();
    item.item_id = item_id;
    item.guid = guid;
    let mut detail = Material::new();
    detail.count = count;
    item.set_material(detail);
    item
}

fn serialized(message: &impl Message) -> Vec<u8> {
    let Ok(bytes) = message.write_to_bytes() else {
        panic!("fixture protobuf serialization failed");
    };
    bytes
}

fn packet(field: u32, entries: &[Item]) -> Vec<u8> {
    let mut outer = Unk::new();
    for entry in entries {
        outer
            .mut_unknown_fields()
            .add_length_delimited(field, serialized(entry));
    }
    serialized(&outer)
}

#[expect(
    clippy::too_many_arguments,
    reason = "fixture helper mirrors one avatar record"
)]
fn avatar(
    guid: u64,
    avatar_id: u32,
    avatar_type: u32,
    level: i64,
    ascension: i64,
    constellations: usize,
    skills: &[(u32, u32)],
    equipment: &[u64],
) -> AvatarInfo {
    let mut avatar = AvatarInfo::new();
    avatar.avatar_id = avatar_id;
    avatar.guid = guid;
    avatar.avatar_type = avatar_type;
    let mut level_value = PropValue::new();
    level_value.val = level;
    avatar.prop_map.insert(4001, level_value);
    let mut ascension_value = PropValue::new();
    ascension_value.val = ascension;
    avatar.prop_map.insert(1002, ascension_value);
    avatar.talent_id_list = (0..constellations)
        .map(|id| u32::try_from(id).unwrap_or_default())
        .collect();
    for &(id, level) in skills {
        avatar.skill_level_map.insert(id, level);
    }
    avatar.equip_guid_list = equipment.to_vec();
    avatar
}

fn avatar_packet(entries: &[AvatarInfo]) -> Vec<u8> {
    let mut outer = Unk::new();
    for entry in entries {
        outer
            .mut_unknown_fields()
            .add_length_delimited(23, serialized(entry));
    }
    serialized(&outer)
}

fn achievement_packet(records: &[(u32, Option<u64>)]) -> Vec<u8> {
    let mut outer = Unk::new();
    for (index, &(id, timestamp)) in records.iter().enumerate() {
        let mut record = Unk::new();
        record.mut_unknown_fields().add_varint(2, 2);
        record.mut_unknown_fields().add_varint(37, u64::from(id));
        record
            .mut_unknown_fields()
            .add_varint(61, u64::try_from(index).unwrap_or_default());
        if let Some(timestamp) = timestamp {
            record.mut_unknown_fields().add_varint(83, timestamp);
        }
        outer
            .mut_unknown_fields()
            .add_length_delimited(91, serialized(&record));
    }
    serialized(&outer)
}

fn encrypted(command: Vec<u8>, key: &[u8]) -> Vec<u8> {
    command
        .into_iter()
        .enumerate()
        .map(|(index, byte)| byte ^ key[index % key.len()])
        .collect()
}

#[expect(
    clippy::too_many_lines,
    reason = "fixture setup lists every recorded packet in one place"
)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let table: BTreeMap<String, String> = serde_json::from_str(&fs::read_to_string(
        root.join("vendor")
            .join("auto-artifactarium")
            .join("keys")
            .join("gi.json"),
    )?)?;
    let Some((version, encoded)) = table
        .iter()
        .filter_map(|(version, key)| version.parse::<u16>().ok().map(|version| (version, key)))
        .max_by_key(|(version, _)| *version)
    else {
        return Err("dispatch key table is empty".into());
    };
    let key = BASE64_STANDARD.decode(encoded.as_bytes())?;
    if key.len() != KEY_BYTES {
        return Err("dispatch key must be 4096 bytes".into());
    }

    let base = UID << 32;
    let weapons = [
        weapon(base + 1, 11101, 20, 1, 2, true),
        weapon(base + 2, 11301, 40, 2, 0, false),
        weapon(base + 3, 11302, 1, 0, 0, false),
        weapon(base + 4, 11303, 50, 3, 1, false),
        weapon(base + 5, 11501, 90, 6, 0, false),
        material(base + 101, 202, 100_000),
        material(base + 102, 112_014, 12),
        material(base + 103, 112_015, 8),
        material(base + 104, 112_016, 5),
        material(base + 105, 112_017, 3),
    ];
    let artifacts = [
        artifact(
            base + 11,
            20412,
            5,
            15_002,
            &[101_031, 101_032, 101_031],
            &[101_051],
            true,
        ),
        artifact(base + 12, 20412, 1, 14_001, &[101_021, 101_022], &[], false),
        artifact(base + 13, 20412, 21, 15_009, &[], &[], false),
        artifact(base + 14, 20412, 3, 15_004, &[101_061, 101_062], &[], false),
        artifact(base + 15, 20412, 10, 15_006, &[101_091], &[], true),
        material(base + 111, 202, 5_000),
        material(base + 112, 112_014, 2),
        material(base + 113, 112_015, 1),
        material(base + 114, 112_016, 1),
        material(base + 115, 112_017, 1),
    ];
    let avatars = [
        avatar(
            base + 1001,
            10_000_003,
            1,
            90,
            6,
            3,
            &[(10031, 9), (10032, 8), (10034, 7)],
            &[base + 1, base + 11],
        ),
        avatar(
            base + 1002,
            10_000_014,
            1,
            70,
            5,
            1,
            &[(10060, 6), (10061, 4), (10062, 3)],
            &[],
        ),
        avatar(base + 1003, 10_000_002, 2, 80, 5, 2, &[(10024, 6)], &[]),
        avatar(base + 1004, 10_000_006, 1, 50, 4, 0, &[(10041, 2)], &[]),
    ];
    let achievements = [
        (80_001, Some(1_600_000_000)),
        (82_003, Some(1_725_000_000)),
        (84_512, None),
        (86_101, Some(1_700_000_000)),
        (87_007, None),
        (83_009, None),
    ];

    let mut header = Vec::new();
    let mut output = CodedOutputStream::vec(&mut header);
    output.write_uint64(6, 1_700_000_000_000)?;
    output.flush()?;
    drop(output);

    let login = encrypted(
        command(20_001, &header, &token_body(UID, 0, 4, 123_456_789)?),
        &key,
    );
    let item_a = encrypted(command(54_321, &[], &packet(37, &weapons)), &key);
    let item_b = encrypted(command(12_345, &[], &packet(37, &artifacts)), &key);
    let roster = encrypted(command(65_500, &[], &avatar_packet(&avatars)), &key);
    let achievements = encrypted(
        command(4_242, &[], &achievement_packet(&achievements)),
        &key,
    );

    let frames = [
        control_frame(0xFF, None, false),
        control_frame(0x145, Some(CONV), true),
        kcp_frame(0, &login),
        kcp_frame(1, &item_a),
        kcp_frame(2, &item_b),
        kcp_frame(3, &roster),
        kcp_frame(4, &achievements),
    ]
    .into_iter()
    .map(|frame| BASE64_STANDARD.encode(frame))
    .collect::<Vec<_>>();

    let document = json!({
        "description": "Synthetic built-in capture: login handshake, split item batches, roster, and achievements.",
        "version": version,
        "expected_uid": UID,
        "frames": frames,
    });
    fs::write(
        root.join("crates")
            .join("core")
            .join("src")
            .join("capture")
            .join("testdata")
            .join("recorded_inventory.json"),
        serde_json::to_string_pretty(&document)?,
    )?;
    Ok(())
}
