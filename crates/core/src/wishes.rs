//! Wishes storage and statistics.

#[doc(hidden)]
pub mod archive;
#[doc(hidden)]
pub mod statistics;
#[doc(hidden)]
pub mod store;

/// Versioned wish-history schema.
pub const SCHEMA: &str = crate::schema::WISHES;
