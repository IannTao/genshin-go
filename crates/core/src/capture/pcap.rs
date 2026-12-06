//! Minimal pcap and pcapng snapshot parsing for the elevated helper relay.

const GLOBAL_HEADER: usize = 24;
const RECORD_HEADER: usize = 16;
const MAX_FRAME: usize = 262_144;

const LINKTYPE_ETHERNET: u16 = 1;
const LINKTYPE_RAW: u16 = 101;
const LINKTYPE_IPV4: u16 = 228;
const LINKTYPE_IPV6: u16 = 229;

const ETHERNET_IPV4_HEADER: [u8; 14] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x08, 0x00];
const ETHERNET_IPV6_HEADER: [u8; 14] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x86, 0xdd];

const BLOCK_SHB: [u8; 4] = [0x0a, 0x0d, 0x0d, 0x0a];
const BLOCK_IDB: u32 = 0x0000_0001;
const BLOCK_SPB: u32 = 0x0000_0003;
const BLOCK_EPB: u32 = 0x0000_0006;

const MIN_BLOCK_LEN: usize = 12;
const MIN_SHB_LEN: usize = 28;
const MIN_IDB_LEN: usize = 20;
const MIN_SPB_LEN: usize = 16;
const MIN_EPB_LEN: usize = 32;

/// One Ethernet frame extracted from a pcap or pcapng snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub timestamp: u64,
    pub interface_id: u32,
    pub frame: Vec<u8>,
}

#[derive(Clone, Copy)]
enum ByteOrder {
    Little,
    Big,
}

#[derive(Clone, Copy)]
struct Interface {
    link_type: u16,
    snap_len: u32,
}

/// Extracts normalized Ethernet frames and metadata from one pcap or pcapng snapshot.
///
/// Short snapshots that end inside a header, block, or frame body are treated
/// as still growing. Invalid headers or malformed structures are reported so
/// the caller can fail the relay instead of silently dropping every packet.
pub fn packets(bytes: &[u8]) -> Result<Vec<Packet>, String> {
    if bytes.len() < 4 {
        return Ok(Vec::new());
    }
    match bytes[..4] {
        [0x0a, 0x0d, 0x0d, 0x0a] => pcapng_packets(bytes),
        [0xd4, 0xc3, 0xb2, 0xa1] | [0x4d, 0x3c, 0xb2, 0xa1] => {
            classic_packets(bytes, ByteOrder::Little)
        }
        [0xa1, 0xb2, 0xc3, 0xd4] | [0xa1, 0xb2, 0x3c, 0x4d] => {
            classic_packets(bytes, ByteOrder::Big)
        }
        _ => Err("内置抓包 pcap 头无效".into()),
    }
}

/// Extracts Ethernet frames from one complete pcap or pcapng snapshot.
#[cfg(any(test, feature = "test-support"))]
pub fn frames(bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    Ok(packets(bytes)?
        .into_iter()
        .map(|packet| packet.frame)
        .collect())
}

fn classic_packets(bytes: &[u8], order: ByteOrder) -> Result<Vec<Packet>, String> {
    if bytes.len() < GLOBAL_HEADER {
        return Ok(Vec::new());
    }
    let link_type = read_u32(&bytes[20..24], order);
    let Ok(link_type) = u16::try_from(link_type) else {
        return Err(format!("内置抓包 pcap 链路类型不受支持：{link_type}"));
    };
    if !matches!(
        link_type,
        LINKTYPE_ETHERNET | LINKTYPE_RAW | LINKTYPE_IPV4 | LINKTYPE_IPV6
    ) {
        return Err(format!("内置抓包 pcap 链路类型不受支持：{link_type}"));
    }

    let mut offset = GLOBAL_HEADER;
    let mut result = Vec::new();
    while offset + RECORD_HEADER <= bytes.len() {
        let ts_sec = read_u32(&bytes[offset..offset + 4], order);
        let ts_sub = read_u32(&bytes[offset + 4..offset + 8], order);
        let timestamp = (u64::from(ts_sec) << 32) | u64::from(ts_sub);
        let included = read_u32(&bytes[offset + 8..offset + 12], order);
        offset += RECORD_HEADER;
        let length = usize::try_from(included).unwrap_or(usize::MAX);
        if length > MAX_FRAME {
            return Err(format!("内置抓包 pcap 包长度异常：{length}"));
        }
        if offset.saturating_add(length) > bytes.len() {
            break;
        }
        if let Some(frame) = normalize_frame(link_type, &bytes[offset..offset + length]) {
            result.push(Packet {
                timestamp,
                interface_id: 0,
                frame,
            });
        }
        offset += length;
    }
    Ok(result)
}

