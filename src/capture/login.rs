//! Decrypts captured login traffic and verifies the reported game UID.
//!
//! Field numbers follow the reviewed 7.2 `GetPlayerTokenRsp` layout:
//! <https://github.com/MeChen618/AstaPS/blob/a49f51aa6f2787ffbc25cee46801b70dee860d23/src/main/proto/GetPlayerTokenRsp.proto>

use std::{collections::BTreeSet, fmt};

use auto_artifactarium::{
    GameSniffer,
    r#gen::protos::{PacketHead, Unk},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use protobuf::{Message, UnknownValueRef};

#[cfg(test)]
use super::login_keys::DispatchKeys;
#[cfg(test)]
use auto_artifactarium::GamePacket;

const GAME_UID_FIELD: u32 = 9;
const RETCODE_FIELD: u32 = 14;
const KEY_ID_FIELD: u32 = 440;
const SERVER_SEED_FIELD: u32 = 477;
const MIN_GAME_UID: u64 = 100_000_000;
/// CN game UIDs are nine digits; ten-digit accounts only appear in newer regions.
const PREFERRED_UID_LIMIT: u64 = 1_000_000_000;
/// RSA-2048 ciphertext size of the base64 `server_rand_key` field.
const RSA_CIPHERTEXT_BYTES: usize = 256;
/// Login RSA keys bundled with the reviewed client build.
const LOGIN_KEY_IDS: [u32; 2] = [4, 5];

/// A successful login response whose server seed was verified with an embedded RSA key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LoginResponse {
    uid: u32,
    key_id: u32,
}

impl LoginResponse {
    /// Returns the verified game UID carried by the login response.
    #[must_use]
    pub(crate) const fn uid(self) -> u32 {
        self.uid
    }

    /// Returns the login key the server used to encrypt its seed.
    #[must_use]
    pub(crate) const fn key_id(self) -> u32 {
        self.key_id
    }
}

/// A command that was not accepted as a verified login response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LoginError {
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
pub(crate) struct LoginDecoder {
    sniffer: GameSniffer,
    response: Option<LoginResponse>,
}

#[cfg(test)]
impl LoginDecoder {
    /// Creates a decoder from an already loaded dispatch key table.
    #[must_use]
    pub(crate) fn from_keys(keys: &DispatchKeys) -> Self {
        Self {
            sniffer: GameSniffer::new().set_initial_keys(keys.keys().clone()),
            response: None,
        }
    }

