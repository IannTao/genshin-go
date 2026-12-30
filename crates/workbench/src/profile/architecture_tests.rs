//! Architecture guards for the profile domain split (C3 / #339).
//!
//! These guards keep `profile_bridge.rs` from regrowing planner/growth
//! forwarding shells, keep cache keys free of boolean data-capability markers,
//! ban retired in-bridge counter hooks from tests, and keep SQL table names in
//! domain stores instead of bridges.

use std::{fs, path::PathBuf};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|error| panic!("workspace root must resolve: {error}"))
}

fn read_source(root: &std::path::Path, relative: &str) -> Result<String, String> {
    fs::read_to_string(root.join(relative)).map_err(|error| format!("{relative}: {error}"))
}

fn line_count(source: &str) -> usize {
    source.lines().count()
}

fn impl_method_count(source: &str, header: &str) -> usize {
    let mut depth = 0_i32;
    let mut seen = false;
    let mut count = 0_usize;
    for line in source.lines() {
        if !seen {
            if line.trim_start().starts_with(header) {
                seen = true;
                depth += i32::try_from(line.matches('{').count()).unwrap_or(0);
                depth -= i32::try_from(line.matches('}').count()).unwrap_or(0);
            }
            continue;
        }
        let trimmed = line.trim_start();
        if depth == 1 && (trimmed.starts_with("pub(crate) fn ") || trimmed.starts_with("pub fn ")) {
            count += 1;
        }
        depth += i32::try_from(line.matches('{').count()).unwrap_or(0);
        depth -= i32::try_from(line.matches('}').count()).unwrap_or(0);
        if depth <= 0 {
            break;
        }
    }
    count
}

fn collect_rust_files(directory: &std::path::Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(directory).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            collect_rust_files(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    Ok(())
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one architecture guard audits the profile bridges, cache keys, revision table and fixture observers together"
)]
fn architecture_guard_keeps_profile_domains_split_and_revision_seams_explicit() -> Result<(), String>
{
    let root = workspace_root();

    let profile_bridge = read_source(&root, "crates/workbench/src/profile_bridge.rs")?;
    assert!(
        line_count(&profile_bridge) <= 1900,
        "profile_bridge.rs grew to {} lines; move new domains into their own bridge module",
        line_count(&profile_bridge)
    );
    assert!(
        impl_method_count(&profile_bridge, "impl NativeProfile {") <= 32,
        "NativeProfile must stay a narrow roster/preset facade; planner and growth actions belong to NativePlanner/NativeGrowth"
    );
    for forbidden in [
        "pub(crate) fn planner_",
        "pub(crate) fn growth_",
        "data_present",
        "character_growth_plans",
        "weapon_growth_plans",
        "artifact_presets",
        "SELECT ",
        "INSERT INTO",
        "UPDATE ",
        "DELETE FROM",
    ] {
        assert!(
            !profile_bridge.contains(forbidden),
            "profile_bridge.rs must not contain {forbidden:?}"
        );
    }

    let planner_bridge = read_source(&root, "crates/workbench/src/planner/bridge.rs")?;
    assert!(
        line_count(&planner_bridge) <= 600,
        "planner/bridge.rs grew to {} lines; keep it a narrow domain bridge",
        line_count(&planner_bridge)
    );
    assert!(
        impl_method_count(&planner_bridge, "impl NativePlanner {") <= 20,
        "NativePlanner method count grew past the narrow interface budget"
    );
    let growth_bridge = read_source(&root, "crates/workbench/src/growth/bridge.rs")?;
    assert!(
        line_count(&growth_bridge) <= 1500,
        "growth/bridge.rs grew to {} lines",
        line_count(&growth_bridge)
    );
    assert!(
        impl_method_count(&growth_bridge, "impl NativeGrowth {") <= 8,
        "NativeGrowth method count grew past the narrow interface budget"
    );

    let cache = read_source(&root, "crates/workbench/src/profile/cache.rs")?;
    assert!(
        cache.contains("RoleSnapshotCache"),
        "profile cache must keep the shared RoleSnapshotCache seam"
    );
    assert!(
        !cache.contains(": bool"),
        "profile cache keys must use DataRevision, not boolean capability markers"
    );
    assert!(
        cache.matches("DataRevision").count() >= 4,
        "profile cache keys must explicitly carry the encyclopedia data revision"
    );
    let analysis = read_source(&root, "crates/workbench/src/inventory/analysis.rs")?;
    assert!(
        analysis.contains("pub(crate) struct ArtifactAnalysis"),
        "inventory analysis must expose the ArtifactAnalysis deep module"
    );
    assert!(
        analysis.contains("build_target_revision")
            && analysis.contains("data_revision")
            && analysis.contains("DataRevision"),
        "ArtifactAnalysis cache keys must include build-target and data revisions"
    );

    let role_data = read_source(&root, "crates/workbench/src/role_data.rs")?;
    for required in [
        "pub(crate) growth: Signal<u64>",
        "pub(crate) planner: Signal<u64>",
        "pub(crate) presets: Signal<u64>",
        "pub(crate) data: Signal<DataRevision>",
        "pub(crate) enum DataRevision",
    ] {
        assert!(
            role_data.contains(required),
            "RoleDataRevisions must expose {required}"
        );
    }

    let banned_counter = concat!("perf", "_metrics");
    for relative in [
        "crates/workbench/src/profile_bridge.rs",
        "crates/workbench/src/profile_bridge_tests.rs",
        "crates/workbench/src/profile/cache.rs",
        "crates/workbench/src/profile/projection.rs",
        "crates/workbench/src/planner/bridge.rs",
        "crates/workbench/src/growth/bridge.rs",
        "crates/workbench/src/inventory/analysis.rs",
        "crates/workbench/src/fixture/mod.rs",
    ] {
        let source = read_source(&root, relative)?;
        assert!(
            !source.contains(banned_counter),
            "{relative} must use the fixture observer seam instead of in-bridge counter hooks"
        );
        assert!(
            !source.contains("data_present") && !source.contains("data_available"),
            "{relative} must not use bool data capability markers"
        );
    }

    let mut workbench_files = Vec::new();
    collect_rust_files(&root.join("crates/workbench/src"), &mut workbench_files)?;
    for path in workbench_files {
        if path.file_name().and_then(|name| name.to_str()) == Some("architecture_tests.rs") {
            continue;
        }
        let source = fs::read_to_string(&path).map_err(|error| error.to_string())?;
        assert!(
            !source.contains(banned_counter),
            "{} still references the retired profile counter hook",
            path.display()
        );
    }
    Ok(())
}
