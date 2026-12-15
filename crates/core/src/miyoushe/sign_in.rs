//! Shared `MiYouShe` sign-in reply rules.
//!
//! Community and game sign-in share the same user-facing failure categories, the same
//! "already signed" detection, and the same mapping from shared transport failures.
//! Endpoint paths, reply fields, and player-facing text stay in each protocol module.
//! The neutral sign-in values live in [`crate::sign_in`].

use serde_json::Value;

use super::{Failure as TransportFailure, Outcome};
use crate::sign_in::Failure;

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
        TransportFailure::Authorization | TransportFailure::Cookie => Failure::Authorization,
        TransportFailure::Verification(_) => Failure::Verification,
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

/// Reads the business code from a sign-in reply after authorization and risk-control rules.
pub fn reply_code(reply: &Value, text: ReplyText) -> Result<i64, Failure> {
    match super::classify(reply).map_err(|failure| remote_failure(&failure, text))? {
        Outcome::Success => Ok(0),
        Outcome::Rejected(code) => Ok(code),
    }
}

/// Classifies a sign-in submission reply for either sign-in protocol.
pub fn submission(
    reply: &Value,
    already_signed_code: Option<i64>,
    text: ReplyText,
) -> Result<Submission, Failure> {
    let code = reply_code(reply, text)?;
    if code == 0 {
        return Ok(Submission::Signed);
    }
    if already_signed_code == Some(code) || super::already_signed(reply) {
        return Ok(Submission::AlreadySigned);
    }
    Ok(Submission::Rejected(code))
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
        assert_eq!(
            remote_failure(&TransportFailure::Authorization, TEXT),
            Failure::Authorization
        );
        assert_eq!(
            remote_failure(&TransportFailure::Verification(1034), TEXT),
            Failure::Verification
        );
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
        assert_eq!(
            submission(&json!({"retcode": -100}), None, TEXT),
            Err(Failure::Authorization)
        );
        assert_eq!(
            submission(
                &json!({"retcode": 0, "data": {"risk_code": 1034}}),
                None,
                TEXT
            ),
            Err(Failure::Verification)
        );
    }
}
