//! Shared `MiYouShe` sign-in reply rules.
//!
//! Community and game sign-in share the same user-facing failure categories, the same
//! "already signed" detection, the same redacted server diagnostics, and the same
//! mapping from shared transport failures. Endpoint paths, reply fields, and
//! player-facing text stay in each protocol module. The neutral sign-in values live
//! in [`crate::sign_in`].

use serde_json::Value;

use super::{Failure as TransportFailure, Outcome};
use crate::sign_in::{Failure, FailureDetail};

const MAX_DIAGNOSTIC_CHARS: usize = 120;
const SENSITIVE_ASSIGNMENT_KEYS: [&str; 11] = [
    "community_cookie",
    "x-rpc-device_fp",
    "authorization",
    "cookie_token",
    "account_id",
    "device_fp",
    "cookie",
    "stoken",
    "ltoken",
    "ltuid",
    "token",
];

/// Classifies a sign-in submission reply before protocol-specific rejection text is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Submission {
    /// The service accepted the submission.
    Signed,
    /// The service reported that the day was already signed.
    AlreadySigned,
    /// The service rejected the submission with this business code.
    Rejected(i64),
}

/// Player-facing text a protocol module uses when a reply cannot be read.
#[derive(Clone, Copy, Debug)]
pub struct ReplyText {
    /// Text shown when the reply exceeds the protocol size limit.
    pub too_large: &'static str,
    /// Text shown when the reply is not a valid `MiYouShe` JSON body.
    pub malformed: &'static str,
}

/// Maps a shared transport failure to the sign-in failure shown to the player.
pub fn remote_failure(failure: &TransportFailure, text: ReplyText) -> Failure {
    match failure {
        TransportFailure::Timeout => Failure::Timeout,
        TransportFailure::Authorization | TransportFailure::Cookie => {
            Failure::Authorization(FailureDetail {
                occurred_at: super::unix_seconds(),
                ..FailureDetail::default()
            })
        }
        TransportFailure::Verification(code) => Failure::Verification(FailureDetail {
            retcode: Some(*code),
            occurred_at: super::unix_seconds(),
            ..FailureDetail::default()
        }),
        TransportFailure::Network => Failure::Other("无法连接米游社".into()),
        TransportFailure::Http(status) if super::is_timeout_status(*status) => Failure::Timeout,
        TransportFailure::Http(status) => {
            Failure::Other(format!("米游社请求失败（HTTP {status}）"))
        }
        TransportFailure::TooLarge => Failure::Other(text.too_large.into()),
        TransportFailure::Format | TransportFailure::MissingCode => {
            Failure::Other(text.malformed.into())
        }
        TransportFailure::Client | TransportFailure::Signing => {
            Failure::Other("无法连接米游社".into())
        }
    }
}

/// Builds a redacted diagnostic from one server reply.
pub(crate) fn detail_from_reply(
    reply: &Value,
    retcode: Option<i64>,
    secrets: &[&str],
) -> FailureDetail {
    let message = reply["message"]
        .as_str()
        .map_or_else(String::new, |message| {
            sanitize_server_message(message, secrets)
        });
    FailureDetail {
        retcode: retcode.or_else(|| reply["retcode"].as_i64()),
        message,
        occurred_at: super::unix_seconds(),
    }
}

/// Reads the business code from a sign-in reply after authorization and risk-control rules.
pub fn reply_code(reply: &Value, text: ReplyText) -> Result<i64, Failure> {
    reply_code_with_secrets(reply, text, &[])
}

/// Reads the business code while redacting request secrets from server diagnostics.
pub fn reply_code_with_secrets(
    reply: &Value,
    text: ReplyText,
    secrets: &[&str],
) -> Result<i64, Failure> {
    match super::classify(reply) {
        Ok(Outcome::Success) => Ok(0),
        Ok(Outcome::Rejected(code)) if is_sign_in_authorization_code(code) => Err(
            Failure::Authorization(detail_from_reply(reply, Some(code), secrets)),
        ),
        Ok(Outcome::Rejected(code)) => Ok(code),
        Err(failure) => Err(classify_failure(reply, &failure, text, secrets)),
    }
}

fn classify_failure(
    reply: &Value,
    failure: &TransportFailure,
    text: ReplyText,
    secrets: &[&str],
) -> Failure {
    match failure {
        TransportFailure::Authorization => {
            Failure::Authorization(detail_from_reply(reply, reply["retcode"].as_i64(), secrets))
        }
        TransportFailure::Verification(code) => {
            Failure::Verification(detail_from_reply(reply, Some(*code), secrets))
        }
        other => remote_failure(other, text),
    }
}

/// Includes the retired token-exchange/authorization rejection codes used by sign-in endpoints.
const fn is_sign_in_authorization_code(code: i64) -> bool {
    super::is_authorization_code(code) || code == -464
}

