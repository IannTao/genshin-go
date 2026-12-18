//! Decrypts captured login traffic and verifies the reported game UID.
//!
//! Field numbers follow the reviewed `GetPlayerTokenRsp` layouts: 7.2
//! (<https://github.com/MeChen618/AstaPS/blob/a49f51aa6f2787ffbc25cee46801b70dee860d23/src/main/proto/GetPlayerTokenRsp.proto>)
//! and 7.3 (uid 9, retcode 11, server_rand_key 253, key_id 551). Other builds
//! fall back to structural discovery anchored on the RSA seed.

use std::{collections::BTreeSet, fmt};

use auto_artifactarium::{
    GameSniffer,
    r#gen::protos::PacketHead,
    wire::{self, Field, Value},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use prost::Message;

#[cfg(test)]
use super::login_keys::DispatchKeys;
#[cfg(test)]
use auto_artifactarium::GamePacket;

const GAME_UID_FIELD: u32 = 9;
const RETCODE_FIELD: u32 = 14;
const KEY_ID_FIELD: u32 = 440;
const SERVER_SEED_FIELD: u32 = 477;
const V7_3_RETCODE_FIELD: u32 = 11;
const V7_3_KEY_ID_FIELD: u32 = 551;
const V7_3_SERVER_SEED_FIELD: u32 = 253;
const MIN_GAME_UID: u64 = 100_000_000;

#[derive(Clone, Copy)]
struct LoginLayout {
    uid: u32,
    retcode: u32,
    key_id: u32,
    server_seed: u32,
}

const REVIEWED_7_2: LoginLayout = LoginLayout {
    uid: GAME_UID_FIELD,
    retcode: RETCODE_FIELD,
    key_id: KEY_ID_FIELD,
    server_seed: SERVER_SEED_FIELD,
};

const REVIEWED_7_3: LoginLayout = LoginLayout {
    uid: GAME_UID_FIELD,
    retcode: V7_3_RETCODE_FIELD,
    key_id: V7_3_KEY_ID_FIELD,
    server_seed: V7_3_SERVER_SEED_FIELD,
};
/// CN game UIDs are nine digits; ten-digit accounts only appear in newer regions.
const PREFERRED_UID_LIMIT: u64 = 1_000_000_000;
/// RSA-2048 ciphertext size of the base64 `server_rand_key` field.
const RSA_CIPHERTEXT_BYTES: usize = 256;
/// Login RSA keys bundled with the reviewed client build.
const LOGIN_KEY_IDS: [u32; 2] = [4, 5];

/// A successful login response whose server seed was verified with an embedded RSA key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoginResponse {
    uid: u32,
    key_id: u32,
}

impl LoginResponse {
    /// Returns the verified game UID carried by the login response.
    #[must_use]
    pub const fn uid(self) -> u32 {
        self.uid
    }

    /// Returns the login key the server used to encrypt its seed.
    #[must_use]
    pub const fn key_id(self) -> u32 {
        self.key_id
    }
}

/// A command that was not accepted as a verified login response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginError {
    /// The command is not a player token response.
    NotLoginResponse,
    /// The server returned a non-zero login result code.
    LoginRejected {
        /// The server result code.
        retcode: u32,
    },
    /// The token response fields are inconsistent or cannot be verified.
    Invalid(String),
}

impl fmt::Display for LoginError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotLoginResponse => write!(formatter, "命令不是登录响应"),
            Self::LoginRejected { retcode } => {
                write!(formatter, "登录被服务器拒绝：retcode {retcode}")
            }
            Self::Invalid(reason) => write!(formatter, "登录响应无效：{reason}"),
        }
    }
}

impl std::error::Error for LoginError {}

/// Incrementally decrypts captured UDP frames until a verified login response appears.
///
/// The ordinary launch path feeds the combined [`super::pipeline::Pipeline`];
/// this decoder remains the focused seam for login unit tests.
#[cfg(test)]
pub struct LoginDecoder {
    sniffer: GameSniffer,
    response: Option<LoginResponse>,
}

