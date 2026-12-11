//! Offline generator for the versioned Genshin game data repository.
//!
//! The crate is deliberately outside the desktop launcher's dependency graph.
//! `build` reads three local checkouts (`AnimeGameData`, `Snap.Metadata`, and
//! `genshin-db`), merges fields with the fixed
//! `AnimeGameData > Snap.Metadata > genshin-db` priority, derives GOOD v3 keys,
//! and writes a deterministic split repository. `verify` re-reads that
//! repository and fails closed on hash, schema, key, reference, or threshold
//! violations.
//!
//! ```text
//! genshin-data-gen build --anime-game-data <dir> --snap-metadata <dir> \
//!     --genshin-db <dir> --output <dir> --game-version 7.2
//! genshin-data-gen verify --repository <dir>
//! ```

mod convert;
mod derive;
mod error;
mod input;
mod merge;
mod repository;

use std::path::Path;

pub use error::GenError;
pub use input::BuildOptions;
pub use repository::{BuildReport, VerifyReport};

/// Builds one data repository from three local upstream checkouts.
///
/// The build is fully offline. It never downloads, never reads platform user
/// directories, and writes only below `options.output`.
pub fn build(options: &BuildOptions) -> Result<BuildReport, GenError> {
    let bundle = input::load_sources(options)?;
    let converted = convert::convert(&bundle)?;
    repository::write_repository(&converted, options, &bundle)
}

/// Verifies one data repository without reading any upstream checkout.
pub fn verify(repository_path: &Path) -> Result<VerifyReport, GenError> {
    repository::verify_repository(repository_path)
}
