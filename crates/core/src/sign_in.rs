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