#[cfg(test)]
impl LoginDecoder {
    /// Creates a decoder from an already loaded dispatch key table.
    #[must_use]
    pub fn from_keys(keys: &DispatchKeys) -> Self {
        Self {
            sniffer: GameSniffer::new().set_initial_keys(keys.keys().clone()),
            response: None,
        }
    }

    /// Feeds one captured Ethernet frame and returns the verified response once decoded.
    pub fn receive_frame(&mut self, frame: Vec<u8>) -> Result<Option<LoginResponse>, LoginError> {
        if let Some(response) = self.response {
            return Ok(Some(response));
        }

        let Some(packet) = self.sniffer.receive_packet(frame) else {
            return Ok(None);
        };
        let GamePacket::Commands(commands) = packet else {
            return Ok(None);
        };

        let mut last_error = None;
        for command in commands {
            match parse_login_response(&self.sniffer, &command.proto_data) {
                Ok(response) => {
                    self.response = Some(response);
                    return Ok(Some(response));
                }
                Err(LoginError::NotLoginResponse) => {}
                Err(error) => last_error = Some(error),
            }
        }
        match last_error {
            Some(error) => Err(error),
            None => Ok(None),
        }
    }
}

/// Reads the player UID the game server puts in every command header.
///
/// Unlike the token response body, the command header layout is not scrambled
/// between game versions, so this identifies the session even when the token
/// response fields move or the client's first packet is missed.
pub fn header_uid(proto_header: &[u8]) -> Option<u32> {
    let header = PacketHead::decode(proto_header).ok()?;
    (u64::from(header.user_id) >= MIN_GAME_UID).then_some(header.user_id)
}

pub fn parse_login_response(
    sniffer: &GameSniffer,
    data: &[u8],
) -> Result<LoginResponse, LoginError> {
    let Ok(fields) = wire::fields(data) else {
        return Err(LoginError::NotLoginResponse);
    };
    if let Some(layout) = reviewed_layout(&fields) {
        parse_reviewed_layout(sniffer, &fields, layout)
    } else {
        parse_discovered_layout(sniffer, &fields)
    }
}

