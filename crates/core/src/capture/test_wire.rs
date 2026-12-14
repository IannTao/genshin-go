//! Raw protobuf byte builders shared by capture tests.
//!
//! The capture heuristics read field numbers that no reviewed schema lists, so
//! their fixtures are written as raw wire bytes instead of through the
//! protobuf runtime under test. That keeps the vectors meaningful when the
//! runtime changes.

/// Encodes one varint.
pub(super) fn varint(mut value: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        let byte = u8::try_from(value & 0x7f).unwrap_or_default();
        value >>= 7;
        if value == 0 {
            bytes.push(byte);
            return bytes;
        }
        bytes.push(byte | 0x80);
    }
}

/// Encodes a field tag.
pub(super) fn tag(number: u32, wire_type: u8) -> Vec<u8> {
    assert!(wire_type <= 5, "invalid wire type {wire_type}");
    varint((u64::from(number) << 3) | u64::from(wire_type))
}

/// Encodes a varint field.
pub(super) fn varint_field(number: u32, value: u64) -> Vec<u8> {
    let mut bytes = tag(number, 0);
    bytes.extend_from_slice(&varint(value));
    bytes
}

/// Encodes a length-delimited field.
pub(super) fn bytes_field(number: u32, value: &[u8]) -> Vec<u8> {
    let mut bytes = tag(number, 2);
    bytes.extend_from_slice(&varint(u64::try_from(value.len()).unwrap_or_default()));
    bytes.extend_from_slice(value);
    bytes
}

/// Concatenates encoded fields into one message body.
pub(super) fn message(fields: impl IntoIterator<Item = Vec<u8>>) -> Vec<u8> {
    fields.into_iter().flatten().collect()
}
