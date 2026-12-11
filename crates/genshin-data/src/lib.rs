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
//! - [`keys`]: GOOD v3 open keys, closed slot/stat enums, and the internal
//!   integer primary key.
//! - [`entities`]: strong typed characters with cohesive skill depots,
//!   weapons, artifact sets, materials, domains, enemies, achievements,
//!   achievement groups, foods, and crafting recipes, plus their typed icons
//!   and the plain index projection.
//! - [`index`]: GOOD key ↔ internal ID, achievement stage, material reverse,
//!   and player-facing Chinese search indexes built from plain entity records.
//! - [`growth`]: special growth rules, level curves, experience tables, extra
//!   level costs, artifact main/sub-stat tiers, and the wish history.
//! - [`calc`]: deterministic character, weapon, and artifact trial rules.

pub mod calc;
pub mod container;
pub mod entities;
pub mod error;
pub mod growth;
pub mod index;
pub mod keys;
