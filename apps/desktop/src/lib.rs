//! Windows desktop entry point for Genshin-Go.
//!
//! The shared UI and domain code lives in `genshin-go-workbench`; this crate
//! owns the native entry surface (`nsh.json` `"rust"`) and the desktop process
//! bootstrap.

use nsh_core::desktop::{MainWindowOptions, TitleBarOptions, TitleBarStyle, WindowAttributes};
use nsh_core::prelude::*;

pub use genshin_go_workbench::App;
#[cfg(target_os = "windows")]
pub use genshin_go_workbench::prepare_desktop_environment;
#[cfg(target_os = "windows")]
pub use genshin_go_workbench::prepare_desktop_guard;
#[cfg(target_os = "windows")]
pub use genshin_go_workbench::prepare_desktop_host;
#[cfg(target_os = "windows")]
pub use genshin_go_workbench::prepare_desktop_instance;

/// The launcher's first window: the design's standard wide window
/// (`DESIGN.md` 「窗口外壳、响应式断点与防溢出」).
pub const WINDOW_SIZE: (i32, i32) = (1040, 720);

/// The design's narrow-window floor: the smallest content size the pages are
/// laid out and tested for.
pub const MIN_WINDOW_SIZE: (f32, f32) = (760.0, 600.0);

/// The app's own title bar is as tall as the top bar it draws
/// (`crates/workbench/src/launcher/topbar.rs`), so the platform centers its
/// window controls in it.
pub const TITLE_BAR_HEIGHT: f32 = 48.0;

/// The main window's launch options for `cargo run`.
///
/// `nsh run` and the packaged runners take the same ones from `nsh.json`
/// `"window"` (their generated root calls `Root::main_window_json`), which
/// `nsh_json_window_matches_the_direct_entry` keeps equal to this: the system
/// title bar is hidden and the app draws the top bar, and the window cannot be
/// resized below the design's narrow window. `cargo run` never reads
/// `nsh.json`, so it sets them here.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "窗口尺寸是 1040×720 这样的整数点，f32 精确表示"
)]
pub fn main_window_options() -> MainWindowOptions {
    let mut title_bar = TitleBarOptions::default();
    title_bar.style = TitleBarStyle::Hidden;
    title_bar.height = Some(px(TITLE_BAR_HEIGHT));

    let mut attributes = WindowAttributes::default();
    attributes.title_bar = Some(title_bar);
    attributes.min_size = Some(Some(size(px(MIN_WINDOW_SIZE.0), px(MIN_WINDOW_SIZE.1))));

    let mut window = MainWindowOptions::default();
    window.default_size = Some(size(px(WINDOW_SIZE.0 as f32), px(WINDOW_SIZE.1 as f32)));
    window.attributes = attributes;
    window
}

#[native_module("genshin-go/native")]
fn native(registry: &mut Registry) {
    #[cfg(target_os = "windows")]
    if let Some(code) = prepare_desktop_host() {
        std::process::exit(code);
    }
    registry.register::<App>();
}

/// Runs the runtime guard and per-data-directory single-instance lock inside
/// the NSH-generated host before its first window opens, without firing for
/// `nsh check`'s describe binary (which only calls `native`).
#[cfg(target_os = "windows")]
#[native_components(windows)]
fn components(_components: &nsh_platform_windows::Components) {
    if let Some(code) = genshin_go_workbench::prepare_desktop_startup() {
        std::process::exit(code);
    }
}

#[cfg(test)]
mod tests {
    use super::main_window_options;
    use nsh_core::desktop::MainWindowOptions;

    /// `nsh run` and packaged builds read `nsh.json` `"window"`; `cargo run`
    /// reads [`main_window_options`]. A change to one must change the other.
    #[test]
    fn nsh_json_window_matches_the_direct_entry() {
        let json = serde_json::from_str::<serde_json::Value>(include_str!("../../../nsh.json"))
            .unwrap_or_else(|error| panic!("nsh.json is not valid JSON: {error}"));
        let window = json
            .get("window")
            .unwrap_or_else(|| panic!("nsh.json has no \"window\" object"));
        let options = MainWindowOptions::from_json(window)
            .unwrap_or_else(|error| panic!("nsh.json \"window\": {error}"));
        assert_eq!(options, main_window_options());
    }

    /// Single-instance ownership is scoped to the resolved data directory by
    /// `genshin_go_workbench::instance`; NSH's app-id mutex must stay off.
    #[test]
    fn nsh_json_keeps_nsh_single_instance_disabled() {
        let json = serde_json::from_str::<serde_json::Value>(include_str!("../../../nsh.json"))
            .unwrap_or_else(|error| panic!("nsh.json is not valid JSON: {error}"));
        assert_eq!(
            json.get("singleInstance")
                .and_then(serde_json::Value::as_bool),
            Some(false),
            "nsh.json singleInstance must remain false; the data-directory lock owns single-instance behavior"
        );
    }
}
