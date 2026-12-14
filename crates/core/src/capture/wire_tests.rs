//! Tests for the runtime-neutral protobuf wire reader.
//!
//! The capture heuristics read fields whose numbers change between builds, so
//! these tests cover the wire format itself instead of one reviewed schema.

use auto_artifactarium::wire::{self, Value};

use super::test_wire::{bytes_field, message, tag, varint_field};

fn fixed64_field(number: u32, value: u64) -> Vec<u8> {
    let mut bytes = tag(number, 1);
    bytes.extend_from_slice(&value.to_le_bytes());
    bytes
}

fn fixed32_field(number: u32, value: u32) -> Vec<u8> {
    let mut bytes = tag(number, 5);
    bytes.extend_from_slice(&value.to_le_bytes());
    bytes
}

fn parsed(bytes: &[u8]) -> Vec<wire::Field<'_>> {
    match wire::fields(bytes) {
        Ok(fields) => fields,
        Err(error) => panic!("valid wire data rejected: {error}"),
    }
}

#[test]
fn reads_every_wire_type_in_wire_order() {
    let input = message([
        varint_field(1, 1),
        varint_field(2, 300),
        bytes_field(3, b"abc"),
        fixed64_field(4, 0x1234),
        fixed32_field(5, 0x1234_5678),
        varint_field(1, 2),
    ]);
    assert_eq!(
        parsed(&input),
        vec![
            wire::Field {
                number: 1,
                value: Value::Varint(1)
            },
            wire::Field {
                number: 2,
                value: Value::Varint(300)
            },
            wire::Field {
                number: 3,
                value: Value::LengthDelimited(b"abc")
            },
            wire::Field {
                number: 4,
                value: Value::Fixed64(0x1234)
            },
            wire::Field {
                number: 5,
                value: Value::Fixed32(0x1234_5678)
            },
            wire::Field {
                number: 1,
                value: Value::Varint(2)
            },
        ]
    );
}

#[test]
fn accepts_an_empty_message_and_the_largest_varint() {
    assert_eq!(parsed(&[]), vec![]);
    let mut input = tag(1, 0);
    input.extend_from_slice(&[0xFF; 9]);
    input.push(0x01);
    assert_eq!(
        parsed(&input),
        vec![wire::Field {
            number: 1,
            value: Value::Varint(u64::MAX)
        }]
    );
}

#[test]
fn skips_groups_instead_of_surfacing_them() {
    let mut group = tag(3, 3);
    group.extend_from_slice(&varint_field(9, 1));
    group.extend_from_slice(&tag(4, 3));
    group.extend_from_slice(&bytes_field(8, b"nested"));
    group.extend_from_slice(&tag(4, 4));
    group.extend_from_slice(&tag(3, 4));
    let input = message([varint_field(1, 7), group, varint_field(2, 8)]);
    assert_eq!(
        parsed(&input),
        vec![
            wire::Field {
                number: 1,
                value: Value::Varint(7)
            },
            wire::Field {
                number: 2,
                value: Value::Varint(8)
            },
        ]
    );

    // An unterminated group is malformed.
    let unterminated = message([tag(3, 3), varint_field(9, 1)]);
    assert!(wire::fields(&unterminated).is_err());
}

#[test]
fn rejects_malformed_input() {
    let cases: Vec<Vec<u8>> = vec![
        // Field number zero.
        vec![0x00],
        // Wire types 6 and 7.
        vec![0b0000_1110],
        vec![0b0000_1111],
        // Truncated varint.
        vec![0x08, 0x80],
        // Varint that overflows 64 bits.
        vec![
            0x08, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x02,
        ],
        // Truncated fixed32, fixed64 and length-delimited bodies.
        {
            let mut bytes = tag(1, 5);
            bytes.extend_from_slice(&[0, 0, 0]);
            bytes
        },
        {
            let mut bytes = tag(1, 1);
            bytes.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
            bytes
        },
        {
            let mut bytes = tag(1, 2);
            bytes.extend_from_slice(&[5, b'a']);
            bytes
        },
        // Stray end-group tag.
        tag(1, 4),
    ];
    for case in cases {
        assert!(wire::fields(&case).is_err(), "accepted {case:02x?}");
    }
}

#[test]
fn scanner_reads_the_reviewed_token_layout() {
    // The reviewed token layout carries the UID, result code, key id and seed.
    let body = message([
        varint_field(9, 800_000_001),
        varint_field(14, 0),
        varint_field(440, 4),
        bytes_field(477, b"seed"),
    ]);
    let fields = parsed(&body);
    let numbers = fields.iter().map(|field| field.number).collect::<Vec<_>>();
    assert_eq!(numbers, vec![9, 14, 440, 477]);
}
