use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::*;

const GENERATED_AT: &str = "2026-12-10T00:00:00Z";

fn meta() -> DocumentMeta {
    DocumentMeta {
        game_version: "7.2".to_owned(),
        source_revision: "8e5badd60b5d894284ccc927a56c9683529d2592".to_owned(),
        generated_at: GENERATED_AT.to_owned(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackSample {
    counts: BTreeMap<String, u32>,
    characters: Vec<SampleCharacter>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SampleCharacter {
    id: u32,
    name: String,
    good_key: String,
}

fn sample_pack() -> GamePack<PackSample> {
    GamePack::new(
        meta(),
        PackSample {
            counts: BTreeMap::from([("characters".to_owned(), 1)]),
            characters: vec![SampleCharacter {
                id: 10_000_002,
                name: "神里绫华".to_owned(),
                good_key: "KamisatoAyaka".to_owned(),
            }],
        },
    )
}

fn sample_tables() -> GameDataTables {
    GameDataTables {
        characters: BTreeMap::from([(
            TableId::new(10_000_002),
            CharacterRow {
                key: "KamisatoAyaka".to_owned(),
                name: "神里绫华".to_owned(),
            },
        )]),
        skills: BTreeMap::from([
            (TableId::new(10_011), SkillKind::Auto),
            (TableId::new(11_022), SkillKind::Skill),
        ]),
        weapons: BTreeMap::from([(
            TableId::new(11_201),
            WeaponRow {
                key: "SilverSword".to_owned(),
                name: "银剑".to_owned(),
                rarity: 2,
            },
        )]),
        artifacts: BTreeMap::from([(
            TableId::new(20_412),
            ArtifactRow {
                set: "DeepwoodMemories".to_owned(),
                set_name: "深林的记忆".to_owned(),
                slot: "goblet".to_owned(),
                rarity: 4,
            },
        )]),
        main_props: BTreeMap::from([(TableId::new(14_001), "hp_".to_owned())]),
        sub_affixes: BTreeMap::from([(
            TableId::new(101_021),
            SubAffixRow {
                property: "hp".to_owned(),
                value: 23.9,
            },
        )]),
        materials: BTreeMap::from([(TableId::new(104_300), "Mora".to_owned())]),
    }
}

fn sample_table() -> GameDataTable {
    GameDataTable::new(meta(), sample_tables())
}

/// Wraps one JSON object with its trailing checksum member.
fn seal(payload: &str) -> Vec<u8> {
    assert!(payload.ends_with('}'), "payload must be a JSON object");
    let checksum = checksum_hex(payload.as_bytes());
    let mut document = payload[..payload.len() - 1].to_owned();
    document.push_str(",\"checksum\":\"");
    document.push_str(&checksum);
    document.push_str("\"}");
    document.into_bytes()
}

#[test]
fn checksum_hex_matches_standard_sha256_vectors() {
    assert_eq!(
        checksum_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        checksum_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn pack_round_trips_through_plain_json() {
    let pack = sample_pack();
    let bytes = pack.to_bytes().expect("encode pack");
    let text = std::str::from_utf8(&bytes).expect("UTF-8 document");

    assert!(text.starts_with("{\"format\":\"genshin-go-encyclopedia\",\"version\":3,"));
    assert!(text.contains("\"gameVersion\":\"7.2\""));
    assert!(text.ends_with("\"}"));
    assert_eq!(text.matches("\"checksum\":").count(), 1);

    let decoded = GamePack::<PackSample>::from_bytes(&bytes).expect("decode pack");
    assert_eq!(decoded, pack);
}

#[test]
fn pack_round_trips_through_raw_deflate() {
    let pack = sample_pack();
    let blob = pack.to_deflated_bytes().expect("compress pack");

    assert_ne!(blob.first(), Some(&b'{'));

    let decoded = GamePack::<PackSample>::from_deflated_bytes(&blob).expect("inflate pack");
    assert_eq!(decoded, pack);
}

#[test]
fn data_table_round_trips_all_seven_sections() {
    let table = sample_table();
    let bytes = table.to_bytes().expect("encode table");
    let text = std::str::from_utf8(&bytes).expect("UTF-8 document");

    let sections = [
        "characters",
        "skills",
        "weapons",
        "artifacts",
        "mainProps",
        "subAffixes",
        "materials",
    ];
    let mut previous = 0;
    for section in sections {
        let marker = format!("\"{section}\":");
        let index = text.find(&marker).expect("section present");
        assert!(index >= previous, "{section} is out of order");
        previous = index;
    }

    let decoded = GameDataTable::from_bytes(&bytes).expect("decode table");
    assert_eq!(decoded, table);

    let blob = table.to_deflated_bytes().expect("compress table");
    let inflated = GameDataTable::from_deflated_bytes(&blob).expect("inflate table");
    assert_eq!(inflated, table);
}

#[test]
fn pack_rejects_unsupported_version() {
    let payload = format!(
        r#"{{"format":"genshin-go-encyclopedia","version":2,"gameVersion":"7.2","sourceRevision":"rev","generatedAt":"{GENERATED_AT}","counts":{{}},"characters":[]}}"#
    );

    let error = GamePack::<PackSample>::from_bytes(&seal(&payload)).expect_err("version 2 pack");
    assert!(matches!(
        error,
        DataError::UnsupportedVersion {
            kind: DocumentKind::Pack,
            expected: 3,
            actual: 2,
        }
    ));
}

#[test]
fn data_table_rejects_unsupported_version() {
    let payload = format!(
        r#"{{"format":"genshin-go-game-data","version":1,"gameVersion":"7.2","sourceRevision":"rev","generatedAt":"{GENERATED_AT}","characters":{{}},"skills":{{}},"weapons":{{}},"artifacts":{{}},"mainProps":{{}},"subAffixes":{{}},"materials":{{}}}}"#
    );

    let error = GameDataTable::from_bytes(&seal(&payload)).expect_err("version 1 table");
    assert!(matches!(
        error,
        DataError::UnsupportedVersion {
            kind: DocumentKind::GameData,
            expected: 2,
            actual: 1,
        }
    ));
}

#[test]
fn rejects_checksum_mismatch() {
    let mut bytes = sample_pack().to_bytes().expect("encode pack");
    let position = bytes
        .windows(3)
        .position(|window| window == b"7.2")
        .expect("game version in document");
    bytes[position + 2] = b'3';

    let error = GamePack::<PackSample>::from_bytes(&bytes).expect_err("stale checksum");
    assert!(matches!(error, DataError::ChecksumMismatch { .. }));
}

#[test]
fn rejects_corrupt_deflate_stream() {
    let error = GamePack::<PackSample>::from_deflated_bytes(&[0xff; 8]).expect_err("bad deflate");
    assert!(matches!(error, DataError::InvalidDeflate { .. }));
}

#[test]
fn pack_rejects_missing_required_field() {
    let payload = format!(
        r#"{{"format":"genshin-go-encyclopedia","version":3,"sourceRevision":"rev","generatedAt":"{GENERATED_AT}","counts":{{}},"characters":[]}}"#
    );

    let error =
        GamePack::<PackSample>::from_bytes(&seal(&payload)).expect_err("missing gameVersion");
    assert!(matches!(error, DataError::MissingField { field } if field == "gameVersion"));
}

#[test]
fn data_table_rejects_missing_required_field() {
    let payload = format!(
        r#"{{"format":"genshin-go-game-data","version":2,"gameVersion":"7.2","sourceRevision":"rev","generatedAt":"{GENERATED_AT}","characters":{{}},"weapons":{{}},"artifacts":{{}},"mainProps":{{}},"subAffixes":{{}},"materials":{{}}}}"#
    );

    let error = GameDataTable::from_bytes(&seal(&payload)).expect_err("missing skills");
    assert!(matches!(error, DataError::MissingField { field } if field == "skills"));
}

#[test]
fn rejects_missing_trailing_checksum() {
    let document = br#"{"format":"genshin-go-encyclopedia","version":3}"#;
    let error = GamePack::<PackSample>::from_bytes(document).expect_err("no checksum");
    assert!(matches!(error, DataError::MissingChecksum));
}

#[test]
fn rejects_malformed_trailing_checksum() {
    let document = br#"{"format":"genshin-go-encyclopedia","version":3,"checksum":"abc"}"#;
    let error = GamePack::<PackSample>::from_bytes(document).expect_err("short checksum");
    assert!(matches!(error, DataError::MalformedChecksum));
}

#[test]
fn rejects_wrong_document_format() {
    let payload = format!(
        r#"{{"format":"genshin-go-game-data","version":2,"gameVersion":"7.2","sourceRevision":"rev","generatedAt":"{GENERATED_AT}","counts":{{}},"characters":[]}}"#
    );

    let error = GamePack::<PackSample>::from_bytes(&seal(&payload)).expect_err("table as pack");
    assert!(matches!(
        error,
        DataError::FormatMismatch {
            expected: DocumentKind::Pack,
            actual,
        } if actual == "genshin-go-game-data"
    ));
}

#[test]
fn rejects_unknown_format_tag() {
    let payload = format!(
        r#"{{"format":"genshin-go-unknown","version":3,"gameVersion":"7.2","sourceRevision":"rev","generatedAt":"{GENERATED_AT}","counts":{{}},"characters":[]}}"#
    );

    let error = GamePack::<PackSample>::from_bytes(&seal(&payload)).expect_err("unknown format");
    assert!(matches!(
        error,
        DataError::UnknownEnumValue { kind, value }
            if kind == "documentFormat" && value == "genshin-go-unknown"
    ));
}

#[test]
fn rejects_invalid_json_payload() {
    let checksum = "0".repeat(CHECKSUM_HEX_BYTES);
    let document = format!("{{\"format\":{},\"checksum\":\"{checksum}\"}}", "not-json");
    let error = GamePack::<PackSample>::from_bytes(document.as_bytes()).expect_err("invalid JSON");
    assert!(matches!(error, DataError::InvalidJson { .. }));
}
