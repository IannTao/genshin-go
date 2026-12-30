//! Native module for the isolated interaction fixture.
//!
//! Offline runtime simulation and bridge injection live in
//! `genshin-go-workbench`'s `fixture` feature; this crate only registers the
//! fixture hosts and shared native bridges for the TSX fixture entry.
use nsh_core::prelude::*;

/// Fixture-only read/reset access to isolated bridge call counters.
#[module]
pub struct FixtureMetrics;

#[module]
impl FixtureMetrics {
    /// Returns how many inventory browse reads the running fixture handled.
    pub fn inventory_browse_count() -> u32 {
        genshin_go_workbench::fixture::inventory_browse_count()
    }

    /// Clears the running fixture's inventory browse counter.
    pub fn reset_inventory_browse_count() {
        genshin_go_workbench::fixture::reset_inventory_browse_count();
    }

    /// Returns how many achievement browse reads the running fixture handled.
    pub fn achievements_browse_count() -> u32 {
        genshin_go_workbench::fixture::achievements_browse_count()
    }

    /// Clears the running fixture's achievement browse counter.
    pub fn reset_achievements_browse_count() {
        genshin_go_workbench::fixture::reset_achievements_browse_count();
    }

    /// Selects the small default two-character profile fixture.
    pub fn use_small_profile_fixture() {
        genshin_go_workbench::fixture::use_small_profile_fixture();
    }

    /// Selects the contract fixture with Nahida overrides and equip fallbacks.
    pub fn use_contract_profile_fixture() {
        genshin_go_workbench::fixture::use_contract_profile_fixture();
    }

    /// Selects the 90-character large account profile fixture.
    pub fn use_large_profile_fixture() {
        genshin_go_workbench::fixture::use_large_profile_fixture();
    }

    /// Selects the small fixture whose loopback images return 404.
    pub fn use_not_found_profile_fixture() {
        genshin_go_workbench::fixture::use_not_found_profile_fixture();
    }

    /// Selects the small fixture with an unreachable image origin.
    pub fn use_offline_profile_fixture() {
        genshin_go_workbench::fixture::use_offline_profile_fixture();
    }

    /// Returns the large-fixture card order metadata.
    pub fn profile_fixture_info() -> String {
        genshin_go_workbench::fixture::profile_fixture_info()
    }

    /// Returns the loopback image response log.
    pub fn profile_image_request_log() -> String {
        genshin_go_workbench::fixture::profile_image_request_log()
    }

    /// Clears the loopback image response log.
    pub fn reset_profile_image_requests() {
        genshin_go_workbench::fixture::reset_profile_image_requests();
    }

    /// Toggles loopback image responses between 200 and 404.
    pub fn set_profile_image_failure(failed: bool) {
        genshin_go_workbench::fixture::set_profile_image_failure(failed);
    }

    /// Returns how many loopback image responses returned 200.
    pub fn profile_image_served_count() -> u32 {
        genshin_go_workbench::fixture::profile_image_served_count()
    }

    /// Returns how many loopback image responses returned 404.
    pub fn profile_image_not_found_count() -> u32 {
        genshin_go_workbench::fixture::profile_image_not_found_count()
    }

    /// Resets the store and profile projection counters.
    pub fn reset_profile_metrics() {
        genshin_go_workbench::fixture::reset_profile_metrics();
    }

    /// Returns SQLite connections opened in the measurement window.
    pub fn profile_store_connections() -> u32 {
        genshin_go_workbench::fixture::profile_store_connections()
    }

    /// Returns JSON decodes in the measurement window.
    pub fn profile_store_json_decodes() -> u32 {
        genshin_go_workbench::fixture::profile_store_json_decodes()
    }

    /// Returns SQLite rows read in the measurement window.
    pub fn profile_store_rows() -> u32 {
        genshin_go_workbench::fixture::profile_store_rows()
    }

