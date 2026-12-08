use super::*;
use crate::game_proxy::GameProxyStatus;

fn hello() -> HelloInfo {
    HelloInfo {
        agent_version: "0.1.0".into(),
        protocol_version: AGENT_PROTOCOL_VERSION.into(),
        game_build: "7.2.0".into(),
        uid: Some(800_000_000),
        uid_readable: true,
    }
}

fn status() -> AgentStatus {
    AgentStatus {
        uid: Some(800_000_000),
        uid_readable: true,
        scene_id: Some(10_001),
        team: vec![1, 2, 3, 4],
    }
}

fn characters() -> Vec<Character> {
    vec![Character {
        guid: 11,
        config_id: 1000,
        name: "旅行者".into(),
        level: 90,
        constellation: 6,
        talents: TalentLevels {
            normal_attack: 10,
            elemental_skill: 10,
            elemental_burst: 10,
        },
    }]
}

fn artifacts() -> Vec<Artifact> {
    vec![Artifact {
        guid: 21,
        config_id: 2000,
        set_id: 150,
        slot: ArtifactSlot::Flower,
        level: 20,
        rarity: 5,
        main_stat: "hp".into(),
        sub_stats: vec!["crit_rate".into(), "crit_damage".into()],
        equipped_by: None,
        locked: true,
        fingerprint: "fp-21".into(),
    }]
}

fn equipment() -> CharacterEquipment {
    CharacterEquipment {
        character_guid: 11,
        artifacts: vec![EquippedArtifact {
            slot: ArtifactSlot::Flower,
            guid: 21,
            fingerprint: "fp-21".into(),
        }],
    }
}

fn wear() -> WearResult {
    WearResult {
        character_guid: 11,
        slots: vec![WearSlotResult {
            slot: ArtifactSlot::Flower,
            outcome: WearOutcome::Equipped,
            detail: None,
        }],
    }
}

fn sample_envelopes() -> Vec<Envelope> {
    vec![
        Envelope::request(1, ProxyRequest::Hello),
        Envelope::request(2, ProxyRequest::Status),
        Envelope::request(3, ProxyRequest::ListCharacters),
        Envelope::request(4, ProxyRequest::ListArtifacts),
        Envelope::request(5, ProxyRequest::CurrentEquipment { character_guid: 11 }),
        Envelope::request(
            6,
            ProxyRequest::Wear(WearCommand {
                character_guid: 11,
                slots: vec![WearSlotCommand {
                    slot: ArtifactSlot::Flower,
                    artifact_guid: 21,
                    fingerprint: "fp-21".into(),
                }],
            }),
        ),
        Envelope::response(1, ProxyResponse::Hello(hello())),
        Envelope::response(2, ProxyResponse::Status(status())),
        Envelope::response(3, ProxyResponse::Characters(characters())),
        Envelope::response(4, ProxyResponse::Artifacts(artifacts())),
        Envelope::response(5, ProxyResponse::Equipment(equipment())),
        Envelope::response(6, ProxyResponse::Wear(wear())),
        Envelope::event(AgentEvent::UidReadable { uid: 800_000_000 }),
        Envelope::event(AgentEvent::SceneChanged { scene_id: 10_001 }),
        Envelope::event(AgentEvent::TeamChanged {
            members: vec![11, 12, 13, 14],
        }),
    ]
}

#[test]
fn every_message_roundtrips_through_one_frame() {
    for envelope in sample_envelopes() {
        let frame = match encode_frame(&envelope) {
            Ok(frame) => frame,
            Err(error) => panic!("编码失败：{error}"),
        };
        let decoded = match decode_frame(&frame) {
            Ok(decoded) => decoded,
            Err(error) => panic!("解码失败：{error}"),
        };
        assert_eq!(decoded, envelope);
    }
}

