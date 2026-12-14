//! Field-number-agnostic protobuf wire reader.
//!
//! Most of the reviewed messages are parsed with a schema, but login seed
//! discovery, capture recognition and achievement inference have to inspect
//! fields whose numbers are not part of any reviewed definition: the server
//! moves them between builds. Reading the wire format directly keeps those
//! heuristics independent of how a protobuf runtime stores unknown fields, so
//! the same code keeps working when the runtime underneath changes.

use std::fmt;

/// A decoded protobuf field value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    /// Varint value (wire type 0).
    Varint(u64),
    /// Little-endian 64-bit value (wire type 1).
    Fixed64(u64),
    /// Length-delimited payload (wire type 2).
    LengthDelimited(&'a [u8]),
    /// Little-endian 32-bit value (wire type 5).
    Fixed32(u32),
}

/// One field read from a protobuf message body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field<'a> {
    /// Field number from the field tag.
    pub number: u32,
    /// Decoded field value.
    pub value: Value<'a>,
}

/// Error returned when the input is not a complete protobuf message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Malformed;

impl fmt::Display for Malformed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("malformed protobuf wire data")
    }
}

impl std::error::Error for Malformed {}

/// Maximum nested group depth, matching the default parsing recursion limit.
const MAX_GROUP_DEPTH: u32 = 100;

/// Reads every field of one protobuf message body.
///
/// Duplicate field numbers are preserved in wire order. Groups are skipped
/// instead of surfaced as values, which is what generated messages do when
/// they keep unknown fields.
pub fn fields(bytes: &[u8]) -> Result<Vec<Field<'_>>, Malformed> {
    let mut reader = Reader { bytes, position: 0 };
    let mut fields = Vec::new();
    while reader.position < bytes.len() {
        if let Some(field) = reader.field()? {
            fields.push(field);
        }
    }
    Ok(fields)
}

struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn remaining(&self) -> &'a [u8] {
        &self.bytes[self.position..]
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], Malformed> {
        let end = self.position.checked_add(length).ok_or(Malformed)?;
        let bytes = self.bytes.get(self.position..end).ok_or(Malformed)?;
        self.position = end;
        Ok(bytes)
    }

    fn fixed32(&mut self) -> Result<u32, Malformed> {
        let bytes: [u8; 4] = self.take(4)?.try_into().map_err(|_| Malformed)?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn fixed64(&mut self) -> Result<u64, Malformed> {
        let bytes: [u8; 8] = self.take(8)?.try_into().map_err(|_| Malformed)?;
        Ok(u64::from_le_bytes(bytes))
    }

    fn varint32(&mut self) -> Result<u32, Malformed> {
        u32::try_from(self.varint64()?).map_err(|_| Malformed)
    }

    fn varint64(&mut self) -> Result<u64, Malformed> {
        let mut value = 0u64;
        for index in 0..10 {
            let byte = *self.remaining().first().ok_or(Malformed)?;
            self.position += 1;
            if index == 9 && (byte & 0x7f) > 1 {
                return Err(Malformed);
            }
            value |= u64::from(byte & 0x7f) << (index * 7);
            if byte < 0x80 {
                return Ok(value);
            }
        }
        Err(Malformed)
    }

    fn field(&mut self) -> Result<Option<Field<'a>>, Malformed> {
        let tag = self.varint32()?;
        let wire_type = tag & 0b111;
        let number = tag >> 3;
        if number == 0 || wire_type > 5 {
            return Err(Malformed);
        }
        let value = match wire_type {
            0 => Value::Varint(self.varint64()?),
            1 => Value::Fixed64(self.fixed64()?),
            2 => {
                let length = usize::try_from(self.varint32()?).map_err(|_| Malformed)?;
                Value::LengthDelimited(self.take(length)?)
            }
            3 => {
                self.skip_group(1)?;
                return Ok(None);
            }
            4 => return Err(Malformed),
            _ => Value::Fixed32(self.fixed32()?),
        };
        Ok(Some(Field { number, value }))
    }

    /// Skips a group body up to its end-group tag.
    fn skip_group(&mut self, depth: u32) -> Result<(), Malformed> {
        if depth > MAX_GROUP_DEPTH {
            return Err(Malformed);
        }
        loop {
            let tag = self.varint32()?;
            let wire_type = tag & 0b111;
            if wire_type == 4 {
                return Ok(());
            }
            if tag >> 3 == 0 || wire_type > 5 {
                return Err(Malformed);
            }
            match wire_type {
                0 => {
                    self.varint64()?;
                }
                1 => {
                    self.take(8)?;
                }
                2 => {
                    let length = usize::try_from(self.varint32()?).map_err(|_| Malformed)?;
                    self.take(length)?;
                }
                3 => self.skip_group(depth + 1)?,
                _ => {
                    self.take(4)?;
                }
            }
        }
    }
}
