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
    registry.register::<App>();
}

/// Handles `--internal-inject-launch` before desktop GUI startup when running
/// from the native Windows binary entry point.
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
