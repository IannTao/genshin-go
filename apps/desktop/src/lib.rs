//! Windows desktop extension crate for Genshin-Go.
//!
//! The shared services and native bridge entry points live in
//! `genshin-go-workbench`; this crate owns the NSH native module surface
//! (`nsh.json` `"rust"`) and the desktop process bootstrap.

use genshin_go_workbench::settings::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
};
use nsh_core::desktop::{MainWindowOptions, TitleBarOptions, TitleBarStyle, WindowAttributes};
use nsh_core::prelude::*;

#[cfg(target_os = "windows")]
pub use genshin_go_workbench::enable_desktop_self_elevation;
#[cfg(target_os = "windows")]
pub use genshin_go_workbench::prepare_desktop_environment;
#[cfg(target_os = "windows")]
pub use genshin_go_workbench::prepare_desktop_guard;
#[cfg(target_os = "windows")]
pub use genshin_go_workbench::prepare_desktop_host;
#[cfg(target_os = "windows")]
pub use genshin_go_workbench::prepare_desktop_instance;
pub use genshin_go_workbench::{
    BridgeHost, NativeAccount, NativeHomeGame, NativePlugins, NativeSettings,
};

/// The launcher's first window: the design's default `1920×1280` wide
/// desktop viewport (`DESIGN.md` 「窗口外壳、响应式断点与防溢出」). NSH fits a
/// default window larger than the display work area to that work area
/// (visible frame included) and centers it, so smaller screens keep the top
/// bar and bottom edge on-screen; manual resizing still stops at
/// [`MIN_WINDOW_SIZE`].
#[expect(
    clippy::cast_possible_wrap,
    reason = "窗口默认尺寸是 1920×1280 这样的正整数，远小于 i32 上限"
)]
pub const WINDOW_SIZE: (i32, i32) = (DEFAULT_WINDOW_WIDTH as i32, DEFAULT_WINDOW_HEIGHT as i32);

/// The design's narrow-window floor: the smallest content size the pages are
/// laid out and tested for.
#[expect(
    clippy::cast_precision_loss,
    reason = "最小窗口尺寸是 760×600 这样的整数点，f32 精确表示"
)]
pub const MIN_WINDOW_SIZE: (f32, f32) = (MIN_WINDOW_WIDTH as f32, MIN_WINDOW_HEIGHT as f32);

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
/// `nsh.json`, so it sets them here. A default window larger than the active
/// display work area is fitted to that work area by NSH's opening placement
/// (frame and taskbar respected, then centered).
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "窗口尺寸是 1920×1280 这样的整数点，f32 精确表示"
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
    #[cfg(target_os = "windows")]
    {
        registry.module::<genshin_go_workbench::EncyclopediaBridge>();
        registry.module::<genshin_go_workbench::InventoryBridge>();
        registry.module::<genshin_go_workbench::AchievementsBridge>();
        registry.module::<genshin_go_workbench::NativeIcons>();
        registry.module::<genshin_go_workbench::NativeWishes>();
        registry.module::<genshin_go_workbench::NativeProfile>();
        registry.module::<genshin_go_workbench::NativePlanner>();
        registry.module::<genshin_go_workbench::NativeGrowth>();
    }
    registry
        .register::<BridgeHost>()
        .module::<NativeSettings>()
        .module::<NativeAccount>()
        .module::<NativeHomeGame>()
        .module::<NativePlugins>();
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

    /// The default launch window is the wide desktop `1920×1280` viewport; NSH
    /// fits it to the display work area when a smaller screen cannot hold it.
    #[test]
    fn default_window_is_wide_desktop_1920_by_1280() {
        assert_eq!(super::WINDOW_SIZE, (1920, 1280));
        assert_eq!(super::MIN_WINDOW_SIZE, (760.0, 600.0));
    }

    /// Saved settings clamp against the same minimum and default the window
    /// opens with, so the settings module and the entry constants stay in step.
    #[test]
    fn core_window_defaults_match_the_direct_entry() {
        use genshin_go_workbench::settings::{
            DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
        };
        assert_eq!(
            super::WINDOW_SIZE,
            (
                i32::try_from(DEFAULT_WINDOW_WIDTH).unwrap_or_else(|error| panic!("{error}")),
                i32::try_from(DEFAULT_WINDOW_HEIGHT).unwrap_or_else(|error| panic!("{error}")),
            )
        );
        assert_eq!(
            super::MIN_WINDOW_SIZE,
            (
                f32::from(
                    u16::try_from(MIN_WINDOW_WIDTH).unwrap_or_else(|error| panic!("{error}"))
                ),
                f32::from(
                    u16::try_from(MIN_WINDOW_HEIGHT).unwrap_or_else(|error| panic!("{error}"))
                ),
            )
        );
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
