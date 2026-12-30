//! Shared loading of saved `MiYouShe` credentials for workbench sessions.

use genshin_go_core::local_db::{CommunityGrant, GrantScope, LocalDb};

/// Classifies a failed local credential load before mapping to a UI failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum GrantLoadError {
    /// The local database could not be read.
    Database(String),
    /// No saved authorization matches the requested scope.
    Authorization,
}

/// Loads one [`CommunityGrant`] for the requested credential scope.
pub(crate) fn load_grant(
    db: &LocalDb,
    scope: GrantScope<'_>,
) -> Result<CommunityGrant, GrantLoadError> {
    let device_grant = db.grant(scope).map_err(GrantLoadError::Database)?;
    let Some(authorization) = device_grant.authorization else {
        return Err(GrantLoadError::Authorization);
    };
    Ok(CommunityGrant {
        web_cookie: authorization.cookie_header,
        community_cookie: authorization.community_cookie,
        device_id: device_grant.device_id,
    })
}

/// Loads the verified web grant used by game-record sessions.
pub(crate) fn load_verified_web_grant(
    db: &LocalDb,
    account: &crate::profile::VerifiedAccount,
) -> Result<CommunityGrant, GrantLoadError> {
    load_grant(db, GrantScope::VerifiedWeb(account))
}
