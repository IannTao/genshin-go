use std::time::Duration;

use super::*;
use crate::game_proxy::{
    AGENT_PROTOCOL_VERSION, EquippedSlot, GameProxyStatus, WearCommand as DomainWearCommand,
    WearSlotCommand as DomainWearSlotCommand, WearSlotStatus,
    protocol::{ArtifactSlot, HandshakeFailureKind, WearCommand, WearOutcome, WearSlotCommand},
    test_server::{ServerBehavior, TestAgent, TestServer},
};

const TEST_REQUEST_TIMEOUT: Duration = Duration::from_millis(400);

fn client_for(server: &TestServer) -> GameProxyClient {
    GameProxyClient::for_pipe(server.path())
        .unwrap_or_else(|error| panic!("测试管道无效：{error}"))
        .with_timeouts(ProxyTimeouts {
            connect: Duration::from_secs(1),
            request: TEST_REQUEST_TIMEOUT,
        })
}

fn connect(server: &TestServer) -> AgentSession {
    client_for(server)
        .connect()
        .unwrap_or_else(|error| panic!("连接测试代理失败：{error}"))
}

fn start(agent: TestAgent) -> TestServer {
    TestServer::start(agent).unwrap_or_else(|error| panic!("测试服务端启动失败：{error}"))
}

fn connect_error(agent: TestAgent) -> ProxyError {
    let server = start(agent);
    match client_for(&server).connect() {
        Ok(_) => panic!("预期连接失败"),
        Err(error) => error,
    }
}

#[test]
fn handshake_reports_versions_build_and_uid_readability() {
    let server = start(TestAgent::normal());
    let session = connect(&server);
    let hello = session.hello();
    assert_eq!(hello.agent_version, "0.1.0");
    assert_eq!(hello.protocol_version, AGENT_PROTOCOL_VERSION);
    assert_eq!(hello.game_build, "7.2.0");
    assert!(hello.uid_readable);
    assert_eq!(hello.uid, Some(800_000_000));
    let status = session.handshake_status();
    assert_eq!(status.label(), "已连接");
    assert!(status.writable());
    assert!(status.read_only_hint().is_none());
}

#[test]
fn protocol_and_build_mismatches_map_to_read_only_status() {
    let mut protocol = TestAgent::normal();
    protocol.hello.protocol_version = "2".into();
    let error = connect_error(protocol);
    let ProxyError::Handshake(failure) = &error else {
        panic!("协议不匹配应返回握手错误，实际为 {error}");
    };
    assert_eq!(failure.kind, HandshakeFailureKind::Protocol);
    let status = GameProxyStatus::from(error.status());
    assert_eq!(status.label(), "版本不匹配");
    assert!(!status.writable());
    assert!(status.read_only_hint().is_some());

    let mut build = TestAgent::normal();
    build.hello.game_build = "0.0.0".into();
    let error = connect_error(build);
    let ProxyError::Handshake(failure) = &error else {
        panic!("构建不匹配应返回握手错误，实际为 {error}");
    };
    assert_eq!(failure.kind, HandshakeFailureKind::GameBuild);
    assert!(!GameProxyStatus::from(error.status()).writable());
}

#[test]
fn status_character_artifact_equipment_and_wear_roundtrip() {
    let agent = TestAgent::normal();
    let server = start(agent.clone());
    let mut session = connect(&server);

    let status = session
        .status()
        .unwrap_or_else(|error| panic!("状态请求失败：{error}"));
    assert_eq!(status, agent.status);

    let characters = session
        .characters()
        .unwrap_or_else(|error| panic!("角色枚举失败：{error}"));
    assert_eq!(characters, agent.characters);

    let artifacts = session
        .artifacts()
        .unwrap_or_else(|error| panic!("仓库枚举失败：{error}"));
    assert_eq!(artifacts, agent.artifacts);

    let equipment = session
        .equipment(11)
        .unwrap_or_else(|error| panic!("装备读取失败：{error}"));
    assert_eq!(equipment, agent.equipment);

    let command = WearCommand {
        character_guid: 11,
        slots: vec![WearSlotCommand {
            slot: ArtifactSlot::Flower,
            artifact_guid: 21,
            fingerprint: "fp-21".into(),
        }],
    };
    let result = session
        .wear(command)
        .unwrap_or_else(|error| panic!("穿戴命令失败：{error}"));
    assert_eq!(result, agent.wear);
    assert_eq!(result.slots[0].outcome, WearOutcome::Equipped);
}

