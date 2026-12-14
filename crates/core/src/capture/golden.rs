//! Golden protobuf vectors extracted from the capture fixtures.
//!
//! The vectors are raw command headers and bodies, written once from the
//! checked-in fixtures. They are the cross-runtime reference for login seed
//! discovery, capture recognition and UID extraction: decoding them must keep
//! producing the same fields after the protobuf runtime changes.

use std::fs;
use std::path::Path;

use auto_artifactarium::{GamePacket, GameSniffer};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde::Deserialize;

use crate::capture::login_keys::DispatchKeys;

const LOGIN_FIXTURE: &str = include_str!("testdata/login_handshake.json");
const CAPTURE_FIXTURE: &str = include_str!("testdata/recorded_inventory.json");

#[derive(Deserialize)]
struct Fixture {
    version: u16,
    frames: Vec<String>,
}

struct Command {
    header: Vec<u8>,
    data: Vec<u8>,
}

fn fixture(json: &str) -> Result<Fixture, Box<dyn std::error::Error>> {
    Ok(serde_json::from_str(json)?)
}

fn replay(json: &str) -> Result<Vec<Command>, Box<dyn std::error::Error>> {
    let fixture = fixture(json)?;
    let keys = DispatchKeys::load(None)?;
    assert!(keys.keys().contains_key(&fixture.version));
    let mut sniffer = GameSniffer::new().set_initial_keys(keys.keys().clone());
    let mut commands = Vec::new();
    for frame in fixture.frames {
        let frame = BASE64_STANDARD.decode(frame.as_bytes())?;
        if let Some(GamePacket::Commands(decoded)) = sniffer.receive_packet(frame) {
            commands.extend(decoded.into_iter().map(|command| Command {
                header: command.proto_header,
                data: command.proto_data,
            }));
        }
    }
    Ok(commands)
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    fs::write(path, bytes)?;
    Ok(())
}

#[test]
#[ignore = "writes the committed golden vectors; run only when the capture fixtures change"]
fn regenerate_golden_vectors() -> Result<(), Box<dyn std::error::Error>> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("capture")
        .join("testdata")
        .join("golden");
    fs::create_dir_all(&directory)?;

    let login = replay(LOGIN_FIXTURE)?;
    let login = login.first().ok_or("login fixture has no command")?;
    write(&directory.join("login_header.bin"), &login.header)?;
    write(&directory.join("login_token_rsp.bin"), &login.data)?;

    let capture = replay(CAPTURE_FIXTURE)?;
    let names = [
        "login_token_rsp.bin",
        "recorded_item_weapons.bin",
        "recorded_item_artifacts.bin",
        "recorded_roster.bin",
        "recorded_achievements.bin",
    ];
    for (name, command) in names.iter().zip(&capture) {
        write(&directory.join(name), &command.data)?;
    }
    Ok(())
}
