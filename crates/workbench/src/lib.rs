//! Genshin-Go native Rust extension services and TSX bridge modules.
mod account_grant;
#[cfg(target_os = "windows")]
mod account_service;
pub mod accounts;
pub use accounts::NativeAccount;
#[cfg(target_os = "windows")]
mod achievements;
#[cfg(target_os = "windows")]
pub use achievements::bridge::AchievementsBridge;
#[cfg(target_os = "windows")]
mod app_update;
mod app_version;
#[cfg(target_os = "windows")]
mod archive_json;
pub mod bridge_host;
/// Fixture-only bridge observation callbacks injected through the runtime.
#[cfg(feature = "fixture")]
mod bridge_observers;
/// Built-in packet capture support.
#[cfg_attr(
    not(target_os = "windows"),
    expect(
        dead_code,
        reason = "内置抓包同步只在 Windows 普通启动中接入，其他平台仅由单元测试使用"
    )
)]
mod capture;
pub mod community_sign_in;
mod daily_note;
/// Opaque PNG assets for the isolated daily-note and profile fixtures.
///
/// Kept behind the `fixture` feature (or unit tests) so release binaries never
/// embed the fixture Base64 resources (ADR-0005).
#[cfg(any(test, feature = "fixture"))]
pub mod daily_note_fixture_images;
mod diagnostics;
#[cfg(target_os = "windows")]
mod encyclopedia;
#[cfg(target_os = "windows")]
pub use encyclopedia::bridge::EncyclopediaBridge;
mod error_text;
/// Isolated offline runtime simulation and fixture hosts for native bridge tests.
#[cfg(all(feature = "fixture", target_os = "windows"))]
pub mod fixture;
pub mod game_install;
/// First-party in-game agent status model and runtime port.
pub mod game_proxy;
pub mod game_sign_in;
#[cfg(target_os = "windows")]
mod growth;
#[cfg(target_os = "windows")]
pub use growth::bridge::NativeGrowth;
mod hex;
#[cfg(target_os = "windows")]
mod icon_bridge;
#[cfg(target_os = "windows")]
mod image_cache;
mod instance;
#[cfg(target_os = "windows")]
mod inventory;
#[cfg(target_os = "windows")]
pub use inventory::bridge::InventoryBridge;
#[cfg(target_os = "windows")]
mod item_icon;
#[cfg(target_os = "windows")]
pub use icon_bridge::NativeIcons;
pub mod launcher;
pub use bridge_host::{BridgeHost, BridgeHostEvent};
pub use launcher::{NativeHomeGame, NativeSettings};
pub use plugins::NativePlugins;
/// Local `SQLite` store, app-data layout, credential protection, and archive helpers.
pub mod local_db;
/// Local, redacted file logging for the desktop launcher.
pub mod logging;
mod native_environment;
mod page_window;
#[cfg(target_os = "windows")]
mod planner;
#[cfg(target_os = "windows")]
pub use planner::bridge::NativePlanner;
#[cfg(target_os = "windows")]
mod playtime;
pub mod plugins;
#[cfg(target_os = "windows")]
mod presets;
pub mod profile;
#[cfg(target_os = "windows")]
mod profile_bridge;
#[cfg(all(any(test, feature = "fixture"), target_os = "windows"))]
pub mod profile_fixture_seed;
#[cfg(target_os = "windows")]
pub use profile_bridge::NativeProfile;
mod reactive_bridge;
mod role_data;
#[cfg(target_os = "windows")]
pub mod roster;
/// Re-exports the shared `settings.json` single-writer deep module.
pub mod settings {
    pub use genshin_go_core::settings::*;
}
pub mod sign_in;
mod tone;

#[cfg(target_os = "windows")]
mod wishes;
#[cfg(target_os = "windows")]
pub use wishes::NativeWishes;

/// Applies the isolated data-directory argument carried by an elevated hand-off
/// before logging or settings resolve their data directory.
#[cfg(target_os = "windows")]
pub fn prepare_desktop_environment() {
    native_environment::prepare_desktop_environment();
}

/// Blocks debug builds that lack an isolated data directory before logging or
/// UI startup; the caller exits with the returned code.
#[cfg(target_os = "windows")]
#[must_use]
pub fn prepare_desktop_guard() -> Option<i32> {
    native_environment::prepare_desktop_guard()
}

/// Handles the hidden elevated-helper arguments before desktop GUI startup.
#[cfg(target_os = "windows")]
#[must_use]
pub fn prepare_desktop_host() -> Option<i32> {
    native_environment::prepare_desktop_host()
}

/// Mark this process as started by a real desktop entry that may request
/// Windows elevation. The headless test runner never calls this.
#[cfg(target_os = "windows")]
pub fn enable_desktop_self_elevation() {
    native_environment::enable_desktop_self_elevation();
}

/// Takes the per-data-directory instance lock before the UI opens; the caller
/// exits with the returned code when another instance already owns it.
#[cfg(target_os = "windows")]
#[must_use]
pub fn prepare_desktop_instance() -> Option<i32> {
    native_environment::prepare_desktop_instance()
}

/// Runs the pre-UI guard and per-data-directory instance lock; the caller exits
/// with the returned code when this process must not open the UI.
#[cfg(target_os = "windows")]
#[must_use]
pub fn prepare_desktop_startup() -> Option<i32> {
    native_environment::prepare_desktop_startup()
}

#[cfg(test)]
mod production_isolation_tests {
    //! Guard tests for ADR-0005 production/test isolation boundaries.

    #[test]
    fn production_bridges_do_not_reference_fixture_callbacks() {
        assert!(
            !include_str!("achievements/bridge.rs").contains("crate::fixture::record_"),
            "achievements production bridge must not call fixture record callbacks"
        );
        assert!(
            !include_str!("inventory/bridge.rs").contains("crate::fixture::record_"),
            "inventory production bridge must not call fixture record callbacks"
        );
        assert!(
            !include_str!("icon_bridge.rs").contains("crate::fixture::"),
            "icon bridge production path must not reference fixture modules"
        );
    }

    #[test]
    fn fixture_assets_and_cache_seeding_stay_fixture_only() {
        let manifest = include_str!("../Cargo.toml");
        assert!(
            manifest.contains("name = \"seed_ui_fixture\"\nrequired-features = [\"fixture\"]"),
            "seed_ui_fixture example must require the fixture feature"
        );
        let fixture = include_str!("fixture/mod.rs");
        assert!(
            !fixture.contains("cache_dir.join(\"index.json\")"),
            "fixture cache seeding must use ImageCache's internal API"
        );
        let example = include_str!("../examples/seed_ui_fixture.rs");
        assert!(
            !example.contains("index.json"),
            "seeded screenshots must use ImageCache's internal API"
        );
    }
}
