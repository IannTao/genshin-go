//! Pure data layer for the launcher's versioned game documents.
//!
//! The crate owns strong typed game-data models, versioned container loading,
//! and later their indexes and calculation rules. It never reads files, opens
//! sockets, renders UI, or depends on a platform-specific crate, so it can be
//! shared by the desktop app and the offline data generator. See `README.md`
//! for the dependency boundary and the document layout.
//!
//! Current modules:
//!
//! - [`container`]: game resource pack v3 and game data table v2 envelopes,
//!   raw-deflate compression, and trailing SHA-256 verification.
//! - [`error`]: structured [`error::DataError`] variants for every stage.
//! - [`keys`], [`entities`], [`index`], [`calc`]: reserved extension points for
//!   GOOD v3 keys, typed entities, runtime indexes, and calculation rules.

pub mod calc;
pub mod container;
pub mod entities;
pub mod error;
pub mod index;
pub mod keys;
