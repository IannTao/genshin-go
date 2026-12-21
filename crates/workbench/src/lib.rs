//! Provides the native Genshin-Go launcher UI.
use nsh_core::prelude::*;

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
mod diagnostics;
#[cfg(target_os = "windows")]
mod encyclopedia;
#[cfg(target_os = "windows")]
pub use encyclopedia::bridge::EncyclopediaBridge;
mod error_text;
pub mod game_install;
/// First-party in-game agent status model and runtime port.
pub mod game_proxy;
pub mod game_sign_in;
#[cfg(target_os = "windows")]
mod growth;
mod hex;
#[cfg(target_os = "windows")]
mod image_cache;
mod instance;
#[cfg(target_os = "windows")]
mod inventory;
#[cfg(target_os = "windows")]
pub use inventory::bridge::InventoryBridge;
#[cfg(target_os = "windows")]
mod item_icon;
pub mod launcher;
pub use launcher::{NativeHomeGame, NativeSettings, Workbench, WorkbenchEvent, WorkbenchProps};
pub use plugins::NativePlugins;
/// Local `SQLite` store, app-data layout, credential protection, and archive helpers.
pub mod local_db;
/// Local, redacted file logging for the desktop launcher.
pub mod logging;
mod native_environment;
#[cfg(target_os = "windows")]
mod playtime;
pub mod plugins;
#[cfg(target_os = "windows")]
mod presets;
pub mod profile;
#[cfg(target_os = "windows")]
mod profile_bridge;
#[cfg(all(feature = "fixture", target_os = "windows"))]
pub mod profile_fixture_seed;
#[cfg(target_os = "windows")]
pub use profile_bridge::NativeProfile;
mod role_data;
#[cfg(target_os = "windows")]
mod roster;
/// Re-exports the shared `settings.json` single-writer deep module.
pub mod settings {
    pub use genshin_go_core::settings::*;
}
pub mod sign_in;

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

#[component]
/// Windows launcher for the official mainland-China game.
pub fn App() -> impl IntoElement {
    // `nsh test` mounts the root component in a headless runner that never
    // passes through the desktop entries' startup guard. Refuse to construct
    // the native runtime without an isolated data directory there too, so a
    // bare test invocation can never read or write the real user data.
    #[cfg(target_os = "windows")]
    if crate::instance::refuse_unusable_development_launch() {
        eprintln!(
            "开发构建必须通过 ./scripts/dev-launch.ps1 启动，或显式设置绝对路径的 GENSHIN_GO_DATA_DIR；拒绝使用默认用户数据目录。"
        );
        std::process::exit(2);
    }
    launcher::launcher(launcher::WorkbenchRuntime::native())
}
