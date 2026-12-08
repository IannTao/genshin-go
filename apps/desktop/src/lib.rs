//! Windows desktop entry point for Genshin-Go.
//!
//! The shared UI and domain code lives in `genshin-go-workbench`; this crate
//! owns the native entry surface (`nsh.json` `"rust"`) and the desktop process
//! bootstrap.

use nsh_core::prelude::*;

pub use genshin_go_workbench::App;
#[cfg(target_os = "windows")]
pub use genshin_go_workbench::prepare_desktop_host;

#[native_module("genshin-go/native")]
fn native(registry: &mut Registry) {
    #[cfg(target_os = "windows")]
    if let Some(code) = prepare_desktop_host() {
        std::process::exit(code);
    }
    registry.register::<App>();
}