fn reviewed_layout(fields: &[Field<'_>]) -> Option<LoginLayout> {
    [REVIEWED_7_2, REVIEWED_7_3]
        .into_iter()
        .find(|layout| has_reviewed_layout(fields, *layout))
}

fn has_reviewed_layout(fields: &[Field<'_>], layout: LoginLayout) -> bool {
    let mut present = [false; 4];
    for field in fields {
        if field.number == layout.uid {
            present[0] = true;
        } else if field.number == layout.retcode {
            present[1] = true;
        } else if field.number == layout.key_id {
            present[2] = true;
        } else if field.number == layout.server_seed {
            present[3] = true;
        }
    }
    present.into_iter().all(|found| found)
}

fn parse_reviewed_layout(
    sniffer: &GameSniffer,
    fields: &[Field<'_>],
    layout: LoginLayout,
) -> Result<LoginResponse, LoginError> {
    let mut uid = None;
    let mut retcode = None;
    let mut key_id = None;
    let mut server_seed = None;
    for field in fields {
        if field.number == layout.uid {
            set_varint(&mut uid, &field.value, "游戏 UID")?;
        } else if field.number == layout.retcode {
            set_varint(&mut retcode, &field.value, "结果码")?;
        } else if field.number == layout.key_id {
            set_varint(&mut key_id, &field.value, "密钥编号")?;
        } else if field.number == layout.server_seed {
            set_bytes(&mut server_seed, &field.value)?;
        }
    }

    let retcode =
        u32::try_from(retcode.ok_or_else(|| LoginError::Invalid("缺少结果码".to_owned()))?)
            .map_err(|_| LoginError::Invalid("结果码超出 u32 范围".to_owned()))?;
    if retcode != 0 {
        return Err(LoginError::LoginRejected { retcode });
    }

    let uid = u32::try_from(uid.ok_or_else(|| LoginError::Invalid("缺少游戏 UID".to_owned()))?)
        .map_err(|_| LoginError::Invalid("游戏 UID 超出 u32 范围".to_owned()))?;
    if u64::from(uid) < MIN_GAME_UID {
        return Err(LoginError::Invalid(format!(
            "游戏 UID {uid} 不是可信的正式账号 UID"
        )));
    }

    let key_id =
        u32::try_from(key_id.ok_or_else(|| LoginError::Invalid("缺少密钥编号".to_owned()))?)
            .map_err(|_| LoginError::Invalid("密钥编号超出 u32 范围".to_owned()))?;
    let encrypted = BASE64_STANDARD
        .decode(
            server_seed
                .ok_or_else(|| LoginError::Invalid("缺少服务器种子".to_owned()))?
                .as_slice(),
        )
        .map_err(|error| LoginError::Invalid(format!("服务器种子不是有效 Base64：{error}")))?;
    if !sniffer.verify_login_seed(key_id, &encrypted) {
        return Err(LoginError::Invalid(format!(
            "服务器种子无法用登录密钥 {key_id} 校验"
        )));
    }

    Ok(LoginResponse { uid, key_id })
}

/// Recognizes a token response whose field numbers moved in a later build.
///
/// Only the shape is assumed: a RSA-verifiable base64 server seed plus exactly
/// one game-UID-sized varint. The reviewed layout above stays authoritative
/// when its fields are present, so this only covers versions that reshuffle the
/// token message itself.
fn parse_discovered_layout(
    sniffer: &GameSniffer,
    fields: &[Field<'_>],
) -> Result<LoginResponse, LoginError> {
    let mut key_id = None;
    let mut seed_candidate = false;
    let mut uids = BTreeSet::new();
    for field in fields {
        match field.value {
            Value::LengthDelimited(bytes) => {
                if !(340..=344).contains(&bytes.len()) {
                    continue;
                }
                let Ok(decoded) = BASE64_STANDARD.decode(bytes) else {
                    continue;
                };
                if decoded.len() != RSA_CIPHERTEXT_BYTES {
                    continue;
                }
                seed_candidate = true;
                if let Some(found) = LOGIN_KEY_IDS
                    .into_iter()
                    .find(|id| sniffer.verify_login_seed(*id, &decoded))
                {
                    key_id = Some(found);
                }
            }
            Value::Varint(value) if (MIN_GAME_UID..=u64::from(u32::MAX)).contains(&value) => {
                if let Ok(uid) = u32::try_from(value) {
                    uids.insert(uid);
                }
            }
            _ => {}
        }
    }
    let Some(key_id) = key_id else {
        if seed_candidate {
            log::warn!("内置抓包发现候选登录种子，但无法用内置 RSA 密钥校验");
        }
        return Err(LoginError::NotLoginResponse);
    };
    // Server timestamps also fall in the 32-bit range, so prefer the narrower
    // nine-digit game-UID space before considering a ten-digit account.
    let preferred: Vec<u32> = uids
        .iter()
        .copied()
        .filter(|uid| u64::from(*uid) < PREFERRED_UID_LIMIT)
        .collect();
    let uid = match (preferred.as_slice(), uids.len()) {
        ([uid], _) => *uid,
        (_, 1) => uids.iter().next().copied().unwrap_or_default(),
        _ => {
            return Err(LoginError::Invalid(format!(
                "登录响应无法唯一确定游戏 UID：候选 {uids:?}"
            )));
        }
    };
    log::info!("内置抓包按结构识别登录响应：UID {uid}，密钥 {key_id}");
    Ok(LoginResponse { uid, key_id })
}

fn set_varint(slot: &mut Option<u64>, value: &Value<'_>, name: &str) -> Result<(), LoginError> {
    let Value::Varint(value) = value else {
        return Err(LoginError::Invalid(format!("{name}字段类型异常")));
    };
    if slot.replace(*value).is_some() {
        return Err(LoginError::Invalid(format!("{name}字段重复")));
    }
    Ok(())
}

fn set_bytes(slot: &mut Option<Vec<u8>>, value: &Value<'_>) -> Result<(), LoginError> {
    let Value::LengthDelimited(value) = value else {
        return Err(LoginError::Invalid("服务器种子字段类型异常".to_owned()));
    };
    if slot.replace(value.to_vec()).is_some() {
        return Err(LoginError::Invalid("服务器种子字段重复".to_owned()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::login_keys::KeyTableError;
    use crate::capture::test_wire::{bytes_field, message, varint_field};
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct LoginFixture {
        version: u16,
        expected_uid: u32,
        frames: Vec<String>,
    }

    fn token_body(uid: u64, retcode: u32, key_id: u32, seed: &[u8]) -> Vec<u8> {
        message([
            varint_field(GAME_UID_FIELD, uid),
            varint_field(RETCODE_FIELD, u64::from(retcode)),
            varint_field(KEY_ID_FIELD, u64::from(key_id)),
            bytes_field(SERVER_SEED_FIELD, seed),
        ])
    }

    fn decoder() -> Result<LoginDecoder, KeyTableError> {
        Ok(LoginDecoder::from_keys(&DispatchKeys::load(None)?))
    }

    #[test]
    fn command_header_uid_is_extracted_without_the_token_body() {
        let header = PacketHead {
            user_id: 249_917_230,
            ..Default::default()
        };
        let bytes = header.encode_to_vec();
        assert_eq!(header_uid(&bytes), Some(249_917_230));

        let empty = PacketHead::default();
        let bytes = empty.encode_to_vec();
        assert_eq!(header_uid(&bytes), None);
        assert_eq!(header_uid(&[0xFF]), None);
    }

    #[test]
    fn login_seed_discovery_reads_only_length_delimited_fields() {
        // Base64 RSA-2048 (PKCS#1 v1.5) ciphertext of the fixed seed
        // 123456789, encrypted with the vendored login key 4.
        const FIXED_SEED: &str = concat!(
            "mz8JGleSACbmr5PIruGvWbzS5k35fTD53H9RmmW23yXzeKZ91+IHCTADnJY/2StJ",
            "rf5GVHlv2mcixcFoZelVKbG+aIGY5ibXYF5HhtSzoYy4wXj1LrxJi3liNlNhqXtkP",
            "PDVEqp67g2yRUzzJ0CsLPygiOSXwPZwEw419ltqpU0F/nbfnBe46WneFa9fTOC2pj",
            "CBvp2IQaY5tUBqGnFC3FpcBTzJZcQ1SjXhRwFY0eEOqqk2/fDTS/U/2O1A9Xq17RF",
            "aFsvZ+kN+sAiFDaQXlck5k0RafsB3AVKjwRqrZQ98D8dvnwfy+x5KllBK3QAJodGb",
            "XJ+IvQzK4LGSv2+msg=="
        );
        let body = message([
            varint_field(9, 800_000_001),
            bytes_field(14, b"not a ciphertext"),
            bytes_field(477, FIXED_SEED.as_bytes()),
        ]);
        assert_eq!(
            GameSniffer::new().discover_login_seeds(&body),
            Some(vec![123_456_789])
        );
        assert_eq!(
            GameSniffer::new().discover_login_seeds(&varint_field(9, 800_000_001)),
            None
        );
    }

    #[test]
    fn moved_token_fields_are_discovered_from_the_rsa_seed()
    -> Result<(), Box<dyn std::error::Error>> {
        use rsa::{PrivateKey, PublicKey, pkcs1::DecodeRsaPrivateKey};

        let private = PrivateKey::from_pkcs1_pem(include_str!(
            "../../../../vendor/auto-artifactarium/keys/private_key_4.pem"
        ))?;
        let encrypted =
            PublicKey::from(&private).pkcs1v15_encrypt(&123_456_789u64.to_be_bytes())?;
        let body = message([
            varint_field(7, 249_917_230),
            varint_field(20, 0),
            varint_field(99, 4),
            bytes_field(888, BASE64_STANDARD.encode(encrypted).as_bytes()),
        ]);

        let response = parse_login_response(&GameSniffer::new(), &body)?;
        assert_eq!(response.uid(), 249_917_230);
        assert_eq!(response.key_id(), 4);
        Ok(())
    }

    #[test]
    fn discovered_uid_must_be_unique() -> Result<(), Box<dyn std::error::Error>> {
        use rsa::{PrivateKey, PublicKey, pkcs1::DecodeRsaPrivateKey};

        let private = PrivateKey::from_pkcs1_pem(include_str!(
            "../../../../vendor/auto-artifactarium/keys/private_key_4.pem"
        ))?;
        let encrypted =
            PublicKey::from(&private).pkcs1v15_encrypt(&123_456_789u64.to_be_bytes())?;
        let body = message([
            varint_field(7, 249_917_230),
            varint_field(8, 349_917_230),
            varint_field(99, 4),
            bytes_field(888, BASE64_STANDARD.encode(encrypted).as_bytes()),
        ]);

        let Err(error) = parse_login_response(&GameSniffer::new(), &body) else {
            panic!("ambiguous UID candidates were accepted");
        };
        assert!(matches!(error, LoginError::Invalid(reason) if reason.contains("唯一")));
        Ok(())
    }

    #[test]
    fn recorded_login_handshake_decodes_to_verified_uid() -> Result<(), Box<dyn std::error::Error>>
    {
        let fixture: LoginFixture =
            serde_json::from_str(include_str!("testdata/login_handshake.json"))?;
        let keys = DispatchKeys::load(None)?;
        assert!(keys.keys().contains_key(&fixture.version));
        let mut decoder = LoginDecoder::from_keys(&keys);
        assert_ne!(fixture.frames.len(), 0);

        let mut response = None;
        for frame in fixture.frames {
            let frame = BASE64_STANDARD.decode(frame.as_bytes())?;
            if let Some(decoded) = decoder.receive_frame(frame)? {
                response = Some(decoded);
                break;
            }
        }

        let Some(response) = response else {
            panic!("夹具应包含可解出的登录响应");
        };
        assert_eq!(response.uid(), fixture.expected_uid);
        assert_eq!(response.key_id(), 4);
        Ok(())
    }

    #[test]
    fn rejected_and_unverifiable_login_responses_are_not_accepted() {
        let sniffer = GameSniffer::new();
        let cases = [
            token_body(800_000_001, 1, 4, b"seed"),
            token_body(99_999_999, 0, 4, b"seed"),
            token_body(800_000_001, 0, 9, b"seed"),
            token_body(800_000_001, 0, 4, b"not base64!"),
            token_body(800_000_001, 0, 4, b"AAAAAAAAAAA="),
        ];
        for body in cases {
            let Err(error) = parse_login_response(&sniffer, &body) else {
                panic!("登录响应应被拒绝");
            };
            assert!(matches!(
                error,
                LoginError::LoginRejected { .. } | LoginError::Invalid(_)
            ));
        }
    }

    #[test]
    fn duplicate_or_mistyped_identity_fields_are_rejected() {
        let sniffer = GameSniffer::new();
        let duplicate = message([
            token_body(800_000_001, 0, 4, b"seed"),
            varint_field(GAME_UID_FIELD, 800_000_002),
        ]);
        let Err(error) = parse_login_response(&sniffer, &duplicate) else {
            panic!("重复 UID 应被拒绝");
        };
        assert!(matches!(error, LoginError::Invalid(reason) if reason.contains("重复")));

        let mistyped = message([
            token_body(800_000_001, 0, 4, b"seed"),
            bytes_field(GAME_UID_FIELD, b"800000001"),
        ]);
        let Err(error) = parse_login_response(&sniffer, &mistyped) else {
            panic!("错误字段类型应被拒绝");
        };
        assert!(matches!(error, LoginError::Invalid(reason) if reason.contains("类型异常")));
    }

    #[test]
    fn arbitrary_commands_are_not_login_responses() {
        let sniffer = GameSniffer::new();
        let body = varint_field(1, 42);
        assert_eq!(
            parse_login_response(&sniffer, &body),
            Err(LoginError::NotLoginResponse)
        );
    }

    #[test]
    fn malformed_frames_are_ignored() -> Result<(), Box<dyn std::error::Error>> {
        let mut decoder = decoder()?;
        assert_eq!(decoder.receive_frame(vec![0; 12])?, None);
        Ok(())
    }

    #[test]
    fn reviewed_7_3_layout_verifies_seed_and_rejects_nonzero_retcode()
    -> Result<(), Box<dyn std::error::Error>> {
        use rsa::{PublicKey, pkcs1::DecodeRsaPrivateKey};

        let private = rsa::PrivateKey::from_pkcs1_pem(include_str!(
            "../../../../vendor/auto-artifactarium/keys/private_key_4.pem"
        ))?;
        let encrypted =
            PublicKey::from(&private).pkcs1v15_encrypt(&123_456_789u64.to_be_bytes())?;
        let encoded = BASE64_STANDARD.encode(encrypted);
        let body = message([
            bytes_field(5, b"900000002"),
            varint_field(GAME_UID_FIELD, 249_917_230),
            varint_field(V7_3_RETCODE_FIELD, 0),
            varint_field(14, 123_456_789),
            bytes_field(V7_3_SERVER_SEED_FIELD, encoded.as_bytes()),
            varint_field(V7_3_KEY_ID_FIELD, 4),
        ]);
        let sniffer = GameSniffer::new();
        let response = parse_login_response(&sniffer, &body)?;
        assert_eq!(response.uid(), 249_917_230);
        assert_eq!(response.key_id(), 4);

        let rejected = message([
            bytes_field(5, b"900000002"),
            varint_field(GAME_UID_FIELD, 249_917_230),
            varint_field(V7_3_RETCODE_FIELD, 1),
            bytes_field(V7_3_SERVER_SEED_FIELD, encoded.as_bytes()),
            varint_field(V7_3_KEY_ID_FIELD, 4),
        ]);
        let Err(error) = parse_login_response(&sniffer, &rejected) else {
            panic!("拒绝登录的 7.3 响应不应被接受");
        };
        assert!(matches!(error, LoginError::LoginRejected { retcode: 1 }));
        Ok(())
    }

    #[test]
    fn seed_must_match_the_reported_key_id() -> Result<(), Box<dyn std::error::Error>> {
        use rsa::{PublicKey, pkcs1::DecodeRsaPrivateKey};

        let private = rsa::PrivateKey::from_pkcs1_pem(include_str!(
            "../../../../vendor/auto-artifactarium/keys/private_key_4.pem"
        ))?;
        let encrypted =
            PublicKey::from(&private).pkcs1v15_encrypt(&123_456_789u64.to_be_bytes())?;
        let encoded = BASE64_STANDARD.encode(encrypted);
        let sniffer = GameSniffer::new();

        let valid =
            parse_login_response(&sniffer, &token_body(800_000_001, 0, 4, encoded.as_bytes()))?;
        assert_eq!(valid.key_id(), 4);

        let Err(error) =
            parse_login_response(&sniffer, &token_body(800_000_001, 0, 5, encoded.as_bytes()))
        else {
            panic!("密钥编号与种子不匹配时应被拒绝");
        };
        assert!(matches!(error, LoginError::Invalid(reason) if reason.contains("登录密钥 5")));
        Ok(())
    }
}