#[test]
fn scene_and_team_events_are_buffered_across_requests() {
    let mut agent = TestAgent::normal();
    agent.events = vec![
        AgentEvent::SceneChanged { scene_id: 20_002 },
        AgentEvent::TeamChanged {
            members: vec![21, 22, 23, 24],
        },
        AgentEvent::UidReadable { uid: 800_000_001 },
    ];
    let server = start(agent.clone());
    let mut session = connect(&server);

    let status = session
        .status()
        .unwrap_or_else(|error| panic!("状态请求失败：{error}"));
    assert_eq!(status, agent.status);
    assert_eq!(
        session
            .next_event(TEST_REQUEST_TIMEOUT)
            .unwrap_or_else(|error| panic!("场景事件失败：{error}")),
        AgentEvent::SceneChanged { scene_id: 20_002 }
    );
    assert_eq!(
        session
            .next_event(TEST_REQUEST_TIMEOUT)
            .unwrap_or_else(|error| panic!("队伍事件失败：{error}")),
        AgentEvent::TeamChanged {
            members: vec![21, 22, 23, 24]
        }
    );
    assert_eq!(
        session
            .next_event(TEST_REQUEST_TIMEOUT)
            .unwrap_or_else(|error| panic!("UID 事件失败：{error}")),
        AgentEvent::UidReadable { uid: 800_000_001 }
    );
}

#[test]
fn malformed_frames_are_reported_without_panicking() {
    let error = connect_error(TestAgent {
        behavior: ServerBehavior::MalformedJsonHandshake,
        ..TestAgent::normal()
    });
    assert!(matches!(error, ProxyError::MalformedFrame(_)), "{error}");

    let error = connect_error(TestAgent {
        behavior: ServerBehavior::OversizedHandshake,
        ..TestAgent::normal()
    });
    assert!(matches!(error, ProxyError::FrameTooLarge { .. }), "{error}");

    let error = connect_error(TestAgent {
        behavior: ServerBehavior::TruncatedHandshake,
        ..TestAgent::normal()
    });
    assert_eq!(error, ProxyError::Disconnected);
}

#[test]
fn timeouts_and_disconnects_become_failed_results() {
    let error = connect_error(TestAgent {
        behavior: ServerBehavior::SilentHandshake,
        ..TestAgent::normal()
    });
    assert_eq!(error, ProxyError::Timeout);

    let server = start(TestAgent {
        behavior: ServerBehavior::SilentRequest,
        ..TestAgent::normal()
    });
    let mut session = connect(&server);
    assert_eq!(session.status(), Err(ProxyError::Timeout));
    assert_eq!(session.status(), Err(ProxyError::SessionClosed));

    let server = start(TestAgent {
        behavior: ServerBehavior::DisconnectAfterHandshake,
        ..TestAgent::normal()
    });
    let mut session = connect(&server);
    assert_eq!(session.status(), Err(ProxyError::Disconnected));
    assert!(!GameProxyStatus::Disconnected.writable());
}

#[test]
fn missing_pipe_and_status_probe_stay_read_only() {
    let path = format!(r"\\.\pipe\genshin-go-test-missing-{}", std::process::id());
    let Ok(client) = GameProxyClient::for_pipe(&path) else {
        panic!("测试管道名无效");
    };
    let client = client.with_timeouts(ProxyTimeouts {
        connect: Duration::from_millis(200),
        request: TEST_REQUEST_TIMEOUT,
    });
    assert!(matches!(client.connect(), Err(ProxyError::Connect(_))));
    assert!(matches!(
        client.handshake_status(),
        GameProxyStatus::Disconnected
    ));

    let server = start(TestAgent::normal());
    assert!(matches!(
        client_for(&server).handshake_status(),
        GameProxyStatus::Connected(_)
    ));
}

#[test]
fn named_pipe_port_caches_the_latest_handshake_status() {
    let server = start(TestAgent::normal());
    let port = NamedPipeGameProxyPort::new(client_for(&server));
    assert_eq!(port.status(), GameProxyStatus::Disconnected);
    port.refresh();
    assert!(matches!(port.status(), GameProxyStatus::Connected(_)));
    assert!(port.status().writable());
    assert_eq!(port.active_uid().as_deref(), Some("800000000"));
}

