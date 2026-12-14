//! Runtime access to the self-hosted Simplified Chinese `encyclopedia-v3` pack.
//!
//! The static catalog, search, and calculation surface lives in
//! [`catalog`]; the hot-update lifecycle lives in [`runtime`] and shares the
//! bounded HTTP transport and resource store with the game data tables. The
//! bundled raw-deflate baseline always makes a first offline launch usable; a
//! local cache takes precedence when valid, and an expired cache is refreshed
//! from the versioned self-hosted release in the background. A new pack replaces
//! the cache and the in-memory snapshot together only after its checksum,
//! metadata, provenance and every category minimum pass validation.

#![expect(dead_code, reason = "角色/武器详情页由后续任务继续接入属性试算")]

mod catalog;
mod runtime;

pub use catalog::{
    Category, CharacterStats, Data, EntryRef, MaterialUsers, Resistance, Specialized, Talent,
    TalentRow, WeaponStats,
};
pub use genshin_data::{calc, entities, growth, keys};
pub use runtime::{Encyclopedia, RefreshOutcome, Source, Status, bundled_bytes};

#[cfg(test)]
pub(crate) use runtime::{CACHE_TTL_SECS, DATA_URL, local_path, read_cache, write_cache};

#[cfg(test)]
pub(crate) fn trim_newlines(bytes: &[u8]) -> &[u8] {
    let mut end = bytes.len();
    while end > 0 && matches!(bytes[end - 1], b'\r' | b'\n') {
        end -= 1;
    }
    &bytes[..end]
}

#[cfg(all(test, target_os = "windows"))]
mod tests;