    /// Returns snapshot projections in the measurement window.
    pub fn profile_snapshot_count() -> u32 {
        genshin_go_workbench::fixture::profile_snapshot_count()
    }

    /// Returns planner recomputes in the measurement window.
    pub fn profile_planner_recompute_count() -> u32 {
        genshin_go_workbench::fixture::profile_planner_recompute_count()
    }

    /// Returns roster card projections in the measurement window.
    pub fn profile_roster_card_count() -> u32 {
        genshin_go_workbench::fixture::profile_roster_card_count()
    }

    /// Returns detail projections in the measurement window.
    pub fn profile_detail_projection_count() -> u32 {
        genshin_go_workbench::fixture::profile_detail_projection_count()
    }

    /// Returns the last character-select bridge duration in milliseconds.
    pub fn profile_last_select_ms() -> u32 {
        genshin_go_workbench::fixture::profile_last_select_ms()
    }

    /// Returns the number of profile character-select requests in this window.
    pub fn profile_select_requests() -> u32 {
        genshin_go_workbench::fixture::profile_select_requests()
    }

    /// Returns the number of growth plans requests in this window.
    pub fn profile_growth_plans_requests() -> u32 {
        genshin_go_workbench::fixture::profile_growth_plans_requests()
    }

    /// Returns the number of growth dashboard requests in this window.
    pub fn profile_growth_dashboard_requests() -> u32 {
        genshin_go_workbench::fixture::profile_growth_dashboard_requests()
    }

    /// Returns the optional screenshot output directory.
    pub fn profile_screenshot_dir() -> String {
        genshin_go_workbench::fixture::profile_screenshot_dir()
    }
}

#[cfg(test)]
mod production_isolation_tests {
    //! Guard tests for ADR-0005: production builds and bridges must not carry
    //! fixture assets, callbacks, or hand-written cache index seeding.

    #[test]
    fn fixture_assets_and_callbacks_stay_out_of_production_paths() {
        let lib = include_str!("../../crates/workbench/src/lib.rs");
        assert!(
            lib.contains("#[cfg(any(test, feature = \"fixture\"))]\npub mod daily_note_fixture_images;"),
            "daily_note_fixture_images must stay behind the fixture feature"
        );
        let manifest = include_str!("../../crates/workbench/Cargo.toml");
        assert!(
            manifest.contains("name = \"seed_ui_fixture\"\nrequired-features = [\"fixture\"]"),
            "seed_ui_fixture must require the fixture feature"
        );
        for (name, source) in [
            (
                "achievements",
                include_str!("../../crates/workbench/src/achievements/bridge.rs"),
            ),
            (
                "inventory",
                include_str!("../../crates/workbench/src/inventory/bridge.rs"),
            ),
            (
                "icon_bridge",
                include_str!("../../crates/workbench/src/icon_bridge.rs"),
            ),
        ] {
            assert!(
                !source.contains("crate::fixture::record_"),
                "{name} production bridge must not call fixture record callbacks"
            );
        }
        let fixture = include_str!("../../crates/workbench/src/fixture/mod.rs");
        assert!(
            !fixture.contains("cache_dir.join(\"index.json\")"),
            "fixture cache seeding must go through ImageCache's internal API"
        );
        let example = include_str!("../../crates/workbench/examples/seed_ui_fixture.rs");
        assert!(
            !example.contains("index.json"),
            "seeded screenshot cache preload must go through ImageCache's internal API"
        );
    }
}

#[native_module("genshin-go/native")]
fn native(registry: &mut Registry) {
    let registry = registry
        .register::<genshin_go_workbench::fixture::FixtureHost>()
        .register::<genshin_go_workbench::fixture::ProfileHost>()
        .module::<FixtureMetrics>()
        .module::<genshin_go_workbench::NativeSettings>()
        .module::<genshin_go_workbench::NativeAccount>()
        .module::<genshin_go_workbench::NativeHomeGame>()
        .module::<genshin_go_workbench::NativePlugins>();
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
}
