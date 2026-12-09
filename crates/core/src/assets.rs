//! Support for the data packs embedded in the executable.
//!
//! `assets/*.json` are single-line documents of several megabytes; the build
//! embeds their raw-deflate form (`assets/*.json.deflate`, written by
//! `scripts/compress-assets.ps1`) and inflates it on the first load, so the
//! shipped binary carries roughly a fifth of the text. Each pack keeps a guard
//! test that fails when a blob no longer decodes to its asset.

use std::io::Read;

/// Inflates one raw-deflate blob, refusing documents above `limit` bytes.
///
/// The decoded form is the asset file itself; callers parse it and drop it, so
/// the compressed and inflated copies never both stay resident.
pub(crate) fn inflate(blob: &[u8], limit: usize) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    flate2::read::DeflateDecoder::new(blob)
        .take(limit as u64 + 1)
        .read_to_end(&mut output)
        .map_err(|error| format!("解压内置数据失败：{error}"))?;
    if output.len() > limit {
        return Err("解压后的内置数据超过大小限制".into());
    }
    Ok(output)
}
