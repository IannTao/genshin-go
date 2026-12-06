//! Provides the native Genshin-Go launcher UI.
use nsh_core::prelude::*;

#[cfg(target_os = "windows")]
mod account_service;
pub mod accounts;
#[cfg(target_os = "windows")]
mod achievements;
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
#[cfg(target_os = "windows")]
mod community_service;
pub mod community_sign_in;
#[cfg(target_os = "windows")]
mod encyclopedia;
pub mod game_install;
/// First-party in-game agent status model and runtime port.
pub mod game_proxy;
pub mod game_sign_in;
#[cfg(target_os = "windows")]
mod game_sign_in_service;
#[cfg(target_os = "windows")]
mod growth;
#[cfg(target_os = "windows")]
mod image_cache;
#[cfg(target_os = "windows")]
mod inventory;
mod keyboard;
pub mod launcher;
/// Local `SQLite` store, app-data layout, credential protection, and archive helpers.
pub mod local_db;
#[cfg(target_os = "windows")]
mod miyoushe;
mod native_environment;
#[cfg(target_os = "windows")]
mod playtime;
pub mod plugins;
#[cfg(target_os = "windows")]
mod presets;
pub mod profile;
mod role_data;
#[cfg(target_os = "windows")]
mod roster;

#[cfg(target_os = "windows")]
mod wishes;

#[native_module("genshin-go/workbench")]
fn native(registry: &mut Registry) {
    #[cfg(target_os = "windows")]
    if let Some(code) = prepare_desktop_host() {
        std::process::exit(code);
    }
    registry.register::<App>();
}

/// Handles the hidden elevated-helper arguments before desktop GUI startup and
/// marks the process as supporting self-elevated helpers.
#[cfg(target_os = "windows")]
#[must_use]
pub fn prepare_desktop_host() -> Option<i32> {
    native_environment::prepare_desktop_host()
}

#[component]
/// Windows launcher for the official mainland-China game.
pub fn App() -> impl IntoElement {
    launcher::launcher(launcher::WorkbenchRuntime::native())
}