#[test]
fn incremental_decoder_handles_every_split_and_coalesced_frames() {
    let envelopes = sample_envelopes();
    let mut stream = Vec::new();
    for envelope in &envelopes {
        let Ok(frame) = encode_frame(envelope) else {
            panic!("编码失败");
        };
        stream.extend_from_slice(&frame);
    }

    let mut decoder = FrameDecoder::new();
    let mut collected = Vec::new();
    for byte in &stream {
        let Ok(frames) = decoder.feed(std::slice::from_ref(byte)) else {
            panic!("逐字节解码失败");
        };
        collected.extend(frames);
    }
    assert_eq!(collected, envelopes);
    assert!(decoder.finish().is_ok());

    let mut decoder = FrameDecoder::new();
    let Ok(frames) = decoder.feed(&stream) else {
        panic!("整段解码失败");
    };
    assert_eq!(frames, envelopes);
}

#[test]
fn decoder_rejects_truncated_frames_on_finish() {
    let Ok(frame) = encode_frame(&Envelope::request(1, ProxyRequest::Hello)) else {
        panic!("编码失败");
    };
    let mut decoder = FrameDecoder::new();
    let Ok(_) = decoder.feed(&frame[..frame.len() - 1]) else {
        panic!("半帧不应提前报错");
    };
    assert!(matches!(
        decoder.finish(),
        Err(ProxyError::MalformedFrame(_))
    ));
}

#[test]
fn decoder_rejects_zero_oversized_and_inconsistent_lengths() {
    let mut decoder = FrameDecoder::with_limit(8);
    let zero = [0_u8; 4];
    assert!(matches!(
        decoder.feed(&zero),
        Err(ProxyError::MalformedFrame(_))
    ));

    let mut decoder = FrameDecoder::with_limit(8);
    let oversized = [9_u8, 0, 0, 0];
    assert!(matches!(
        decoder.feed(&oversized),
        Err(ProxyError::FrameTooLarge { size: 9, max: 8 })
    ));

    let Ok(frame) = encode_frame(&Envelope::request(1, ProxyRequest::Hello)) else {
        panic!("编码失败");
    };
    let mut shorter = frame[..frame.len() - 1].to_vec();
    shorter[0] = shorter[0].wrapping_sub(1);
    assert!(matches!(
        decode_frame(&shorter),
        Err(ProxyError::MalformedFrame(_))
    ));
}

#[test]
fn decoder_rejects_bad_json_and_missing_handshake_fields() {
    let payload = b"{{{";
    let mut frame = u32::try_from(payload.len())
        .unwrap_or_default()
        .to_le_bytes()
        .to_vec();
    frame.extend_from_slice(payload);
    assert!(matches!(
        decode_frame(&frame),
        Err(ProxyError::MalformedFrame(_))
    ));

    let payload = br#"{"protocol":"1","id":1,"message":{"kind":"response","op":"hello"}}"#;
    let Ok(length) = u32::try_from(payload.len()) else {
        panic!("测试夹具过长");
    };
    let mut frame = length.to_le_bytes().to_vec();
    frame.extend_from_slice(payload);
    assert!(matches!(
        decode_frame(&frame),
        Err(ProxyError::MalformedFrame(_))
    ));
}

#[test]
fn envelope_protocol_check_is_distinguishable() {
    let envelope = Envelope {
        protocol: "2".into(),
        id: Some(1),
        message: Message::Request(ProxyRequest::Hello),
    };
    assert_eq!(
        envelope.ensure_protocol(AGENT_PROTOCOL_VERSION),
        Err(ProxyError::ProtocolVersionMismatch {
            reported: "2".into(),
            expected: AGENT_PROTOCOL_VERSION.into(),
        })
    );
    assert!(
        Envelope::request(1, ProxyRequest::Hello)
            .ensure_protocol(AGENT_PROTOCOL_VERSION)
            .is_ok()
    );
}

#[test]
fn handshake_policy_accepts_matching_agents() {
    let policy = HandshakePolicy::default();
    assert_eq!(
        policy.validate(&hello(), AGENT_PROTOCOL_VERSION),
        HandshakeOutcome::Accepted(hello())
    );
    assert!(matches!(
        GameProxyStatus::from(policy.validate(&hello(), AGENT_PROTOCOL_VERSION).status()),
        GameProxyStatus::Connected(_)
    ));
}

