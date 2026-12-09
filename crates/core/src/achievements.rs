//! Achievements storage.

#[doc(hidden)]
pub mod archive;
#[doc(hidden)]
pub mod store;

/// Versioned achievement schema.
pub const SCHEMA: &str = crate::schema::ACHIEVEMENTS;
