//! Sign-in domain values shared by the workbench and `MiYouShe` protocols.
//!
//! Community sign-in and game sign-in keep their persistence, switches, and
//! risk-control policies separate while sharing the clock sample, authorization
//! guard, completion, and failure categories defined here.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use std::{fmt, result};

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

/// Redacted server diagnostic attached to a classified sign-in failure.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FailureDetail {
    /// Service `retcode` (or risk marker code) when the service returned one.
    pub retcode: Option<i64>,
    /// Redacted and length-limited server `message`, empty when absent.
    pub message: String,
    /// Unix seconds at which the failure was observed.
    pub occurred_at: Option<u64>,
}

impl FailureDetail {
    /// Reports whether this detail carries anything displayable or loggable.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.retcode.is_none() && self.message.is_empty() && self.occurred_at.is_none()
    }

    /// Formats the diagnostic for player-facing failure details and logs.
    ///
    /// Callers must only place already-redacted messages into [`Self::message`];
    /// this formatter never adds request credentials.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(code) = self.retcode {
            parts.push(format!("服务代码 {code}"));
        }
        if !self.message.is_empty() {
            parts.push(self.message.clone());
        }
        if let Some(time) = self.occurred_at.and_then(beijing_timestamp) {
            parts.push(time);
        }
        parts.join(" · ")
    }
}

fn beijing_timestamp(seconds: u64) -> Option<String> {
    let timestamp = i64::try_from(seconds).ok()?;
    let offset = chrono::FixedOffset::east_opt(8 * 3600)?;
    let datetime = chrono::DateTime::from_timestamp(timestamp, 0)?.with_timezone(&offset);
    Some(datetime.format("%Y-%m-%d %H:%M:%S").to_string())
}

/// Describes a sign-in failure and its recovery path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Indicates that the service request timed out.
    Timeout,
    /// Indicates that the saved authorization requires a new scan.
    Authorization(FailureDetail),
    /// Indicates that the service requires manual verification.
    Verification(FailureDetail),
    /// Contains a displayable error for other failures.
    Other(String),
}

impl Failure {
    /// Creates an authorization failure without server diagnostics.
    #[must_use]
    pub fn authorization() -> Self {
        Self::Authorization(FailureDetail::default())
    }

    /// Creates a verification failure without server diagnostics.
    #[must_use]
    pub fn verification() -> Self {
        Self::Verification(FailureDetail::default())
    }

    /// Returns the redacted server diagnostic carried by this failure, if any.
    #[must_use]
    pub fn detail(&self) -> Option<&FailureDetail> {
        match self {
            Self::Authorization(detail) | Self::Verification(detail) => Some(detail),
            Self::Timeout | Self::Other(_) => None,
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn guards_run_their_revision_check_on_a_blocking_worker() {
        let guard = AuthGuard::new(|| Ok(true));
        assert_eq!(guard.is_current(), Ok(true));
        assert_eq!(guard.is_current_async().await, Ok(true));
    }
}
