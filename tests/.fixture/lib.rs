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
        registry.module::<genshin_go_workbench::NativeWishes>();
        registry.module::<genshin_go_workbench::NativeProfile>();
    }
}
