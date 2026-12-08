//! Workbench capture orchestration around the shared capture data layer.

pub(crate) use genshin_go_core::capture::{game_data, login_keys, pcap, pipeline};
#[doc(hidden)]
pub(crate) mod source;
#[cfg(target_os = "windows")]
#[doc(hidden)]
pub(crate) mod sync;
