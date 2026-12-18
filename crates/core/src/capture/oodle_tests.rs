//! Regression tests for compressed game traffic (Oodle Network 1, TCP mode).

use std::collections::HashMap;
use std::io::Read;

use auto_artifactarium::{
    GameCommand, GamePacket, GameSniffer,
    oodle::{DICT_SIZE, TcpDecoder},
};
use flate2::read::GzDecoder;

use super::test_wire::{message, varint_field};

const TINY_MESSAGES: &[u8] = include_bytes!("testdata/oodle/tiny_messages.ontv.gz");
const KEY_VERSION: u16 = 0x1234;
const CONV: u32 = 0x4321;

struct VectorMessage {
    raw: Vec<u8>,
    sent: Vec<u8>,
}

fn take<'a>(bytes: &mut &'a [u8], len: usize) -> &'a [u8] {
    let Some((head, tail)) = bytes.split_at_checked(len) else {
        panic!("ONTV vector truncated");
    };
    *bytes = tail;
    head
}

fn take_u32(bytes: &mut &[u8]) -> u32 {
    let value = take(bytes, 4);
    let Ok(parsed) = <[u8; 4]>::try_from(value) else {
        panic!("ONTV integer truncated");
    };
    u32::from_le_bytes(parsed)
}

fn read_vectors() -> Vec<VectorMessage> {
    let mut data = Vec::new();
    let mut decoder = GzDecoder::new(TINY_MESSAGES);
    let Ok(_) = decoder.read_to_end(&mut data) else {
        panic!("ONTV fixture is not valid gzip");
    };
    let mut bytes = data.as_slice();
    assert_eq!(take(&mut bytes, 4), b"ONTV");
    assert_eq!(take_u32(&mut bytes), 1, "format version");
    assert_eq!(take_u32(&mut bytes) as usize, DICT_SIZE, "dictionary size");
    assert_eq!(take_u32(&mut bytes), 19, "hash bits");
    let count = take_u32(&mut bytes);
    let messages = (0..count)
        .map(|_| {
            let raw_len = take_u32(&mut bytes) as usize;
            let sent_len = take_u32(&mut bytes) as usize;
            let raw = take(&mut bytes, raw_len).to_vec();
            let sent = take(&mut bytes, sent_len).to_vec();
            VectorMessage { raw, sent }
        })
        .collect();
    assert!(bytes.is_empty(), "trailing bytes in ONTV fixture");
    messages
}

fn test_key() -> Vec<u8> {
    let mut key = vec![0_u8; 4096];
    let [high, low] = KEY_VERSION.to_be_bytes();
    key[0] = high;
    key[1] = low;
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    for byte in key.iter_mut().skip(2) {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *byte = u8::try_from((state >> 33) & 0xFF).unwrap_or_default();
    }
    key
}

fn encrypt(key: &[u8], bytes: &mut [u8]) {
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte ^= key[index % key.len()];
    }
}

fn command_bytes(header: &[u8], payload: &[u8]) -> Vec<u8> {
    let Ok(header_len) = u16::try_from(header.len()) else {
        panic!("header too long");
    };
    let Ok(data_len) = u32::try_from(payload.len()) else {
        panic!("payload too long");
    };
    let mut out = vec![0x45, 0x67];
    out.extend_from_slice(&500_u16.to_be_bytes());
    out.extend_from_slice(&header_len.to_be_bytes());
    out.extend_from_slice(&data_len.to_be_bytes());
    out.extend_from_slice(header);
    out.extend_from_slice(payload);
    out.extend_from_slice(&[0x89, 0xAB]);
    out
}

fn push_segment(sequence: u32, content: &[u8]) -> Vec<u8> {
    let Ok(content_len) = u32::try_from(content.len()) else {
        panic!("segment too long");
    };
    let mut segment = CONV.to_le_bytes().to_vec();
    segment.extend_from_slice(&[0xAA; 4]);
    segment.extend_from_slice(&[81, 0]);
    segment.extend_from_slice(&1024_u16.to_le_bytes());
    segment.extend_from_slice(&0_u32.to_le_bytes());
    segment.extend_from_slice(&sequence.to_le_bytes());
    segment.extend_from_slice(&0_u32.to_le_bytes());
    segment.extend_from_slice(&content_len.to_le_bytes());
    segment.extend_from_slice(&[0xBB; 4]);
    segment.extend_from_slice(content);
    segment
}

