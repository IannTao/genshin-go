//! Regenerates the synthetic login handshake fixture.
//!
//! Run with `cargo run --example generate_login_fixture`.

use std::{collections::BTreeMap, fs, path::Path};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use protobuf::CodedOutputStream;
use rsa::{Pkcs1v15Encrypt, RsaPublicKey, pkcs1::DecodeRsaPrivateKey, rand_core::OsRng};
use serde_json::json;

const KEY_BYTES: usize = 4096;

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
    let private = rsa::RsaPrivateKey::from_pkcs1_pem(&pem)?;
    let encrypted =
        RsaPublicKey::from(&private).encrypt(&mut OsRng, Pkcs1v15Encrypt, &seed.to_be_bytes())?;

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

fn command(proto_header: &[u8], proto_data: &[u8]) -> Vec<u8> {
    let Ok(header_len) = u16::try_from(proto_header.len()) else {
        panic!("protobuf 头长度超出 u16");
    };
    let Ok(data_len) = u32::try_from(proto_data.len()) else {
        panic!("protobuf 包体长度超出 u32");
    };
    let mut bytes = vec![0x45, 0x67];
    bytes.extend_from_slice(&105u16.to_be_bytes());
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
        panic!("构造以太网帧失败");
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

fn kcp_frame(conv: u32, sequence: u32, command: &[u8]) -> Vec<u8> {
    let mut segment = conv.to_le_bytes().to_vec();
    segment.extend_from_slice(&[0; 4]);
    segment.extend_from_slice(&[81, 0, 0, 4]);
    segment.extend_from_slice(&0u32.to_le_bytes());
    segment.extend_from_slice(&sequence.to_le_bytes());
    segment.extend_from_slice(&0u32.to_le_bytes());
    let Ok(command_len) = u32::try_from(command.len()) else {
        panic!("命令长度超出 u32");
    };
    segment.extend_from_slice(&command_len.to_le_bytes());
    segment.extend_from_slice(&[0; 4]);
    segment.extend_from_slice(command);
    udp_frame(&segment, true)
}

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
        return Err("内置密钥表为空".into());
    };
    let key = BASE64_STANDARD.decode(encoded.as_bytes())?;
    if key.len() != KEY_BYTES {
        return Err("内置密钥长度不是 4096 字节".into());
    }

    let mut header = Vec::new();
    let mut output = CodedOutputStream::vec(&mut header);
    output.write_uint64(6, 1_700_000_000_000)?;
    output.flush()?;
    drop(output);

    let mut encrypted = command(&header, &token_body(800_000_001, 0, 4, 123_456_789)?);
    for (index, byte) in encrypted.iter_mut().enumerate() {
        *byte ^= key[index % key.len()];
    }

    let frames = [
        control_frame(0xFF, None, false),
        control_frame(0x145, Some(0x1122_3344), true),
        kcp_frame(0x1122_3344, 0, &encrypted),
    ]
    .into_iter()
    .map(|frame| BASE64_STANDARD.encode(frame))
    .collect::<Vec<_>>();

    let document = json!({
        "description": "Synthetic Genshin login handshake: Ethernet/IPv4/UDP frames in capture order.",
        "version": version,
        "expected_uid": 800_000_001u32,
        "frames": frames,
    });
    fs::write(
        root.join("crates")
            .join("core")
            .join("src")
            .join("capture")
            .join("testdata")
            .join("login_handshake.json"),
        serde_json::to_string_pretty(&document)?,
    )?;
    Ok(())
}
