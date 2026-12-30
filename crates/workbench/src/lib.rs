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

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "bridge typing guard tests fail fast with their workspace context"
)]
mod bridge_typing_guard_tests {
    //! Architecture guards for typed native bridge contracts (C4 / #340).

    use std::{
        fs,
        path::{Path, PathBuf},
    };

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .expect("workspace root")
    }

    fn collect_files(directory: &Path, extension: &str, files: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(directory).expect("read dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                collect_files(&path, extension, files);
            } else if path.extension().and_then(|value| value.to_str()) == Some(extension) {
                files.push(path);
            }
        }
    }

    fn relative(root: &Path, path: &Path) -> String {
        path.strip_prefix(root)
            .expect("strip root")
            .to_string_lossy()
            .replace('\\', "/")
    }

    fn has_value_token(text: &str) -> bool {
        text.split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|token| token == "Value")
    }

    fn native_contract_methods_using_value(root: &Path) -> Vec<(String, String)> {
        let source_root = root.join("crates/workbench/src");
        let mut files = Vec::new();
        collect_files(&source_root, "rs", &mut files);
        let mut found = Vec::new();
        for path in files {
            let relative = relative(root, &path);
            let raw = fs::read_to_string(&path).expect("read rust source");
            let production = raw.split("\n#[cfg(test)]").next().unwrap_or(&raw);
            let lines = production.lines().collect::<Vec<_>>();
            let mut index = 0;
            while index < lines.len() {
                if lines[index].trim() == "#[module]" {
                    let mut cursor = index + 1;
                    let mut impl_line = None;
                    while cursor < lines.len() && cursor < index + 40 {
                        let trimmed = lines[cursor].trim();
                        if trimmed.starts_with("impl ") && trimmed.ends_with('{') {
                            impl_line = Some(cursor);
                            break;
                        }
                        if trimmed == "#[module]" || trimmed.starts_with("pub struct ") {
                            break;
                        }
                        cursor += 1;
                    }
                    if let Some(impl_start) = impl_line {
                        let mut method_line = impl_start + 1;
                        while method_line < lines.len() && lines[method_line] != "}" {
                            let line = lines[method_line];
                            let indent = line.len() - line.trim_start().len();
                            let trimmed = line.trim_start();
                            if indent <= 4
                                && (trimmed.starts_with("pub fn ")
                                    || trimmed.starts_with("pub(crate) fn ")
                                    || trimmed.starts_with("pub async fn ")
                                    || trimmed.starts_with("pub(crate) async fn "))
                            {
                                let mut signature = line.trim().to_owned();
                                let mut end = method_line;
                                while !signature.contains('{') && end + 1 < lines.len() {
                                    end += 1;
                                    signature.push(' ');
                                    signature.push_str(lines[end].trim());
                                }
                                if has_value_token(&signature) {
                                    let name = signature
                                        .split("fn ")
                                        .nth(1)
                                        .and_then(|rest| rest.split('(').next())
                                        .unwrap_or("<unknown>")
                                        .to_owned();
                                    found.push((relative.clone(), name));
                                }
                                method_line = end;
                            }
                            method_line += 1;
                        }
                        index = impl_start;
                    }
                }
                index += 1;
            }
        }
        found
    }

    #[test]
    fn native_module_contracts_do_not_return_untyped_value() {
        let root = root();
        let violations = native_contract_methods_using_value(&root);
        assert!(
            violations.is_empty(),
            "native module request/response contracts must use #[derive(JsObject)] types; the Value allowlist is empty (C4 phase 2 cleared profile/planner/growth/icon): {violations:?}"
        );
        let typed_contracts = [
            "crates/workbench/src/achievements/bridge.rs",
            "crates/workbench/src/encyclopedia/bridge.rs",
            "crates/workbench/src/inventory/bridge.rs",
            "crates/workbench/src/wishes/bridge.rs",
        ];
        for file in typed_contracts {
            let source = fs::read_to_string(root.join(file)).expect("read migrated bridge");
            let production = source.split("\n#[cfg(test)]").next().unwrap_or(&source);
            assert!(
                !production.contains("serde_json::Value"),
                "{file} must not leak serde_json::Value into its contract"
            );
        }
        for file in [
            "crates/workbench/src/profile_bridge.rs",
            "crates/workbench/src/planner/bridge.rs",
            "crates/workbench/src/growth/bridge.rs",
        ] {
            let source = fs::read_to_string(root.join(file)).expect("read profile domain bridge");
            let production = source.split("\n#[cfg(test)]").next().unwrap_or(&source);
            assert!(
                !production.contains("serde_json::Value"),
                "{file} must consume typed JsObject contracts instead of serde_json::Value"
            );
        }
    }

    #[test]
    fn shallow_bridge_wrappers_and_duplicate_dtos_stay_deleted() {
        let root = root();
        let ui_root = root.join("ui");
        let mut files = Vec::new();
        collect_files(&ui_root, "ts", &mut files);
        collect_files(&ui_root, "tsx", &mut files);
        let contract_types = [
            "AchievementBrowseResponse",
            "AchievementGroupProjection",
            "AchievementRowProjection",
            "EncyclopediaDetailResponse",
            "EncyclopediaBrowseResponse",
            "EncyclopediaStatusResponse",
            "InventoryBrowseResponse",
            "InventoryDiffResponse",
            "InventoryEnhanceResponse",
            "InventoryArtifactAnalysisResponse",
            "WishesSnapshot",
            "WishesOverview",
            "PoolCard",
            "DetailResponse",
            "ProfileSnapshot",
            "CharacterDetail",
            "RosterCard",
            "PresetsSnapshot",
            "PlannerSnapshot",
            "PlannerTarget",
            "GrowthDashboardResponse",
            "GrowthPlansResponse",
            "GrowthPreviewResponse",
            "MaterialRow",
            "ProfileIconRef",
        ];
        let mut violations = Vec::new();
        for path in files {
            let relative = relative(&root, &path);
            let source = fs::read_to_string(&path).expect("read ui source");
            if Path::new(&relative)
                .file_name()
                .and_then(|name| name.to_str())
                == Some("bridge.ts")
            {
                violations.push(format!(
                    "{relative} reintroduces a shallow bridge.ts wrapper; call genshin-go/native directly"
                ));
            }
            if relative.ends_with("/types.ts") {
                for ty in contract_types {
                    let interface = format!("export interface {ty}");
                    let alias = format!("export type {ty} ");
                    if source.contains(&interface) || source.contains(&alias) {
                        violations.push(format!(
                            "{relative} redefines generated contract type {ty}; import it from genshin-go/native"
                        ));
                    }
                }
            }
        }
        assert!(
            violations.is_empty(),
            "typed bridge guard failed: {violations:?}"
        );
    }

    #[test]
    fn generated_native_declaration_snapshot_is_current() {
        let root = root();
        let snapshot_path = root.join("types/genshin-go-native.d.ts");
        let generated_path = root.join(".nsh/types/genshin-go/native.d.ts");
        let snapshot = fs::read_to_string(&snapshot_path).expect("read tracked native types");
        assert!(
            snapshot.starts_with("// Generated by nsh from its Rust sources: do not edit."),
            "types/genshin-go-native.d.ts must stay the NSH-generated declaration snapshot"
        );
        for interface in [
            "export interface AchievementsBridgeModule",
            "export interface EncyclopediaBridgeModule",
            "export interface InventoryBridgeModule",
            "export interface NativeWishesModule",
            "export interface WishesSnapshot",
            "export interface InventoryBrowseResponse",
            "export interface EncyclopediaDetailResponse",
            "export interface AchievementBrowseResponse",
            "export interface NativeProfileModule",
            "export interface NativePlannerModule",
            "export interface NativeGrowthModule",
            "export interface NativeIconsModule",
            "export interface ProfileSnapshot",
            "export interface PlannerSnapshot",
            "export interface GrowthDashboardResponse",
            "export type ProfileIconRef",
        ] {
            assert!(
                snapshot.contains(interface),
                "generated declaration is missing {interface}"
            );
        }
        if generated_path.exists() {
            let generated =
                fs::read_to_string(&generated_path).expect("read generated native types");
            let normalize = |text: &str| text.replace("\r\n", "\n");
            assert_eq!(
                normalize(&snapshot),
                normalize(&generated),
                "types/genshin-go-native.d.ts is stale; run nsh check then ./scripts/check-native-types.ps1 -Sync"
            );
        }
    }
}
