//! Shared domain, storage, capture, and service layer for Genshin-Go.
//!
//! This crate has no NSH UI dependency: platform entry points and the shared
//! workbench UI both build on it. Business modules that still own their UI live
//! in `genshin-go-workbench` and re-export the core storage types they need.

#![expect(
    clippy::must_use_candidate,
    clippy::return_self_not_must_use,
    reason = "core exposes workspace-internal domain APIs; #[must_use] annotations live at the UI boundary"
)]

#[doc(hidden)]
pub mod account_service;
#[doc(hidden)]
pub mod account_store;
#[doc(hidden)]
pub mod achievements;
#[cfg(all(test, target_os = "windows"))]
mod architecture_tests;
#[doc(hidden)]
pub mod archive_json;
#[doc(hidden)]
pub mod artifact;
#[doc(hidden)]
pub mod capture;
#[doc(hidden)]
pub mod encyclopedia;
#[doc(hidden)]
pub mod game_proxy;
#[doc(hidden)]
pub mod game_sign_in_store;
#[doc(hidden)]
pub mod http;
#[doc(hidden)]
pub mod inventory;
#[doc(hidden)]
pub mod local_db;
#[doc(hidden)]
pub mod miyoushe;
/// Domain values shared across crates.
pub mod model;
/// Player-facing, redacted descriptions for common failure types.
pub mod player_error;
#[doc(hidden)]
pub mod playtime_store;
#[doc(hidden)]
pub mod plugins;
#[doc(hidden)]
pub mod profile_store;
#[doc(hidden)]
pub mod resource;
#[doc(hidden)]
pub mod roster;
#[doc(hidden)]
pub mod schema;
#[doc(hidden)]
pub mod settings;
/// Shared sign-in values neutral to community and game sign-in protocols.
#[doc(hidden)]
pub mod sign_in;
#[cfg(any(test, feature = "test-support", feature = "fixture"))]
#[doc(hidden)]
pub mod test_metrics;
#[cfg(not(any(test, feature = "test-support", feature = "fixture")))]
#[path = "test_metrics_disabled.rs"]
mod test_metrics;
#[doc(hidden)]
pub mod wishes;