fn pcapng_packets(bytes: &[u8]) -> Result<Vec<Packet>, String> {
    let mut order: Option<ByteOrder> = None;
    let mut interfaces: Vec<Interface> = Vec::new();
    let mut result = Vec::new();
    let mut offset = 0;

    while offset + MIN_BLOCK_LEN <= bytes.len() {
        if bytes[offset..offset + 4] == BLOCK_SHB {
            let Some((new_order, total_len)) = parse_shb(&bytes[offset..])? else {
                break;
            };
            order = Some(new_order);
            interfaces.clear();
            offset += total_len;
            continue;
        }

        let Some(current_order) = order else {
            return Err("内置抓包 pcapng 缺少节头".into());
        };
        let block_type = read_u32(&bytes[offset..offset + 4], current_order);
        let total_len =
            read_block_len(&bytes[offset + 4..offset + 8], current_order, MIN_BLOCK_LEN)?;
        if offset.saturating_add(total_len) > bytes.len() {
            break;
        }
        let block = &bytes[offset..offset + total_len];
        verify_trailer(block, total_len, current_order)?;

        match block_type {
            BLOCK_IDB => interfaces.push(parse_idb(block, current_order)?),
            BLOCK_EPB => {
                if let Some(packet) = parse_epb(block, current_order, &interfaces)? {
                    result.push(packet);
                }
            }
            BLOCK_SPB => {
                if let Some(packet) = parse_spb(block, current_order, &interfaces)? {
                    result.push(packet);
                }
            }
            _ => {}
        }
        offset += total_len;
    }

    Ok(result)
}

fn parse_shb(slice: &[u8]) -> Result<Option<(ByteOrder, usize)>, String> {
    let order = match slice[8..12] {
        [0x4d, 0x3c, 0x2b, 0x1a] => ByteOrder::Little,
        [0x1a, 0x2b, 0x3c, 0x4d] => ByteOrder::Big,
        _ => return Err("内置抓包 pcapng 字节序标记无效".into()),
    };
    let total_len = read_block_len(&slice[4..8], order, MIN_SHB_LEN)?;
    if total_len > slice.len() {
        return Ok(None);
    }
    verify_trailer(&slice[..total_len], total_len, order)?;
    Ok(Some((order, total_len)))
}

fn read_block_len(bytes: &[u8], order: ByteOrder, min_len: usize) -> Result<usize, String> {
    let raw = read_u32(bytes, order);
    let len = usize::try_from(raw).unwrap_or(usize::MAX);
    if len < min_len || !len.is_multiple_of(4) {
        return Err(format!("内置抓包 pcapng 块长度无效：{raw}"));
    }
    Ok(len)
}

fn verify_trailer(block: &[u8], total_len: usize, order: ByteOrder) -> Result<(), String> {
    let trailer = read_u32(&block[total_len - 4..total_len], order);
    if usize::try_from(trailer).ok() != Some(total_len) {
        return Err("内置抓包 pcapng 块尾长度不一致".into());
    }
    Ok(())
}

fn parse_idb(block: &[u8], order: ByteOrder) -> Result<Interface, String> {
    if block.len() < MIN_IDB_LEN {
        return Err(format!("内置抓包 pcapng 接口块过短：{}", block.len()));
    }
    Ok(Interface {
        link_type: read_u16(&block[8..10], order),
        snap_len: read_u32(&block[12..16], order),
    })
}

fn parse_epb(
    block: &[u8],
    order: ByteOrder,
    interfaces: &[Interface],
) -> Result<Option<Packet>, String> {
    if block.len() < MIN_EPB_LEN {
        return Err(format!("内置抓包 pcapng 包块过短：{}", block.len()));
    }
    let interface_id = read_u32(&block[8..12], order);
    let iface = interfaces
        .get(usize::try_from(interface_id).unwrap_or(usize::MAX))
        .ok_or_else(|| format!("内置抓包 pcapng 接口编号无效：{interface_id}"))?;
    let ts_high = read_u32(&block[12..16], order);
    let ts_low = read_u32(&block[16..20], order);
    let timestamp = (u64::from(ts_high) << 32) | u64::from(ts_low);
    let captured = usize::try_from(read_u32(&block[20..24], order)).unwrap_or(usize::MAX);
    if captured > MAX_FRAME {
        return Err(format!("内置抓包 pcap 包长度异常：{captured}"));
    }
    if 28_usize.saturating_add(captured).saturating_add(4) > block.len() {
        return Err(format!("内置抓包 pcapng 包长度越界：{captured}"));
    }
    let payload = &block[28..28 + captured];
    Ok(
        normalize_frame(iface.link_type, payload).map(|frame| Packet {
            timestamp,
            interface_id,
            frame,
        }),
    )
}