/// Classifies a sign-in submission reply for either sign-in protocol.
pub fn submission(
    reply: &Value,
    already_signed_code: Option<i64>,
    text: ReplyText,
) -> Result<Submission, Failure> {
    submission_with_secrets(reply, already_signed_code, text, &[])
}

/// Classifies a sign-in submission reply while redacting request secrets.
pub fn submission_with_secrets(
    reply: &Value,
    already_signed_code: Option<i64>,
    text: ReplyText,
    secrets: &[&str],
) -> Result<Submission, Failure> {
    let code = reply_code_with_secrets(reply, text, secrets)?;
    if code == 0 {
        return Ok(Submission::Signed);
    }
    if already_signed_code == Some(code) || super::already_signed(reply) {
        return Ok(Submission::AlreadySigned);
    }
    Ok(Submission::Rejected(code))
}

/// Redacts credentials and opaque tokens from a server message and bounds its length.
pub(crate) fn sanitize_server_message(raw: &str, secrets: &[&str]) -> String {
    let control_free: String = raw
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let mut text = mask_sensitive_assignments(&control_free);
    for secret in secrets {
        text = mask_secret(&text, secret);
    }
    let text = mask_opaque_tokens(&text);
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= MAX_DIAGNOSTIC_CHARS {
        return collapsed;
    }
    let mut truncated: String = collapsed.chars().take(MAX_DIAGNOSTIC_CHARS).collect();
    truncated.push('…');
    truncated
}

fn mask_secret(text: &str, secret: &str) -> String {
    let mut masked = text.to_owned();
    let mut candidates = vec![secret];
    for segment in secret.split(';') {
        let segment = segment.trim();
        candidates.push(segment);
        if let Some((_, value)) = segment.split_once('=') {
            candidates.push(value.trim());
        }
    }
    for candidate in candidates {
        if candidate.chars().count() < 3 {
            continue;
        }
        if masked.contains(candidate) {
            masked = masked.replace(candidate, "[REDACTED]");
        }
    }
    masked
}

fn mask_sensitive_assignments(text: &str) -> String {
    let bytes = text.as_bytes();
    let lower = text.to_ascii_lowercase();
    let mut output = String::with_capacity(text.len());
    let mut index = 0_usize;
    while index < bytes.len() {
        if let Some(value_start) = sensitive_value_start(&lower, index) {
            let boundary = index == 0 || !is_token_byte(bytes[index - 1]);
            if boundary {
                output.push_str(&text[index..value_start]);
                output.push_str("[REDACTED]");
                let mut end = value_start;
                while end < bytes.len() && !is_value_delimiter(bytes[end]) {
                    end += 1;
                }
                if end > value_start {
                    index = end;
                    continue;
                }
            }
        }
        let Some(character) = text[index..].chars().next() else {
            break;
        };
        output.push(character);
        index += character.len_utf8();
    }
    output
}

fn sensitive_value_start(lower: &str, index: usize) -> Option<usize> {
    let bytes = lower.as_bytes();
    for key in SENSITIVE_ASSIGNMENT_KEYS {
        if !lower[index..].starts_with(key) {
            continue;
        }
        let after_key = index + key.len();
        if after_key < bytes.len() && is_token_byte(bytes[after_key]) {
            continue;
        }
        let mut cursor = after_key;
        while cursor < bytes.len() && matches!(bytes[cursor], b' ' | b'\t') {
            cursor += 1;
        }
        if cursor >= bytes.len() || !matches!(bytes[cursor], b'=' | b':') {
            continue;
        }
        cursor += 1;
        while cursor < bytes.len() && matches!(bytes[cursor], b' ' | b'\t' | b'"' | b'\'') {
            cursor += 1;
        }
        return Some(cursor);
    }
    None
}

fn is_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')
}

fn is_value_delimiter(byte: u8) -> bool {
    matches!(
        byte,
        b';' | b',' | b'&' | b')' | b'}' | b']' | b' ' | b'\t' | b'"' | b'\''
    )
}

fn mask_opaque_tokens(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut token = String::new();
    for character in text.chars() {
        if character.is_ascii() && is_token_byte(character as u8) {
            token.push(character);
        } else {
            flush_token(&mut token, &mut output);
            output.push(character);
        }
    }
    flush_token(&mut token, &mut output);
    output
}

