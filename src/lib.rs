//! Provides the native Genshin-Go launcher UI.
use nsh_core::prelude::*;

#[cfg(target_os = "windows")]
mod account_service;
pub mod accounts;
#[cfg(target_os = "windows")]
mod achievements;
#[cfg(target_os = "windows")]
mod archive_json;
#[cfg(target_os = "windows")]
mod backup;
/// Built-in packet capture support.
#[expect(dead_code, reason = "内置抓包解码由后续任务接入，当前仅由测试使用")]
mod capture;
#[cfg(target_os = "windows")]
mod community_service;
pub mod community_sign_in;
pub mod game_install;
#[cfg(target_os = "windows")]
mod growth;
#[cfg(target_os = "windows")]
mod inventory;
mod keyboard;
pub mod launcher;
/// Local `SQLite` store, app-data layout, credential protection, and archive helpers.
pub mod local_db;
#[cfg(target_os = "windows")]
mod miyoushe;
mod native_environment;
pub mod plugins;
pub mod profile;
mod role_data;
#[cfg(target_os = "windows")]
mod scanner;
#[cfg(target_os = "windows")]
mod wishes;

#[native_module("genshin-go/native")]
fn native(registry: &mut Registry) {
    #[cfg(target_os = "windows")]
    if let Some(code) = prepare_desktop_host() {
        std::process::exit(code);
    }
    registry.register::<App>();
}

/// Handles `--internal-inject-launch` before desktop GUI startup and marks the
/// process as supporting self-elevated plugin injection.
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