fn parse_spb(
    block: &[u8],
    order: ByteOrder,
    interfaces: &[Interface],
) -> Result<Option<Packet>, String> {
    if block.len() < MIN_SPB_LEN {
        return Err(format!("内置抓包 pcapng 简单包块过短：{}", block.len()));
    }
    let iface = interfaces
        .first()
        .ok_or_else(|| "内置抓包 pcapng 接口编号无效：0".to_owned())?;
    let orig_len = usize::try_from(read_u32(&block[8..12], order)).unwrap_or(usize::MAX);
    let snap = if iface.snap_len == 0 {
        usize::MAX
    } else {
        usize::try_from(iface.snap_len).unwrap_or(usize::MAX)
    };
    let captured = orig_len.min(snap);
    if captured > MAX_FRAME {
        return Err(format!("内置抓包 pcap 包长度异常：{captured}"));
    }
    if 12_usize.saturating_add(captured).saturating_add(4) > block.len() {
        return Err(format!("内置抓包 pcapng 包长度越界：{captured}"));
    }
    let payload = &block[12..12 + captured];
    Ok(
        normalize_frame(iface.link_type, payload).map(|frame| Packet {
            timestamp: 0,
            interface_id: 0,
            frame,
        }),
    )
}

fn normalize_frame(link_type: u16, payload: &[u8]) -> Option<Vec<u8>> {
    match link_type {
        LINKTYPE_ETHERNET => Some(payload.to_vec()),
        LINKTYPE_IPV4 => Some(wrap_ethernet(&ETHERNET_IPV4_HEADER, payload)),
        LINKTYPE_IPV6 => Some(wrap_ethernet(&ETHERNET_IPV6_HEADER, payload)),
        LINKTYPE_RAW => match payload.first().map(|byte| byte >> 4) {
            Some(4) => Some(wrap_ethernet(&ETHERNET_IPV4_HEADER, payload)),
            Some(6) => Some(wrap_ethernet(&ETHERNET_IPV6_HEADER, payload)),
            _ => None,
        },
        _ => None,
    }
}

fn wrap_ethernet(header: &[u8; 14], payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(header.len() + payload.len());
    frame.extend_from_slice(header);
    frame.extend_from_slice(payload);
    frame
}

fn read_u16(bytes: &[u8], order: ByteOrder) -> u16 {
    let [a, b] = [bytes[0], bytes[1]];
    match order {
        ByteOrder::Little => u16::from_le_bytes([a, b]),
        ByteOrder::Big => u16::from_be_bytes([a, b]),
    }
}

fn read_u32(bytes: &[u8], order: ByteOrder) -> u32 {
    let [a, b, c, d] = [bytes[0], bytes[1], bytes[2], bytes[3]];
    match order {
        ByteOrder::Little => u32::from_le_bytes([a, b, c, d]),
        ByteOrder::Big => u32::from_be_bytes([a, b, c, d]),
    }
}

