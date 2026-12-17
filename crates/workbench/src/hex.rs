//! Lowercase hexadecimal encoding shared by digest call sites.

/// Encodes `bytes` as lowercase hexadecimal, two characters per byte.
#[must_use]
pub(crate) fn encode_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_bytes_as_fixed_width_lowercase_hex() {
        assert_eq!(encode_lower(&[0x00, 0x0f, 0xba, 0xff]), "000fbaff");
        assert_eq!(encode_lower(&[]), "");
    }
}