fn flush_token(token: &mut String, output: &mut String) {
    if token.is_empty() {
        return;
    }
    let lower = token.to_ascii_lowercase();
    let opaque = !SENSITIVE_ASSIGNMENT_KEYS.contains(&lower.as_str())
        && (token.len() >= 24
            || (token.len() >= 10 && token.bytes().any(|byte| byte.is_ascii_digit())));
    if opaque {
        output.push_str("[REDACTED]");
    } else {
        output.push_str(token);
    }
    token.clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sign_in::Failure;
    use serde_json::json;

    const TEXT: ReplyText = ReplyText {
        too_large: "签到响应过大",
        malformed: "米游社签到响应格式异常",
    };

    #[test]
    fn maps_transport_failures_to_shared_sign_in_categories() {
        assert_eq!(
            remote_failure(&TransportFailure::Timeout, TEXT),
            Failure::Timeout
        );
        assert_eq!(
            remote_failure(&TransportFailure::Http(504), TEXT),
            Failure::Timeout
        );
        assert!(matches!(
            remote_failure(&TransportFailure::Authorization, TEXT),
            Failure::Authorization(FailureDetail { retcode: None, .. })
        ));
        assert!(matches!(
            remote_failure(&TransportFailure::Verification(1034), TEXT),
            Failure::Verification(FailureDetail {
                retcode: Some(1034),
                ..
            })
        ));
        assert_eq!(
            remote_failure(&TransportFailure::Network, TEXT),
            Failure::Other("无法连接米游社".into())
        );
        assert_eq!(
            remote_failure(&TransportFailure::Http(500), TEXT),
            Failure::Other("米游社请求失败（HTTP 500）".into())
        );
        assert_eq!(
            remote_failure(&TransportFailure::TooLarge, TEXT),
            Failure::Other("签到响应过大".into())
        );
        assert_eq!(
            remote_failure(&TransportFailure::Format, TEXT),
            Failure::Other("米游社签到响应格式异常".into())
        );
    }

    #[test]
    fn classifies_submissions_with_shared_already_signed_rules() {
        assert_eq!(
            submission(&json!({"retcode": 0}), None, TEXT),
            Ok(Submission::Signed)
        );
        assert_eq!(
            submission(&json!({"retcode": -1, "message": "今日已签到"}), None, TEXT),
            Ok(Submission::AlreadySigned)
        );
        assert_eq!(
            submission(
                &json!({"retcode": 1008, "message": "打卡失败或重复打卡"}),
                Some(1008),
                TEXT
            ),
            Ok(Submission::AlreadySigned)
        );
        assert_eq!(
            submission(&json!({"retcode": -5003}), Some(-5003), TEXT),
            Ok(Submission::AlreadySigned)
        );
        assert_eq!(
            submission(&json!({"retcode": -5003}), None, TEXT),
            Ok(Submission::Rejected(-5003))
        );
        assert_eq!(
            submission(&json!({"retcode": -10001}), None, TEXT),
            Ok(Submission::Rejected(-10001))
        );
        assert!(matches!(
            submission(&json!({"retcode": -100}), None, TEXT),
            Err(Failure::Authorization(FailureDetail {
                retcode: Some(-100),
                ..
            }))
        ));
        assert!(matches!(
            submission(&json!({"retcode": -464, "message": "请重新登录"}), None, TEXT),
            Err(Failure::Authorization(FailureDetail {
                retcode: Some(-464),
                message,
                ..
            })) if message == "请重新登录"
        ));
        assert!(matches!(
            submission(
                &json!({"retcode": 0, "data": {"risk_code": 1034}}),
                None,
                TEXT
            ),
            Err(Failure::Verification(FailureDetail {
                retcode: Some(1034),
                ..
            }))
        ));
    }

    #[test]
    fn preserves_redacted_server_code_message_and_time_on_failures() {
        let reply = json!({
            "retcode": 5003,
            "message": "请完成验证码 Cookie: account_id=1; cookie_token=secret-token device_fp=fpshared1234",
            "data": null
        });
        let Err(failure) = reply_code_with_secrets(
            &reply,
            TEXT,
            &["account_id=1; cookie_token=secret-token", "device-1"],
        ) else {
            panic!("expected verification failure");
        };
        let Failure::Verification(detail) = &failure else {
            panic!("expected verification failure: {failure:?}");
        };
        assert_eq!(detail.retcode, Some(5003));
        assert!(
            detail.message.contains("请完成验证码"),
            "{}",
            detail.message
        );
        assert!(detail.occurred_at.is_some());
        let summary = detail.summary();
        for secret in ["secret-token", "fpshared1234", "account_id=1", "device-1"] {
            assert!(!summary.contains(secret), "leaked {secret}: {summary}");
        }
        assert!(summary.contains("服务代码 5003"), "{summary}");
        assert!(summary.contains("请完成验证码"), "{summary}");
        let parts: Vec<&str> = summary.split(" · ").collect();
        assert_eq!(parts.len(), 3, "{summary}");
        assert!(
            parts[2].len() == 19 && parts[2].contains('-') && parts[2].contains(':'),
            "summary must include Beijing time: {summary}"
        );
    }

    #[test]
    fn sanitizes_control_characters_and_bounds_message_length() {
        let long = format!("验证码\n{}", "异常".repeat(100));
        let sanitized = sanitize_server_message(&long, &[]);
        assert!(!sanitized.contains('\n'));
        assert!(sanitized.chars().count() <= MAX_DIAGNOSTIC_CHARS + 1);
        assert!(sanitized.ends_with('…'));
        assert_eq!(
            sanitize_server_message("  当前操作频繁  ", &[]),
            "当前操作频繁"
        );
    }
}