#[cfg(any(test, feature = "test-support"))]
pub fn test_snapshot(frames: &[&[u8]]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&[0xd4, 0xc3, 0xb2, 0xa1]);
    for value in [2_u32, 0, 0, 65_535, u32::from(LINKTYPE_ETHERNET)] {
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

#[cfg(any(test, feature = "test-support"))]
pub fn test_pcapng_snapshot(packets: &[(u64, &[u8])]) -> Vec<u8> {
    test_pcapng_with_interfaces(
        &[LINKTYPE_ETHERNET],
        packets.iter().map(|(ts, p)| (0_u32, *ts, *p)),
        false,
    )
}

#[cfg(any(test, feature = "test-support"))]
fn test_pcapng_with_interfaces<'a>(
    link_types: &[u16],
    packets: impl IntoIterator<Item = (u32, u64, &'a [u8])>,
    big_endian: bool,
) -> Vec<u8> {
    let order = if big_endian {
        ByteOrder::Big
    } else {
        ByteOrder::Little
    };
    let mut bytes = Vec::new();
    append_shb(&mut bytes, order);
    for &link_type in link_types {
        append_idb(&mut bytes, link_type, order);
    }
    for (interface_id, timestamp, payload) in packets {
        append_epb(&mut bytes, interface_id, timestamp, payload, order);
    }
    bytes
}

#[cfg(any(test, feature = "test-support"))]
fn push_u16(out: &mut Vec<u8>, value: u16, order: ByteOrder) {
    match order {
        ByteOrder::Little => out.extend_from_slice(&value.to_le_bytes()),
        ByteOrder::Big => out.extend_from_slice(&value.to_be_bytes()),
    }
}

#[cfg(any(test, feature = "test-support"))]
fn push_u32(out: &mut Vec<u8>, value: u32, order: ByteOrder) {
    match order {
        ByteOrder::Little => out.extend_from_slice(&value.to_le_bytes()),
        ByteOrder::Big => out.extend_from_slice(&value.to_be_bytes()),
    }
}

#[cfg(any(test, feature = "test-support"))]
fn append_block(out: &mut Vec<u8>, block_type: u32, body: &[u8], order: ByteOrder) {
    let total_len = u32::try_from(12 + body.len()).unwrap_or(u32::MAX);
    push_u32(out, block_type, order);
    push_u32(out, total_len, order);
    out.extend_from_slice(body);
    push_u32(out, total_len, order);
}

#[cfg(any(test, feature = "test-support"))]
fn append_shb(out: &mut Vec<u8>, order: ByteOrder) {
    let mut body = Vec::new();
    let magic = match order {
        ByteOrder::Little => [0x4d, 0x3c, 0x2b, 0x1a],
        ByteOrder::Big => [0x1a, 0x2b, 0x3c, 0x4d],
    };
    body.extend_from_slice(&magic);
    push_u16(&mut body, 1, order);
    push_u16(&mut body, 0, order);
    body.extend_from_slice(&0xFFFF_FFFF_FFFF_FFFF_u64.to_le_bytes());
    let total_len = u32::try_from(12 + body.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&BLOCK_SHB);
    push_u32(out, total_len, order);
    out.extend_from_slice(&body);
    push_u32(out, total_len, order);
}

#[cfg(any(test, feature = "test-support"))]
fn append_idb(out: &mut Vec<u8>, link_type: u16, order: ByteOrder) {
    let mut body = Vec::new();
    push_u16(&mut body, link_type, order);
    push_u16(&mut body, 0, order);
    push_u32(&mut body, 0, order);
    append_block(out, BLOCK_IDB, &body, order);
}

#[cfg(any(test, feature = "test-support"))]
fn append_epb(
    out: &mut Vec<u8>,
    interface_id: u32,
    timestamp: u64,
    payload: &[u8],
    order: ByteOrder,
) {
    let mut body = Vec::new();
    let len = u32::try_from(payload.len()).unwrap_or(u32::MAX);
    let ts_high = u32::try_from(timestamp >> 32).unwrap_or(0);
    let ts_low = u32::try_from(timestamp & 0xFFFF_FFFF).unwrap_or(0);
    push_u32(&mut body, interface_id, order);
    push_u32(&mut body, ts_high, order);
    push_u32(&mut body, ts_low, order);
    push_u32(&mut body, len, order);
    push_u32(&mut body, len, order);
    body.extend_from_slice(payload);
    while !body.len().is_multiple_of(4) {
        body.push(0);
    }
    // Append an example EPB option (opt_code=2 flags, len=4) + opt_endofopt to test option skipping.
    push_u16(&mut body, 2, order);
    push_u16(&mut body, 4, order);
    push_u32(&mut body, 1, order);
    push_u16(&mut body, 0, order);
    push_u16(&mut body, 0, order);
    append_block(out, BLOCK_EPB, &body, order);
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
    use etherparse::SlicedPacket;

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
    fn rejects_a_snapshot_with_unsupported_link_type() {
        let Err(error) = frames(&test_snapshot_with_link_type(&[b"first"], 105)) else {
            panic!("unsupported link type pcap was accepted");
        };
        assert!(error.contains("链路类型"));
    }

    #[test]
    fn rejects_an_unknown_pcap_header() {
        let mut bytes = test_snapshot(&[]);
        bytes[0] = 0;
        assert!(frames(&bytes).is_err());
    }

    #[test]
    fn parses_empty_and_multi_packet_little_endian_pcapng_with_unknown_blocks() {
        let empty = test_pcapng_snapshot(&[]);
        assert_eq!(packets(&empty), Ok(Vec::new()));

        let mut bytes = test_pcapng_snapshot(&[(100, b"abc"), (200, b"second-frame")]);
        // Append an Interface Statistics Block (0x00000005) and a Custom Block (0x00000BAD).
        append_block(&mut bytes, 0x0000_0005, &[0; 16], ByteOrder::Little);
        append_block(&mut bytes, 0x0000_0BAD, &[1, 2, 3, 4], ByteOrder::Little);

        let parsed = packets(&bytes);
        assert_eq!(
            parsed,
            Ok(vec![
                Packet {
                    timestamp: 100,
                    interface_id: 0,
                    frame: b"abc".to_vec(),
                },
                Packet {
                    timestamp: 200,
                    interface_id: 0,
                    frame: b"second-frame".to_vec(),
                },
            ])
        );
    }

    #[test]
    fn parses_big_endian_pcapng_snapshots() {
        let bytes = test_pcapng_with_interfaces(
            &[LINKTYPE_ETHERNET],
            [(0, 42, b"big-endian".as_slice())],
            true,
        );
        assert_eq!(frames(&bytes), Ok(vec![b"big-endian".to_vec()]));
    }

    #[test]
    fn ignores_truncated_pcapng_tail_blocks() {
        let mut bytes = test_pcapng_snapshot(&[(1, b"first"), (2, b"second")]);
        bytes.truncate(bytes.len() - 6);
        assert_eq!(frames(&bytes), Ok(vec![b"first".to_vec()]));

        let mut truncated_shb = test_pcapng_snapshot(&[]);
        truncated_shb.truncate(16);
        assert_eq!(frames(&truncated_shb), Ok(Vec::new()));
    }

    #[test]
    fn normalizes_raw_ip_and_ignores_unsupported_interfaces_in_pcapng() {
        let ipv4_udp = [
            0x45, 0x00, 0x00, 0x20, 0x00, 0x01, 0x00, 0x00, 0x40, 0x11, 0x00, 0x00, 127, 0, 0, 1,
            127, 0, 0, 1, 0x56, 0x55, 0x56, 0x55, 0x00, 0x0c, 0x00, 0x00, 1, 2, 3, 4,
        ];
        let ipv6_udp = [
            0x60, 0x00, 0x00, 0x00, 0x00, 0x0c, 0x11, 0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0x56, 0x55, 0x56, 0x55, 0x00,
            0x0c, 0x00, 0x00, 1, 2, 3, 4,
        ];
        let bytes = test_pcapng_with_interfaces(
            &[
                LINKTYPE_ETHERNET,
                LINKTYPE_RAW,
                105, // IEEE 802.11, unsupported
            ],
            [
                (0, 1, b"eth-frame".as_slice()),
                (1, 2, &ipv4_udp),
                (1, 3, &ipv6_udp),
                (2, 4, b"ignored-wifi"),
            ],
            false,
        );
        let Ok(frames) = frames(&bytes) else {
            panic!("multi-interface pcapng failed");
        };
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0], b"eth-frame");
        assert_eq!(&frames[1][..14], &ETHERNET_IPV4_HEADER);
        assert_eq!(&frames[1][14..], &ipv4_udp);
        assert!(SlicedPacket::from_ethernet(&frames[1]).is_ok());
        assert_eq!(&frames[2][..14], &ETHERNET_IPV6_HEADER);
        assert_eq!(&frames[2][14..], &ipv6_udp);
        assert!(SlicedPacket::from_ethernet(&frames[2]).is_ok());
    }

    #[test]
    fn rejects_malformed_pcapng_blocks() {
        let mut bad_bom = test_pcapng_snapshot(&[]);
        bad_bom[8..12].copy_from_slice(&[0, 0, 0, 0]);
        assert!(packets(&bad_bom).is_err());

        let mut bad_trailer = test_pcapng_snapshot(&[]);
        bad_trailer[24..28].copy_from_slice(&99_u32.to_le_bytes());
        assert!(packets(&bad_trailer).is_err());

        let bad_iface = test_pcapng_with_interfaces(
            &[LINKTYPE_ETHERNET],
            [(3, 1, b"bad-iface".as_slice())],
            false,
        );
        assert!(packets(&bad_iface).is_err());
    }
}
