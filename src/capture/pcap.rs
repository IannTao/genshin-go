//! Minimal pcap snapshot parsing for the elevated helper relay.

const GLOBAL_HEADER: usize = 24;
const RECORD_HEADER: usize = 16;
const MAX_FRAME: usize = 262_144;
const ETHERNET_LINK_TYPE: u32 = 1;

#[derive(Clone, Copy)]
enum ByteOrder {
    Little,
    Big,
}

/// Extracts Ethernet frames from one complete pcap snapshot.
///
/// Short snapshots that end inside a record header or frame body are treated as
/// still growing. Invalid pcap headers are reported so the caller can fail the
/// relay instead of silently dropping every packet.
pub(crate) fn frames(bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    if bytes.len() < GLOBAL_HEADER {
        return Ok(Vec::new());
    }
    let order = match bytes[..4] {
        [0xd4, 0xc3, 0xb2, 0xa1] | [0x4d, 0x3c, 0xb2, 0xa1] => ByteOrder::Little,
        [0xa1, 0xb2, 0xc3, 0xd4] | [0xa1, 0xb2, 0x3c, 0x4d] => ByteOrder::Big,
        _ => return Err("内置抓包 pcap 头无效".into()),
    };
    let link_type = read_u32(&bytes[20..24], order);
    if link_type != ETHERNET_LINK_TYPE {
        return Err(format!("内置抓包 pcap 链路类型不是以太网：{link_type}"));
    }

    let mut offset = GLOBAL_HEADER;
    let mut frames = Vec::new();
    while offset + RECORD_HEADER <= bytes.len() {
        let included = read_u32(&bytes[offset + 8..offset + 12], order);
        offset += RECORD_HEADER;
        let length = usize::try_from(included).unwrap_or(usize::MAX);
        if length > MAX_FRAME {
            return Err(format!("内置抓包 pcap 包长度异常：{length}"));
        }
        if offset + length > bytes.len() {
            break;
        }
        frames.push(bytes[offset..offset + length].to_vec());
        offset += length;
    }
    Ok(frames)
}

fn read_u32(bytes: &[u8], order: ByteOrder) -> u32 {
    let [a, b, c, d] = [bytes[0], bytes[1], bytes[2], bytes[3]];
    match order {
        ByteOrder::Little => u32::from_le_bytes([a, b, c, d]),
        ByteOrder::Big => u32::from_be_bytes([a, b, c, d]),
    }
}

#[cfg(test)]
pub(crate) fn test_snapshot(frames: &[&[u8]]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&[0xd4, 0xc3, 0xb2, 0xa1]);
    for value in [2_u32, 0, 0, 65_535, ETHERNET_LINK_TYPE] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for frame in frames {
        let length = u32::try_from(frame.len()).unwrap_or(u32::MAX);
        for value in [0_u32, 0, length, length] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(frame);
    }
    bytes
}

#[cfg(test)]
fn test_snapshot_with_link_type(frames: &[&[u8]], link_type: u32) -> Vec<u8> {
    let mut bytes = test_snapshot(frames);
    bytes[20..24].copy_from_slice(&link_type.to_le_bytes());
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_frames_from_a_little_endian_snapshot() {
        let frames = frames(&test_snapshot(&[b"first", b"second"]));
        assert_eq!(frames, Ok(vec![b"first".to_vec(), b"second".to_vec()]));
    }

    #[test]
    fn ignores_a_snapshot_that_stops_inside_the_last_frame() {
        let mut bytes = test_snapshot(&[b"first", b"second"]);
        bytes.truncate(bytes.len() - 2);
        assert_eq!(frames(&bytes), Ok(vec![b"first".to_vec()]));
    }

    #[test]
    fn rejects_a_snapshot_without_an_ethernet_link_type() {
        let Err(error) = frames(&test_snapshot_with_link_type(&[b"first"], 101)) else {
            panic!("non-Ethernet pcap was accepted");
        };
        assert!(error.contains("链路类型"));
    }

    #[test]
    fn rejects_an_unknown_pcap_header() {
        let mut bytes = test_snapshot(&[]);
        bytes[0] = 0;
        assert!(frames(&bytes).is_err());
    }
}
