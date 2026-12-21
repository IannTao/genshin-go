//! Native module for the isolated interaction fixture.
//!
//! Offline runtime simulation and bridge injection live in
//! `genshin-go-workbench`'s `fixture` feature; this crate only registers the
//! fixture hosts and shared native bridges for the TSX fixture entry.
use nsh_core::prelude::*;

#[native_module("genshin-go/native")]
fn native(registry: &mut Registry) {
    let registry = registry
        .register::<genshin_go_workbench::fixture::FixtureHost>()
        .register::<genshin_go_workbench::fixture::ProfileHost>()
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
