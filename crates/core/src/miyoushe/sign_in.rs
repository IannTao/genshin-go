//! Shared `MiYouShe` sign-in values, authorization guard, and reply rules.
//!
//! Community and game sign-in share the same user-facing failure categories, the same
//! "already signed" detection, and the same mapping from shared transport failures.
//! Endpoint paths, reply fields, and player-facing text stay in each protocol module.

use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use std::{fmt, result};

use super::{Failure as TransportFailure, Outcome};

/// Represents one clock sample for sign-in scheduling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    /// Identifies the current Beijing calendar date as days since the Unix epoch.
    pub day: u64,
    /// Counts the time the system has spent suspended since boot.
    pub suspended: Duration,
}

/// Describes how a sign-in completed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Completion {
    /// Indicates that the launcher completed sign-in.
    Signed,
    /// Indicates that sign-in was already complete.
    AlreadySigned,
}

/// Describes a sign-in failure and its recovery path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Indicates that the service request timed out.
    Timeout,
    /// Indicates that the saved authorization requires a new scan.
    Authorization,
    /// Indicates that the service requires manual verification.
    Verification,
    /// Contains a displayable error for other failures.
    Other(String),
}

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

/// Opaque handle verifying that the bound authorization revision is still current.
#[derive(Clone)]
pub struct AuthGuard(Arc<dyn Fn() -> result::Result<bool, String> + Send + Sync>);

impl AuthGuard {
    /// Wraps a local authorization revision check.
    pub fn new(check: impl Fn() -> result::Result<bool, String> + Send + Sync + 'static) -> Self {
        Self(Arc::new(check))
    }

    /// Checks synchronously whether the bound account still matches local storage.
    pub fn is_current(&self) -> result::Result<bool, String> {
        (self.0)()
    }

    /// Runs [`Self::is_current`] on a blocking worker between remote HTTP requests.
    pub async fn is_current_async(&self) -> result::Result<bool, String> {
        let guard = self.clone();
        tokio::task::spawn_blocking(move || guard.is_current())
            .await
            .map_err(|_| "无法核验本机签到授权".to_owned())?
    }
}

impl fmt::Debug for AuthGuard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AuthGuard")
    }
}

/// Represents one sign-in check at the application boundary.
pub type Operation<T> = Pin<Box<dyn Future<Output = result::Result<T, Failure>>>>;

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
pub fn reply_code(reply: &Value, text: ReplyText) -> result::Result<i64, Failure> {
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
) -> result::Result<Submission, Failure> {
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

    #[tokio::test]
    async fn guards_run_their_revision_check_on_a_blocking_worker() {
        let guard = AuthGuard::new(|| Ok(true));
        assert_eq!(guard.is_current(), Ok(true));
        assert_eq!(guard.is_current_async().await, Ok(true));
    }
}
