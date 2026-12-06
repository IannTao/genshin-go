use std::{fs, path::PathBuf, sync::Arc, time::Duration};

use genshin_go_proxy_protocol::{
    AGENT_PROTOCOL_VERSION, AgentEvent, Envelope, MAX_FRAME_BYTES, Message, ProxyRequest,
    ProxyResponse, WearCommand, WearOutcome, WearSlotCommand, decode_payload, encode_frame,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::windows::named_pipe::ClientOptions,
};

use crate::{
    server,
    source::{FixtureDocument, FixtureSource, GameSource},
};

fn fixture_directory(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "genshin-go-agent-test-{}-{name}",
        std::process::id()
    ));
    fs::create_dir_all(&directory).unwrap_or_else(|error| panic!("创建临时目录失败：{error}"));
    directory
}

fn write_fixture(path: &PathBuf, body: &str) {
    fs::write(path, body).unwrap_or_else(|error| panic!("写入夹具失败：{error}"));
}

async fn connect(path: &str) -> tokio::net::windows::named_pipe::NamedPipeClient {
    for _ in 0..80 {
        match ClientOptions::new().open(path) {
            Ok(client) => return client,
            Err(_) => tokio::time::sleep(Duration::from_millis(25)).await,
        }
    }
    panic!("无法连接代理测试管道");
}

async fn send(client: &mut tokio::net::windows::named_pipe::NamedPipeClient, envelope: &Envelope) {
    let frame = encode_frame(envelope).unwrap_or_else(|error| panic!("编码失败：{error}"));
    client
        .write_all(&frame)
        .await
        .unwrap_or_else(|error| panic!("写入失败：{error}"));
    client
        .flush()
        .await
        .unwrap_or_else(|error| panic!("刷新失败：{error}"));
}

