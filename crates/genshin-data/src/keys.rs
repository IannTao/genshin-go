//! GOOD v3 keys, enums, and internal integer IDs.
//!
//! Reserved for the key model: `CharacterKey`, `WeaponKey`, `ArtifactSetKey`,
//! `MaterialKey`, `SlotKey`, and `StatKey`, plus their bidirectional mapping to
//! in-game integer IDs. Unknown values must surface as
//! [`crate::error::DataError::UnknownEnumValue`] rather than silently falling
//! back to a default.
