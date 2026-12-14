//! Raw protobuf byte helpers for the fixture generators.
//!
//! The fixtures are committed wire bytes, so the generators write fields
//! directly instead of depending on a particular protobuf runtime.

/// Encodes one varint.
pub(crate) fn varint(mut value: u64) -> Vec<u8> {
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

/// Encodes a varint field.
pub(crate) fn varint_field(number: u32, value: u64) -> Vec<u8> {
    let mut bytes = varint(u64::from(number) << 3);
    bytes.extend_from_slice(&varint(value));
    bytes
}

/// Encodes a length-delimited field.
pub(crate) fn bytes_field(number: u32, value: &[u8]) -> Vec<u8> {
    let mut bytes = varint((u64::from(number) << 3) | 2);
    bytes.extend_from_slice(&varint(u64::try_from(value.len()).unwrap_or_default()));
    bytes.extend_from_slice(value);
    bytes
}

/// Concatenates encoded fields into one message body.
pub(crate) fn message(fields: impl IntoIterator<Item = Vec<u8>>) -> Vec<u8> {
    fields.into_iter().flatten().collect()
}