#[test]
fn named_pipe_port_resolves_artifacts_wears_and_refreshes_equipment() {
    let agent = TestAgent::normal();
    let path = format!(r"\\.\pipe\genshin-go-test-port-{}", std::process::id());
    let client = || {
        GameProxyClient::for_pipe(&path)
            .unwrap_or_else(|error| panic!("测试管道无效：{error}"))
            .with_timeouts(ProxyTimeouts {
                connect: Duration::from_secs(1),
                request: TEST_REQUEST_TIMEOUT,
            })
    };

    {
        let server = TestServer::start_at(&path, agent.clone())
            .unwrap_or_else(|error| panic!("测试服务端启动失败：{error}"));
        let port = NamedPipeGameProxyPort::new(client());
        port.refresh();
        assert_eq!(port.active_uid().as_deref(), Some("800000000"));
        drop(server);
    }
    {
        let server = TestServer::start_at(&path, agent.clone())
            .unwrap_or_else(|error| panic!("测试服务端启动失败：{error}"));
        let port = NamedPipeGameProxyPort::new(client());
        assert_eq!(
            port.artifacts()
                .unwrap_or_else(|error| panic!("仓库读取失败：{error}")),
            agent.artifacts
        );
        drop(server);
    }
    {
        let server = TestServer::start_at(&path, agent.clone())
            .unwrap_or_else(|error| panic!("测试服务端启动失败：{error}"));
        let port = NamedPipeGameProxyPort::new(client());
        let report = port
            .wear(DomainWearCommand {
                character_guid: 11,
                slots: vec![DomainWearSlotCommand {
                    slot: ArtifactSlot::Flower,
                    artifact_guid: 21,
                    fingerprint: "fp-21".into(),
                }],
            })
            .unwrap_or_else(|error| panic!("穿戴失败：{error}"));
        assert_eq!(report.slots.len(), 1);
        assert_eq!(report.slots[0].status, WearSlotStatus::Equipped);
        drop(server);
    }
    {
        let server = TestServer::start_at(&path, agent)
            .unwrap_or_else(|error| panic!("测试服务端启动失败：{error}"));
        let port = NamedPipeGameProxyPort::new(client());
        assert_eq!(
            port.equipment(11)
                .unwrap_or_else(|error| panic!("装备刷新失败：{error}")),
            vec![EquippedSlot {
                slot: ArtifactSlot::Flower,
                artifact_guid: 21,
            }]
        );
        drop(server);
    }
}

#[test]
fn wear_on_a_dropped_pipe_reports_each_slot_as_failed_without_retrying() {
    let server = start(TestAgent {
        behavior: ServerBehavior::DisconnectAfterHandshake,
        ..TestAgent::normal()
    });
    let port = NamedPipeGameProxyPort::new(client_for(&server));
    let report = port
        .wear(DomainWearCommand {
            character_guid: 11,
            slots: vec![
                DomainWearSlotCommand {
                    slot: ArtifactSlot::Flower,
                    artifact_guid: 21,
                    fingerprint: "fp-21".into(),
                },
                DomainWearSlotCommand {
                    slot: ArtifactSlot::Plume,
                    artifact_guid: 22,
                    fingerprint: "fp-22".into(),
                },
            ],
        })
        .unwrap_or_else(|error| panic!("断管时不应返回整单错误：{error}"));
    assert_eq!(report.slots.len(), 2);
    assert!(
        report
            .slots
            .iter()
            .all(|slot| slot.status == WearSlotStatus::Failed && !slot.detail.is_empty())
    );
}

#[test]
fn test_server_can_restart_on_the_same_pipe_name() {
    let path = format!(r"\\.\pipe\genshin-go-test-restart-{}", std::process::id());
    {
        let server = TestServer::start_at(&path, TestAgent::normal())
            .unwrap_or_else(|error| panic!("首次启动失败：{error}"));
        let _session = connect(&server);
    }
    let server = TestServer::start_at(&path, TestAgent::normal())
        .unwrap_or_else(|error| panic!("重启失败：{error}"));
    let _session = connect(&server);
}

#[test]
fn named_pipe_port_tracks_scene_team_events_and_clears_on_disconnect() {
    let mut agent = TestAgent::normal();
    agent.events = vec![
        AgentEvent::SceneChanged { scene_id: 20_005 },
        AgentEvent::TeamChanged {
            members: vec![11, 12],
        },
    ];
    let server = start(agent);
    let port = NamedPipeGameProxyPort::new(client_for(&server));
    port.refresh();
    assert!(port.status().writable());
    assert_eq!(port.active_uid().as_deref(), Some("800000000"));
    assert_eq!(port.scene_id(), Some(20_005));
    assert_eq!(port.team(), vec![11, 12]);
    assert!(port.event_revision() > 0);
    let events = port.drain_events();
    assert!(events.contains(&AgentEvent::UidReadable { uid: 800_000_000 }));
    assert!(events.contains(&AgentEvent::SceneChanged { scene_id: 20_005 }));
    assert!(events.contains(&AgentEvent::TeamChanged {
        members: vec![11, 12]
    }));
    assert_eq!(port.drain_events(), Vec::new());

    port.disconnect();
    assert_eq!(port.status(), GameProxyStatus::Disconnected);
    assert_eq!(port.active_uid(), None);
    assert_eq!(port.scene_id(), None);
    assert_eq!(port.team(), Vec::<u64>::new());
}