    /// Feeds one captured Ethernet frame and returns the verified response once decoded.
    pub(crate) fn receive_frame(
        &mut self,
        frame: Vec<u8>,
    ) -> Result<Option<LoginResponse>, LoginError> {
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
pub(super) fn header_uid(proto_header: &[u8]) -> Option<u32> {
    let header = PacketHead::parse_from_bytes(proto_header).ok()?;
    (u64::from(header.user_id) >= MIN_GAME_UID).then_some(header.user_id)
}

pub(super) fn parse_login_response(
    sniffer: &GameSniffer,
    data: &[u8],
) -> Result<LoginResponse, LoginError> {
    let Ok(message) = Unk::parse_from_bytes(data) else {
        return Err(LoginError::NotLoginResponse);
    };
    if has_reviewed_layout(&message) {
        parse_reviewed_layout(sniffer, &message)
    } else {
        parse_discovered_layout(sniffer, &message)
    }
}

fn has_reviewed_layout(message: &Unk) -> bool {
    let mut present = [false; 4];
    for (field, _) in message.unknown_fields() {
        match field {
            GAME_UID_FIELD => present[0] = true,
            RETCODE_FIELD => present[1] = true,
            KEY_ID_FIELD => present[2] = true,
            SERVER_SEED_FIELD => present[3] = true,
            _ => {}
        }
    }
    present.into_iter().all(|found| found)
}

fn parse_reviewed_layout(
    sniffer: &GameSniffer,
    message: &Unk,
) -> Result<LoginResponse, LoginError> {
    let mut uid = None;
    let mut retcode = None;
    let mut key_id = None;
    let mut server_seed = None;
    for (field, value) in message.unknown_fields() {
        match field {
            GAME_UID_FIELD => set_varint(&mut uid, &value, "游戏 UID")?,
            RETCODE_FIELD => set_varint(&mut retcode, &value, "结果码")?,
            KEY_ID_FIELD => set_varint(&mut key_id, &value, "密钥编号")?,
            SERVER_SEED_FIELD => set_bytes(&mut server_seed, &value)?,
            _ => {}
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
    message: &Unk,
) -> Result<LoginResponse, LoginError> {
    let mut key_id = None;
    let mut seed_candidate = false;
    let mut uids = BTreeSet::new();
    for (_, value) in message.unknown_fields() {
        match value {
            UnknownValueRef::LengthDelimited(bytes) => {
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
            UnknownValueRef::Varint(value)
                if (MIN_GAME_UID..=u64::from(u32::MAX)).contains(&value) =>
            {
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

fn set_varint(
    slot: &mut Option<u64>,
    value: &UnknownValueRef<'_>,
    name: &str,
) -> Result<(), LoginError> {
    let UnknownValueRef::Varint(value) = value else {
        return Err(LoginError::Invalid(format!("{name}字段类型异常")));
    };
    if slot.replace(*value).is_some() {
        return Err(LoginError::Invalid(format!("{name}字段重复")));
    }
    Ok(())
}

fn set_bytes(slot: &mut Option<Vec<u8>>, value: &UnknownValueRef<'_>) -> Result<(), LoginError> {
    let UnknownValueRef::LengthDelimited(value) = value else {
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
    use protobuf::CodedOutputStream;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct LoginFixture {
        version: u16,
        expected_uid: u32,
        frames: Vec<String>,
    }

    macro_rules! write_ok {
        ($write:expr) => {
            let Ok(()) = $write else {
                panic!("测试 protobuf 写入失败");
            };
        };
    }

    fn token_body(uid: u64, retcode: u32, key_id: u32, seed: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        let mut output = CodedOutputStream::vec(&mut body);
        write_ok!(output.write_uint64(GAME_UID_FIELD, uid));
        write_ok!(output.write_uint32(RETCODE_FIELD, retcode));
        write_ok!(output.write_uint32(KEY_ID_FIELD, key_id));
        write_ok!(output.write_bytes(SERVER_SEED_FIELD, seed));
        write_ok!(output.flush());
        drop(output);
        body
    }

    fn decoder() -> Result<LoginDecoder, KeyTableError> {
        Ok(LoginDecoder::from_keys(&DispatchKeys::load(None)?))
    }

    #[test]
    fn command_header_uid_is_extracted_without_the_token_body() {
        let mut header = PacketHead::new();
        header.user_id = 249_917_230;
        let Ok(bytes) = header.write_to_bytes() else {
            panic!("header serialization failed");
        };
        assert_eq!(header_uid(&bytes), Some(249_917_230));

        let empty = PacketHead::new();
        let Ok(bytes) = empty.write_to_bytes() else {
            panic!("header serialization failed");
        };
        assert_eq!(header_uid(&bytes), None);
        assert_eq!(header_uid(&[0xFF]), None);
    }

    #[test]
    fn moved_token_fields_are_discovered_from_the_rsa_seed()
    -> Result<(), Box<dyn std::error::Error>> {
        use rsa::{
            Pkcs1v15Encrypt, RsaPrivateKey, RsaPublicKey, pkcs1::DecodeRsaPrivateKey,
            rand_core::OsRng,
        };

        let private = RsaPrivateKey::from_pkcs1_pem(include_str!(
            "../../vendor/auto-artifactarium/keys/private_key_4.pem"
        ))?;
        let encrypted = RsaPublicKey::from(&private).encrypt(
            &mut OsRng,
            Pkcs1v15Encrypt,
            &123_456_789u64.to_be_bytes(),
        )?;
        let mut body = Vec::new();
        let mut output = CodedOutputStream::vec(&mut body);
        write_ok!(output.write_uint64(7, 249_917_230));
        write_ok!(output.write_uint32(20, 0));
        write_ok!(output.write_uint32(99, 4));
        write_ok!(output.write_bytes(888, BASE64_STANDARD.encode(encrypted).as_bytes()));
        write_ok!(output.flush());
        drop(output);

        let response = parse_login_response(&GameSniffer::new(), &body)?;
        assert_eq!(response.uid(), 249_917_230);
        assert_eq!(response.key_id(), 4);
        Ok(())
    }

    #[test]
    fn discovered_uid_must_be_unique() -> Result<(), Box<dyn std::error::Error>> {
        use rsa::{
            Pkcs1v15Encrypt, RsaPrivateKey, RsaPublicKey, pkcs1::DecodeRsaPrivateKey,
            rand_core::OsRng,
        };

        let private = RsaPrivateKey::from_pkcs1_pem(include_str!(
            "../../vendor/auto-artifactarium/keys/private_key_4.pem"
        ))?;
        let encrypted = RsaPublicKey::from(&private).encrypt(
            &mut OsRng,
            Pkcs1v15Encrypt,
            &123_456_789u64.to_be_bytes(),
        )?;
        let mut body = Vec::new();
        let mut output = CodedOutputStream::vec(&mut body);
        write_ok!(output.write_uint64(7, 249_917_230));
        write_ok!(output.write_uint64(8, 349_917_230));
        write_ok!(output.write_uint32(99, 4));
        write_ok!(output.write_bytes(888, BASE64_STANDARD.encode(encrypted).as_bytes()));
        write_ok!(output.flush());
        drop(output);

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
        let mut duplicate = token_body(800_000_001, 0, 4, b"seed");
        let mut output = CodedOutputStream::vec(&mut duplicate);
        write_ok!(output.write_uint64(GAME_UID_FIELD, 800_000_002));
        write_ok!(output.flush());
        drop(output);
        let Err(error) = parse_login_response(&sniffer, &duplicate) else {
            panic!("重复 UID 应被拒绝");
        };
        assert!(matches!(error, LoginError::Invalid(reason) if reason.contains("重复")));

        let mut mistyped = token_body(800_000_001, 0, 4, b"seed");
        let mut output = CodedOutputStream::vec(&mut mistyped);
        write_ok!(output.write_bytes(GAME_UID_FIELD, b"800000001"));
        write_ok!(output.flush());
        drop(output);
        let Err(error) = parse_login_response(&sniffer, &mistyped) else {
            panic!("错误字段类型应被拒绝");
        };
        assert!(matches!(error, LoginError::Invalid(reason) if reason.contains("类型异常")));
    }

    #[test]
    fn arbitrary_commands_are_not_login_responses() {
        let sniffer = GameSniffer::new();
        let mut body = Vec::new();
        let mut output = CodedOutputStream::vec(&mut body);
        write_ok!(output.write_uint32(1, 42));
        write_ok!(output.flush());
        drop(output);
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
    fn seed_must_match_the_reported_key_id() -> Result<(), Box<dyn std::error::Error>> {
        use rsa::{Pkcs1v15Encrypt, RsaPublicKey, pkcs1::DecodeRsaPrivateKey, rand_core::OsRng};

        let private = rsa::RsaPrivateKey::from_pkcs1_pem(include_str!(
            "../../vendor/auto-artifactarium/keys/private_key_4.pem"
        ))?;
        let encrypted = RsaPublicKey::from(&private).encrypt(
            &mut OsRng,
            Pkcs1v15Encrypt,
            &123_456_789u64.to_be_bytes(),
        )?;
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
