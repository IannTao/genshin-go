//! Structured error type for artifact models, templates, and scoring.

use genshin_data::error::DataError;
use genshin_data::keys::{SlotKey, StatKey};
use thiserror::Error;

/// Errors raised by `artifact-engine` validation, template lookup, and scoring.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum EngineError {
    /// An artifact snapshot violates a model invariant.
    #[error("invalid artifact: {0}")]
    InvalidArtifact(String),
    /// A build target violates a weight, slot, or constraint invariant.
    #[error("invalid build target: {0}")]
    InvalidBuildTarget(String),
    /// A built-in template references a malformed key or invalid value.
    #[error("invalid template `{key}`: {reason}")]
    InvalidTemplate {
        /// Character or target identity of the broken template.
        key: String,
        /// Human-readable validation failure.
        reason: String,
    },
    /// The catalog does not contain a referenced character.
    #[error("character `{0}` is missing from the game catalog")]
    MissingCharacter(String),
    /// The catalog does not contain a referenced artifact set.
    #[error("artifact set `{0}` is missing from the game catalog")]
    MissingArtifactSet(String),
    /// The catalog's artifact set lacks the requested piece effect.
    #[error("artifact set `{key}` does not provide a {pieces}-piece effect")]
    MissingSetEffect {
        /// Missing artifact set key.
        key: String,
        /// Requested effect size, either `2` or `4`.
        pieces: u8,
    },
    /// A configuration record violates its domain invariant.
    #[error("invalid configuration: {0}")]
    InvalidConfig(String),
    /// A multi-demand optimization request violates an input invariant.
    #[error("invalid optimization request: {0}")]
    InvalidOptimization(String),
    /// A supplied set of artifacts cannot form a valid five-slot evaluation.
    #[error("invalid artifact set: {0}")]
    InvalidSet(String),
    /// The artifact main stat is not legal for its slot and rarity.
    #[error("main stat `{stat}` is not legal for {slot}")]
    InvalidMainStat {
        /// Artifact slot.
        slot: SlotKey,
        /// Rejected main stat.
        stat: StatKey,
    },
    /// A required row is absent from the growth tier tables.
    #[error("missing {table} tier for {key}")]
    MissingTier {
        /// Table identifier.
        table: &'static str,
        /// Missing row key.
        key: String,
    },
    /// The underlying game data table rejected a lookup.
    #[error(transparent)]
    TierData(#[from] DataError),
}