#[test]
fn handshake_policy_distinguishes_protocol_and_build_mismatches() {
    let policy = HandshakePolicy::default();
    let mut protocol = hello();
    protocol.protocol_version = "2".into();
    let rejected = policy.validate(&protocol, "2");
    let HandshakeOutcome::Rejected(failure) = &rejected else {
        panic!("协议不匹配应被拒绝");
    };
    assert_eq!(failure.kind, HandshakeFailureKind::Protocol);
    assert_eq!(failure.supported_protocol, AGENT_PROTOCOL_VERSION);
    let status = GameProxyStatus::from(rejected.status());
    assert_eq!(status.label(), "版本不匹配");
    assert!(!status.writable());
    assert!(status.read_only_hint().is_some());

    let mut build = hello();
    build.game_build = "0.0.0".into();
    let rejected = policy.validate(&build, AGENT_PROTOCOL_VERSION);
    let HandshakeOutcome::Rejected(failure) = &rejected else {
        panic!("构建不匹配应被拒绝");
    };
    assert_eq!(failure.kind, HandshakeFailureKind::GameBuild);
    assert_eq!(failure.game_build, "0.0.0");
    assert!(!GameProxyStatus::from(rejected.status()).writable());
}

#[test]
fn handshake_policy_rejects_inconsistent_uid_and_envelope_versions() {
    let policy = HandshakePolicy::default();
    let mut inconsistent = hello();
    inconsistent.uid = None;
    let rejected = policy.validate(&inconsistent, AGENT_PROTOCOL_VERSION);
    let HandshakeOutcome::Rejected(failure) = &rejected else {
        panic!("UID 状态不一致应被拒绝");
    };
    assert_eq!(failure.kind, HandshakeFailureKind::Inconsistent);
    assert!(matches!(
        GameProxyStatus::from(rejected.status()),
        GameProxyStatus::VersionMismatch(_)
    ));

    let rejected = policy.validate(&hello(), "2");
    let HandshakeOutcome::Rejected(failure) = &rejected else {
        panic!("信封协议不一致应被拒绝");
    };
    assert_eq!(failure.kind, HandshakeFailureKind::Inconsistent);
}

#[test]
fn proxy_errors_map_to_readonly_statuses() {
    let policy = HandshakePolicy::default();
    let mut protocol = hello();
    protocol.protocol_version = "2".into();
    let HandshakeOutcome::Rejected(failure) = policy.validate(&protocol, "2") else {
        panic!("协议不匹配应被拒绝");
    };
    let mismatch = ProxyError::Handshake(Box::new(failure));
    let status = GameProxyStatus::from(mismatch.status());
    assert_eq!(status.label(), "版本不匹配");
    assert!(!status.writable());

    for error in [
        ProxyError::Timeout,
        ProxyError::Disconnected,
        ProxyError::SessionClosed,
        ProxyError::Connect("缺失".into()),
        ProxyError::MalformedFrame("坏帧".into()),
    ] {
        assert!(matches!(
            GameProxyStatus::from(error.status()),
            GameProxyStatus::Disconnected
        ));
        assert!(!GameProxyStatus::from(error.status()).writable());
    }
}

#[test]
fn local_pipe_paths_are_validated() {
    assert_eq!(
        validate_local_pipe_path(DEFAULT_PIPE_PATH),
        Ok(DEFAULT_PIPE_PATH.to_owned())
    );
    assert!(validate_local_pipe_path(r"\\.\PIPE\custom-name_1").is_ok());
    for invalid in [
        r"\\server\pipe\genshin-go-agent",
        r"C:\pipe\genshin-go-agent",
        r"\\.\pipe\",
        r"\\.\pipe\..\escape",
        r"\\.\pipe\sub\name",
        r"\\.\pipe\bad\nname",
    ] {
        assert!(
            matches!(
                validate_local_pipe_path(invalid),
                Err(ProxyError::Connect(_))
            ),
            "{invalid} 应被拒绝"
        );
    }
}
