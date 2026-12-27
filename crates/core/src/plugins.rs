//! Plugin configuration, catalogs, archive storage, and injection switches.

/// One release asset offered by the preset plugin catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginAsset {
    /// Asset display name.
    pub name: String,
    /// Direct download URL.
    pub download_url: String,
    /// Declared plugin version, when the catalog or release metadata provides one.
    pub version: Option<String>,
    /// Archive size in bytes, when known.
    pub size_bytes: Option<u64>,
    /// Short release summary, when known.
    pub summary: Option<String>,
}

/// Decodes percent-encoded release asset names.
pub fn percent_decode(value: &str) -> Option<String> {
    if !value.contains('%') {
        return Some(value.to_owned());
    }
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok()?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

#[doc(hidden)]
pub mod config;
#[doc(hidden)]
pub mod load_log;
#[cfg(target_os = "windows")]
#[doc(hidden)]
pub mod remote;
#[doc(hidden)]
pub mod source;
#[doc(hidden)]
pub mod state;
#[doc(hidden)]
pub mod store;