async fn receive(client: &mut tokio::net::windows::named_pipe::NamedPipeClient) -> Envelope {
    let mut header = [0_u8; 4];
    client
        .read_exact(&mut header)
        .await
        .unwrap_or_else(|error| panic!("读取帧头失败：{error}"));
    let length = u32::from_le_bytes(header) as usize;
    assert!(length > 0 && length <= MAX_FRAME_BYTES);
    let mut payload = vec![0_u8; length];
    client
        .read_exact(&mut payload)
        .await
        .unwrap_or_else(|error| panic!("读取帧体失败：{error}"));
    decode_payload(&payload).unwrap_or_else(|error| panic!("解码失败：{error}"))
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one end-to-end pipe test covers handshake, requests, wear refusal, and all event kinds"
)]
fn pipe_server_reports_unverified_uid_and_serves_fixture_data() {
    let directory = fixture_directory("roundtrip");
    let fixture = directory.join("snapshot.json");
    write_fixture(
        &fixture,
        r#"{
            "game_build": "7.2.0",
            "uid_readable": false,
            "uid": null,
            "scene_id": 10001,
            "team": [11, 12, 13, 14],
            "characters": [{
                "guid": 11,
                "config_id": 1000,
                "name": "旅行者",
                "level": 90,
                "constellation": 6,
                "talents": {"normal_attack": 10, "elemental_skill": 10, "elemental_burst": 10}
            }],
            "artifacts": [{
                "guid": 21,
                "config_id": 2000,
                "set_id": 150,
                "slot": "flower",
                "level": 20,
                "rarity": 5,
                "main_stat": "hp",
                "sub_stats": [],
                "equipped_by": null,
                "locked": true,
                "fingerprint": "fp"
            }],
            "equipment": []
        }"#,
    );
    let pipe = format!(
        r"\\.\pipe\genshin-go-agent-test-{}-roundtrip",
        std::process::id()
    );
    let source: Arc<dyn GameSource> = Arc::new(FixtureSource::new(fixture.clone()));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
        .unwrap_or_else(|error| panic!("创建运行时失败：{error}"));
    let server_path = pipe.clone();
    let task = runtime.spawn(async move {
        let _ = server::serve(server_path, source).await;
    });

    runtime.block_on(async {
        let mut client = connect(&pipe).await;
        send(&mut client, &Envelope::request(1, ProxyRequest::Hello)).await;
        let hello = receive(&mut client).await;
        let Message::Response(ProxyResponse::Hello(hello)) = hello.message else {
            panic!("握手响应缺失");
        };
        assert_eq!(hello.protocol_version, AGENT_PROTOCOL_VERSION);
        assert_eq!(hello.game_build, "7.2.0");
        assert!(!hello.uid_readable);
        assert_eq!(hello.uid, None);

        send(
            &mut client,
            &Envelope::request(2, ProxyRequest::ListCharacters),
        )
        .await;
        let characters = receive(&mut client).await;
        let Message::Response(ProxyResponse::Characters(characters)) = characters.message else {
            panic!("角色响应缺失");
        };
        assert_eq!(characters.len(), 1);
        assert_eq!(characters[0].name, "旅行者");

        send(
            &mut client,
            &Envelope::request(
                3,
                ProxyRequest::Wear(WearCommand {
                    character_guid: 11,
                    slots: vec![WearSlotCommand {
                        slot: genshin_go_proxy_protocol::ArtifactSlot::Flower,
                        artifact_guid: 21,
                        fingerprint: "fp".into(),
                    }],
                }),
            ),
        )
        .await;
        let wear = receive(&mut client).await;
        let Message::Response(ProxyResponse::Wear(wear)) = wear.message else {
            panic!("穿戴响应缺失");
        };
        assert_eq!(wear.slots[0].outcome, WearOutcome::Equipped);

        send(
            &mut client,
            &Envelope::request(
                4,
                ProxyRequest::Wear(WearCommand {
                    character_guid: 11,
                    slots: vec![
                        WearSlotCommand {
                            slot: genshin_go_proxy_protocol::ArtifactSlot::Flower,
                            artifact_guid: 21,
                            fingerprint: "stale".into(),
                        },
                        WearSlotCommand {
                            slot: genshin_go_proxy_protocol::ArtifactSlot::Plume,
                            artifact_guid: 22,
                            fingerprint: "fp".into(),
                        },
                    ],
                }),
            ),
        )
        .await;
        let wear = receive(&mut client).await;
        let Message::Response(ProxyResponse::Wear(wear)) = wear.message else {
            panic!("穿戴响应缺失");
        };
        assert_eq!(
            wear.slots
                .iter()
                .map(|slot| slot.outcome)
                .collect::<Vec<_>>(),
            [WearOutcome::FingerprintMismatch, WearOutcome::Missing]
        );
        let persisted =
            FixtureDocument::read(&fixture).unwrap_or_else(|error| panic!("读取夹具失败：{error}"));
        assert_eq!(persisted.artifacts[0].equipped_by, Some(11));
        assert_eq!(persisted.equipment[0].artifacts[0].guid, 21);

        write_fixture(
            &fixture,
            r#"{
                "game_build": "7.2.0",
                "uid_readable": true,
                "uid": 800000001,
                "scene_id": 10002,
                "team": [21, 22],
                "characters": [],
                "artifacts": [],
                "equipment": []
            }"#,
        );
        let event = tokio::time::timeout(Duration::from_secs(5), receive(&mut client))
            .await
            .unwrap_or_else(|_| panic!("等待事件超时"));
        let Message::Event(AgentEvent::UidReadable { uid }) = event.message else {
            panic!("UID 事件缺失，实际为 {:?}", event.message);
        };
        assert_eq!(uid, 800_000_001);

        let mut scene_seen = false;
        let mut team_seen = false;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while tokio::time::Instant::now() < deadline && !(scene_seen && team_seen) {
            let event = tokio::time::timeout(Duration::from_secs(2), receive(&mut client))
                .await
                .unwrap_or_else(|_| panic!("等待场景或队伍事件超时"));
            match event.message {
                Message::Event(AgentEvent::SceneChanged { scene_id }) => {
                    assert_eq!(scene_id, 10002);
                    scene_seen = true;
                }
                Message::Event(AgentEvent::TeamChanged { members }) => {
                    assert_eq!(members, vec![21, 22]);
                    team_seen = true;
                }
                _ => {}
            }
        }
        assert!(scene_seen);
        assert!(team_seen);
    });

    task.abort();
    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn event_detection_only_reports_actual_transitions() {
    use crate::source::Snapshot;

    let previous = Snapshot {
        uid: None,
        scene_id: Some(10001),
        team: vec![1, 2],
        ..Snapshot::default()
    };
    let next = Snapshot {
        uid: Some(800_000_000),
        scene_id: Some(10001),
        team: vec![1, 2],
        ..Snapshot::default()
    };
    assert_eq!(
        server::detect_events(&previous, &next),
        vec![AgentEvent::UidReadable { uid: 800_000_000 }]
    );
    assert_eq!(server::detect_events(&next, &next), Vec::new());
}
