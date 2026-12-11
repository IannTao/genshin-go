//! Offline generator for the versioned Genshin game data repository.
//!
//! The crate is deliberately outside the desktop launcher's dependency graph.
//! `build` reads three local checkouts (`AnimeGameData`, `Snap.Metadata`, and
//! `genshin-db`) plus an optional offline 观测枢 icon snapshot, merges fields
//! with the fixed `AnimeGameData > Snap.Metadata > genshin-db` priority,
//! derives GOOD v3 keys, and writes a deterministic split repository. `pack`
//! trims that repository into the two versioned client documents, and `verify`
//! re-reads both the repository and the packed artifacts, failing closed on
//! hash, schema, key, reference, deflate, typed-parse, or threshold violations.
//! `fetch` is the only networking command and exists solely for data
//! maintainers; the desktop launch path never calls it.
//!
//! ```text
//! genshin-data-gen build --anime-game-data <dir> --snap-metadata <dir> \
//!     --genshin-db <dir> --output <dir> --game-version 7.2 \
//!     [--observation-snapshot <snapshot.json>]
//! genshin-data-gen pack --repository <dir> --output <dist>
//! genshin-data-gen verify --repository <dir> --dist <dist>
//! ```

mod convert;
mod derive;
mod error;
mod fetch;
mod input;
mod material_collision_allowlist;
mod merge;
mod observation;
mod pack;
mod repository;

use std::path::Path;

pub use error::GenError;
pub use fetch::{FetchOptions, FetchReport, fetch};
pub use input::BuildOptions;
pub use pack::{PackOptions, PackReport, PackVerifyReport, pack, verify_pack};
pub use repository::{BuildReport, VerifyReport};

/// Builds one data repository from three local upstream checkouts.
///
/// The build is fully offline. It never downloads, never reads platform user
/// directories, and writes only below `options.output`. `observation_snapshot`
/// is an optional fourth, already-cached input.
pub fn build(options: &BuildOptions) -> Result<BuildReport, GenError> {
    let bundle = input::load_sources(options)?;
    let converted = convert::convert(&bundle)?;
    repository::write_repository(&converted, options, &bundle)
}

/// Verifies one data repository without reading any upstream checkout.
pub fn verify(repository_path: &Path) -> Result<VerifyReport, GenError> {
    repository::verify_repository(repository_path)
}
