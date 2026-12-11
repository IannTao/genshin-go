//! End-to-end coverage of the offline build and verify commands.

#![expect(
    clippy::expect_used,
    reason = "fixture assertions fail fast with their context"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use genshin_data_gen::{BuildOptions, build, verify};
use serde_json::Value;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn temp_root(label: &str) -> PathBuf {
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "genshin-data-gen-test-{label}-{}-{counter}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("creates test directory");
    path
}

fn options(output: &Path) -> BuildOptions {
    BuildOptions {
        anime_game_data: fixture("anime"),
        snap_metadata: fixture("snap"),
        genshin_db: fixture("genshin-db"),
        output: output.to_path_buf(),
        game_version: "7.2".to_owned(),
        generated_at: Some("2026-01-01T00:00:00Z".to_owned()),
        overwrite: true,
    }
}

fn read_json(path: &Path) -> Value {
    let bytes = std::fs::read(path).expect("reads JSON");
    serde_json::from_slice(&bytes).expect("parses JSON")
}

fn all_files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    collect(root, root, &mut files);
    files
}

fn collect(root: &Path, directory: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(directory).expect("reads directory") {
        let path = entry.expect("reads entry").path();
        if path.is_dir() {
            collect(root, &path, files);
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .expect("relative path")
            .to_string_lossy()
            .replace('\\', "/");
        files.insert(relative, std::fs::read(&path).expect("reads file"));
    }
}

fn copy_dir(source: &Path, target: &Path) {
    std::fs::create_dir_all(target).expect("creates target");
    for entry in std::fs::read_dir(source).expect("reads source") {
        let path = entry.expect("reads entry").path();
        let destination = target.join(path.file_name().expect("file name"));
        if path.is_dir() {
            copy_dir(&path, &destination);
        } else {
            std::fs::copy(&path, &destination).expect("copies file");
        }
    }
}

#[test]
fn build_then_verify_fixture() {
    let output = temp_root("roundtrip");
    let report = build(&options(&output)).expect("builds fixture");
    assert_eq!(report.counts["characters"], 1);
    assert_eq!(report.counts["weapons"], 1);
    assert_eq!(report.counts["artifact-sets"], 1);
    assert_eq!(report.counts["captureArtifacts"], 5);
    assert_eq!(report.counts["gachaEvents"], 4);
    assert!(report.conflicts > 0);
    assert!(report.warnings > 0);

    let verified = verify(&output).expect("verifies fixture");
    assert_eq!(verified.game_version, "7.2");
    assert_eq!(verified.counts["achievements"], 3);

    let manifest = read_json(&output.join("manifest.json"));
    assert_eq!(manifest["format"], "genshin-go-data-repository");
    assert_eq!(manifest["generatedAt"], "2026-01-01T00:00:00Z");
    assert_eq!(manifest["sources"]["animeGameData"]["identifier"], "anime");
    assert_eq!(
        manifest["sources"]["animeGameData"]["revision"],
        "dir:anime"
    );
    assert_eq!(manifest["sources"]["snapMetadata"]["identifier"], "snap");
    assert_eq!(manifest["sources"]["genshinDb"]["identifier"], "genshin-db");
    assert!(
        manifest["files"]
            .as_array()
            .expect("file list")
            .iter()
            .all(|file| { file["sha256"].as_str().is_some_and(|hash| hash.len() == 64) })
    );

    let conflicts = read_json(&output.join("reports/conflicts.json"));
    assert!(
        conflicts["conflicts"]
            .as_array()
            .expect("conflicts")
            .iter()
            .any(|conflict| {
                conflict["field"] == "name"
                    && conflict["chosenSource"] == "AnimeGameData"
                    && conflict["rejectedSource"] == "Snap.Metadata"
                    && conflict["chosen"] == "胡桃"
            })
    );

    let curves = read_json(&output.join("core/curves.json"));
    assert_eq!(
        curves["characterCurve"].as_array().expect("curve").len(),
        100
    );
    let experience = read_json(&output.join("core/experience.json"));
    let extra = experience["extraLevelCosts"]
        .as_array()
        .expect("extra levels");
    assert!(
        extra
            .iter()
            .any(|row| { row["level"] == 95 && row["material"] == 104_300 && row["count"] == 1 })
    );
    assert!(
        extra
            .iter()
            .any(|row| { row["level"] == 100 && row["material"] == 104_300 && row["count"] == 2 })
    );

    let gacha = read_json(&output.join("core/gacha.json"));
    assert_eq!(gacha["gachaEvents"].as_array().expect("gacha").len(), 4);
    assert!(
        gacha["standardFiveStars"]
            .as_array()
            .expect("standard")
            .len()
            >= 8
    );
}

#[test]
fn second_build_is_byte_identical() {
    let first = temp_root("determinism-a");
    let second = temp_root("determinism-b");
    build(&options(&first)).expect("first build");
    build(&options(&second)).expect("second build");
    assert_eq!(all_files(&first), all_files(&second));
}

#[test]
fn tampered_file_fails_verify() {
    let output = temp_root("tamper");
    build(&options(&output)).expect("builds fixture");
    let path = output.join("locales/zh-CN/characters.json");
    let mut bytes = std::fs::read(&path).expect("reads character file");
    bytes.extend_from_slice(b"\n ");
    std::fs::write(&path, bytes).expect("tampers file");
    let error = verify(&output).expect_err("tampered hash fails");
    let message = error.to_string();
    assert!(message.contains("characters.json"), "{message}");
}

#[test]
fn missing_domain_file_fails_verify() {
    let output = temp_root("missing");
    build(&options(&output)).expect("builds fixture");
    std::fs::remove_file(output.join("core/gacha.json")).expect("removes file");
    let error = verify(&output).expect_err("missing file fails");
    assert!(error.to_string().contains("core/gacha.json"));
}

#[test]
fn duplicate_good_key_fails_closed() {
    let source = temp_root("collision-source");
    copy_dir(&fixture("genshin-db"), &source);
    let characters = source.join("src/data/ChineseSimplified/characters");
    let original = std::fs::read_to_string(characters.join("hutao.json")).expect("reads character");
    std::fs::write(
        characters.join("hutao2.json"),
        original.replace("10000046", "10000047"),
    )
    .expect("writes duplicate character");
    std::fs::write(
        source.join("src/data/English/characters/hutao2.json"),
        br#"{ "name": "Hu Tao" }"#,
    )
    .expect("writes duplicate English name");

    let output = temp_root("collision-output");
    let mut build_options = options(&output);
    build_options.genshin_db = source;
    let error = build(&build_options).expect_err("collision fails");
    let message = error.to_string();
    assert!(message.contains("HuTao"), "{message}");
    assert!(message.contains("10000046"), "{message}");
    assert!(message.contains("10000047"), "{message}");
    assert!(message.contains("genshin-db"), "{message}");
}

#[test]
fn missing_optional_data_is_reported_as_warning() {
    let output = temp_root("warnings");
    build(&options(&output)).expect("builds fixture");
    let coverage = read_json(&output.join("reports/coverage.json"));
    let warnings = coverage["warnings"].as_array().expect("warnings");
    assert!(
        warnings
            .iter()
            .any(|warning| { warning["domain"] == "core" && warning["field"] == "characterCurve" })
    );
    assert!(
        warnings.iter().any(|warning| {
            warning["domain"] == "artifact-sets" && warning["field"] == "pieces"
        })
    );
    assert!(
        warnings.iter().any(|warning| {
            warning["domain"] == "achievements" && warning["field"] == "version"
        })
    );
}

#[test]
#[ignore = "需要本机检出 AnimeGameData、Snap.Metadata 与 genshin-db，并设置 GENSHIN_DATA_GEN_* 环境变量"]
fn real_upstream_build() {
    let Ok(anime) = std::env::var("GENSHIN_DATA_GEN_ANIME_GAME_DATA") else {
        return;
    };
    let Ok(snap) = std::env::var("GENSHIN_DATA_GEN_SNAP_METADATA") else {
        return;
    };
    let Ok(genshin) = std::env::var("GENSHIN_DATA_GEN_GENSHIN_DB") else {
        return;
    };
    let output = temp_root("real-upstream");
    let options = BuildOptions {
        anime_game_data: PathBuf::from(anime),
        snap_metadata: PathBuf::from(snap),
        genshin_db: PathBuf::from(genshin),
        output: output.clone(),
        game_version: "7.2".to_owned(),
        generated_at: Some("2026-01-01T00:00:00Z".to_owned()),
        overwrite: true,
    };
    build(&options).expect("builds real upstream");
    verify(&output).expect("verifies real upstream");
}
