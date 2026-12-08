//! Dumps a read-only snapshot from the running in-game agent.
//!
//! Run `cargo run --example proxy_probe` after launching the game through the
//! launcher. Add `--watch-events` to wait for scene, team, or UID events. The
//! output is JSON so a validation record can quote it verbatim.

#[cfg(target_os = "windows")]
fn main() -> Result<(), String> {
    use std::{io::Write, time::Duration};

    use genshin_go_workbench::game_proxy::pipe::GameProxyClient;

    let watch_events = std::env::args().any(|argument| argument == "--watch-events");
    let client = GameProxyClient::new().map_err(|error| error.to_string())?;
    let mut session = client.connect().map_err(|error| error.to_string())?;

    let hello = session.hello().clone();
    let status = session.status().map_err(|error| error.to_string())?;
    let characters = session.characters().map_err(|error| error.to_string())?;
    let artifacts = session.artifacts().map_err(|error| error.to_string())?;
    let mut equipment = Vec::new();
    for character in &characters {
        equipment.push(
            session
                .equipment(character.guid)
                .map_err(|error| error.to_string())?,
        );
    }

    let mut events = Vec::new();
    if watch_events {
        for _ in 0..8 {
            match session.next_event(Duration::from_secs(30)) {
                Ok(event) => events.push(event),
                Err(error) => {
                    eprintln!("等待事件结束：{error}");
                    break;
                }
            }
        }
    }

    let output = serde_json::json!({
        "hello": hello,
        "status": status,
        "characters": characters,
        "artifacts": artifacts,
        "equipment": equipment,
        "events": events,
    });
    let stdout = std::io::stdout();
    let mut stdout = stdout.lock();
    serde_json::to_writer_pretty(&mut stdout, &output).map_err(|error| error.to_string())?;
    writeln!(stdout).map_err(|error| error.to_string())
}

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("游戏内代理探针仅支持 Windows");
}