fn udp_frame(payload: &[u8], incoming: bool) -> Vec<u8> {
    let (source, destination) = if incoming {
        (22_101_u16, 40_000_u16)
    } else {
        (40_000_u16, 22_101_u16)
    };
    let Ok(total_len) = u16::try_from(20 + 8 + payload.len()) else {
        panic!("UDP frame too long");
    };
    let Ok(udp_len) = u16::try_from(8 + payload.len()) else {
        panic!("UDP payload too long");
    };
    let mut frame = Vec::new();
    frame.extend_from_slice(&[0, 1, 2, 3, 4, 5]);
    frame.extend_from_slice(&[6, 7, 8, 9, 10, 11]);
    frame.extend_from_slice(&[0x08, 0x00]);
    frame.push(0x45);
    frame.push(0x00);
    frame.extend_from_slice(&total_len.to_be_bytes());
    frame.extend_from_slice(&[0, 0]);
    frame.extend_from_slice(&[0x40, 0x00]);
    frame.push(64);
    frame.push(17);
    frame.extend_from_slice(&[0, 0]);
    frame.extend_from_slice(&[127, 0, 0, 1]);
    frame.extend_from_slice(&[127, 0, 0, 1]);
    frame.extend_from_slice(&source.to_be_bytes());
    frame.extend_from_slice(&destination.to_be_bytes());
    frame.extend_from_slice(&udp_len.to_be_bytes());
    frame.extend_from_slice(&[0, 0]);
    frame.extend_from_slice(payload);
    frame
}

fn compressed_header(raw_len: usize) -> Vec<u8> {
    message([varint_field(8, raw_len as u64)])
}

fn feed(
    sniffer: &mut GameSniffer,
    key: &[u8],
    sequence: u32,
    raw_len: usize,
    sent: &[u8],
) -> Vec<GameCommand> {
    let header = compressed_header(raw_len);
    let mut plain = command_bytes(&header, sent);
    encrypt(key, &mut plain);
    let frame = udp_frame(&push_segment(sequence, &plain), true);
    match sniffer.receive_packet(frame) {
        Some(GamePacket::Commands(commands)) => commands,
        Some(GamePacket::Connection(_)) => panic!("compressed command parsed as connection event"),
        None => panic!("compressed command was dropped before decompression"),
    }
}

#[test]
fn decodes_oodle_known_answer_stream_to_the_last_message() {
    let messages = read_vectors();
    assert!(!messages.is_empty());
    let mut decoder = TcpDecoder::new();
    let mut compressed = 0_usize;
    for (index, vector) in messages.iter().enumerate() {
        let plain = match decoder.decode(&vector.sent, vector.raw.len()) {
            Ok(raw) => raw,
            Err(error) => panic!("ONTV message {index} failed: {error}"),
        };
        assert_eq!(plain, vector.raw, "ONTV message {index} decoded wrong");
        if vector.sent.len() < vector.raw.len() {
            compressed += 1;
        }
    }
    assert!(compressed > 0);
}

#[test]
fn sniffer_decompresses_compressed_commands_in_arrival_order() {
    let messages = read_vectors();
    let key = test_key();
    let mut sniffer =
        GameSniffer::new().set_initial_keys(HashMap::from([(KEY_VERSION, key.clone())]));
    for (index, vector) in messages.iter().enumerate() {
        let Ok(sequence) = u32::try_from(index) else {
            panic!("too many messages");
        };
        let commands = feed(&mut sniffer, &key, sequence, vector.raw.len(), &vector.sent);
        assert_eq!(commands.len(), 1, "message {index}");
        assert_eq!(commands[0].proto_data, vector.raw, "message {index}");
        assert_eq!(commands[0].data_len as usize, vector.raw.len());
    }

    // A handshake request starts a fresh Oodle stream for the new connection.
    let handshake = udp_frame(&0xFF_u32.to_be_bytes(), false);
    assert!(matches!(
        sniffer.receive_packet(handshake),
        Some(GamePacket::Connection(_))
    ));
    let first = &messages[0];
    let commands = feed(&mut sniffer, &key, 0, first.raw.len(), &first.sent);
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].proto_data, first.raw);
}
