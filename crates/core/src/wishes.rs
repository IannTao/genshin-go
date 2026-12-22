//! Wishes storage and statistics.

#[doc(hidden)]
pub mod archive;
#[doc(hidden)]
pub mod cache;
#[doc(hidden)]
pub mod gacha;
#[doc(hidden)]
pub mod statistics;
#[doc(hidden)]
pub mod store;
#[doc(hidden)]
pub mod sync;

/// Versioned wish-history schema.
pub const SCHEMA: &str = crate::schema::WISHES;
