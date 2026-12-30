//! Architecture guards for the artifact snapshot seam and `local_db` boundary.

use std::{
    fs,
    path::{Path, PathBuf},
};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn collect_rust_files(directory: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_rust_files(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    Ok(())
}

fn crate_sources() -> Result<Vec<(String, String)>, Box<dyn std::error::Error>> {
    let root = workspace_root();
    let mut paths = Vec::new();
    for name in [
        "core",
        "workbench",
        "artifact-engine",
        "genshin-data",
        "proxy-protocol",
    ] {
        let directory = root.join("crates").join(name).join("src");
        if directory.is_dir() {
            collect_rust_files(&directory, &mut paths)?;
        }
    }
    let mut sources = Vec::new();
    for path in paths {
        let relative = path
            .strip_prefix(&root)?
            .to_string_lossy()
            .replace('\\', "/");
        if relative == "crates/core/src/architecture_tests.rs" {
            continue;
        }
        let content = fs::read_to_string(&path)?;
        sources.push((relative, content));
    }
    Ok(sources)
}

#[test]
fn local_db_source_keeps_only_connection_transaction_and_migration_roles()
-> Result<(), Box<dyn std::error::Error>> {
    let source = fs::read_to_string(
        workspace_root()
            .join("crates")
            .join("core")
            .join("src")
            .join("local_db.rs"),
    )?;
    for forbidden in [
        "SELECT ",
        "INSERT INTO",
        "UPDATE ",
        "DELETE FROM",
        "CREATE TABLE",
        "ALTER TABLE",
        "json_each",
        "json_extract",
        "serde_json",
    ] {
        assert!(
            !source.contains(forbidden),
            "local_db.rs must not contain SQL/JSON implementation: {forbidden}"
        );
    }
    for table in [
        "uid_spaces",
        "uid_history",
        "active_uid",
        "account_authorization",
        "passport_device",
        "wish_records",
        "achievement_records",
        "owned_characters",
        "inventory_snapshots",
        "material_catalog",
        "inventory_materials",
        "character_growth_plans",
        "weapon_growth_plans",
        "game_sign_in_settings",
        "game_sign_in_records",
        "playtime_sessions",
        "artifact_presets",
        "artifact_preset_slots",
        "artifact_preset_automation",
        "artifact_preset_results",
        "artifact_auto_wear",
        "artifact_auto_wear_global",
        "account_profile_cache",
        "daily_note_cache",
        "artifact_build_targets",
        "artifact_scenarios",
        "artifact_triage_settings",
        "artifact_resource_state",
    ] {
        assert!(
            !source.contains(table),
            "local_db.rs must not reference domain table: {table}"
        );
    }
    Ok(())
}

#[test]
fn artifact_snapshot_has_one_parse_seam_and_no_shadow_models()
-> Result<(), Box<dyn std::error::Error>> {
    let sources = crate_sources()?;
    let snapshot_path = "crates/core/src/inventory/snapshot.rs";
    let mut snapshot_parsers = Vec::new();
    for (path, content) in &sources {
        if content.contains("无法读取已保存的圣遗物快照") {
            snapshot_parsers.push(path.clone());
        }
        for forbidden in [
            "json_each(artifacts_json)",
            "json_extract(value",
            "fn decode_snapshot_artifacts",
            "fn decode_inventory_artifacts",
            "fn artifact_initial_substats",
            "fn equipped_artifacts",
            "fn equipped_weapons",
            "artifact_levels",
        ] {
            assert!(
                !content.contains(forbidden),
                "{path} still contains forbidden legacy artifact seam: {forbidden}"
            );
        }
        if path == "crates/core/src/inventory.rs" {
            for removed in [
                "pub struct ArtifactEntry",
                "pub struct EquippedArtifact",
                "pub struct ArtifactSubstat",
                "pub struct EquippedArtifacts",
            ] {
                assert!(
                    !content.contains(removed),
                    "inventory.rs still defines shadow artifact model: {removed}"
                );
            }
        }
    }
    assert_eq!(
        snapshot_parsers,
        vec![snapshot_path.to_owned()],
        "artifacts_json must decode through one snapshot seam"
    );
    let snapshot = sources
        .iter()
        .find(|(path, _)| path == snapshot_path)
        .map(|(_, content)| content)
        .ok_or("missing snapshot seam source")?;
    assert_eq!(
        snapshot.matches("serde_json::from_str").count(),
        1,
        "snapshot seam must own the single artifacts_json serde parse"
    );
    assert!(snapshot.contains("pub struct ArtifactSnapshotEntry"));
    assert!(snapshot.contains("pub fn decode_artifacts_json"));

    let profile_projection = sources
        .iter()
        .find(|(path, _)| path == "crates/workbench/src/profile/projection.rs")
        .map(|(_, content)| content)
        .ok_or("missing profile projection source")?;
    let static_stats_start = profile_projection
        .find("fn static_stats_json(")
        .ok_or("missing static_stats_json")?;
    let signature = &profile_projection[static_stats_start..static_stats_start + 180];
    assert!(
        signature.contains("artifacts: &[ArtifactSnapshotEntry]"),
        "static_stats_json must consume typed snapshot entries"
    );
    assert!(!profile_projection.contains("artifacts.get(\"slots\")"));
    let profile_bridge = sources
        .iter()
        .find(|(path, _)| path == "crates/workbench/src/profile_bridge.rs")
        .map(|(_, content)| content)
        .ok_or("missing profile bridge source")?;
    assert!(!profile_bridge.contains("artifacts.get(\"slots\")"));

    let evaluation = sources
        .iter()
        .find(|(path, _)| path == "crates/artifact-engine/src/evaluation.rs")
        .map(|(_, content)| content)
        .ok_or("missing evaluation source")?;
    assert!(evaluation.contains("pub rarity: Option<u8>"));
    assert!(evaluation.contains("pub level: Option<u8>"));
    Ok(())
}

#[test]
fn seam_cleanup_stays_removed_and_core_lookup_stays_parameterized()
-> Result<(), Box<dyn std::error::Error>> {
    let root = workspace_root();
    for removed in [
        "crates/workbench/src/account_service.rs",
        "crates/workbench/src/game_proxy.rs",
        "crates/workbench/src/local_db.rs",
        "crates/workbench/src/roster.rs",
        "ui/design/components/BodyText.tsx",
        "ui/design/components/StatusStrip.tsx",
        "ui/design/components/PageToolbar.tsx",
    ] {
        assert!(
            !root.join(removed).exists(),
            "C9 removed passthrough/unused module regressed: {removed}"
        );
    }
    let sources = crate_sources()?;
    let mut fake_catalog_defs = Vec::new();
    for (path, content) in &sources {
        for forbidden in [
            "trait AppUpdateDriver",
            "trait LoginItemHost",
            "trait PluginInjection",
            "fn convert_optimizer_build",
        ] {
            assert!(
                !content.contains(forbidden),
                "{path} reintroduced deleted single-impl seam or dead helper: {forbidden}"
            );
        }
        if content.contains("struct FakeCatalog") {
            fake_catalog_defs.push(path.clone());
        }
    }
    assert_eq!(
        fake_catalog_defs,
        vec!["crates/artifact-engine/src/test_support.rs".to_owned()],
        "FakeCatalog must live only in artifact-engine test_support.rs"
    );
    let presets_store = sources
        .iter()
        .find(|(path, _)| path == "crates/workbench/src/presets/store.rs")
        .map(|(_, content)| content)
        .ok_or("missing presets store source")?;
    assert!(presets_store.contains("WHERE id = ?2 AND uid = ?1"));
    assert!(!presets_store.contains("load_presets(tx, uid, None).map("));
    Ok(())
}

#[test]
fn artifact_labels_have_one_authoritative_source() -> Result<(), Box<dyn std::error::Error>> {
    let sources = crate_sources()?;
    let label_source = "crates/genshin-data/src/keys.rs";
    let labels = [
        "生之花",
        "死之羽",
        "时之沙",
        "空之杯",
        "理之冠",
        "生命值",
        "生命值百分比",
        "攻击力",
        "攻击力百分比",
        "防御力",
        "防御力百分比",
        "元素精通",
        "元素充能效率",
        "暴击率",
        "暴击伤害",
        "治疗加成",
        "物理伤害加成",
        "风元素伤害加成",
        "岩元素伤害加成",
        "雷元素伤害加成",
        "水元素伤害加成",
        "火元素伤害加成",
        "冰元素伤害加成",
        "草元素伤害加成",
    ];
    let mut found_source = false;
    for (path, content) in &sources {
        if path == label_source {
            found_source = true;
        }
        for label in labels {
            let pattern = format!("=> \"{label}\"");
            if path != label_source {
                assert!(
                    !content.contains(&pattern),
                    "{path} duplicates authoritative label arm {pattern}"
                );
            }
        }
    }
    assert!(found_source, "missing shared artifact label source");
    let source = sources
        .iter()
        .find(|(path, _)| path == label_source)
        .map(|(_, content)| content)
        .ok_or("missing label source")?;
    for label in labels {
        assert!(
            source.contains(&format!("\"{label}\"")),
            "label source missing {label}"
        );
    }
    Ok(())
}
