//! End-to-end coverage of the offline build and verify commands.

#![expect(
    clippy::expect_used,
    reason = "fixture assertions fail fast with their context"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use genshin_data::container::{GameDataTable, GamePack, checksum_hex, inflate_document};
use genshin_data::entities::EntityCatalog;
use genshin_data_gen::{BuildOptions, PackOptions, build, pack, verify, verify_pack};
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
        observation_snapshot: None,
        output: output.to_path_buf(),
        game_version: "7.2".to_owned(),
        generated_at: Some("2026-01-01T00:00:00Z".to_owned()),
        overwrite: true,
    }
}

fn observation_options(output: &Path) -> BuildOptions {
    let mut options = options(output);
    options.observation_snapshot = Some(fixture("observation/snapshot.json"));
    options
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
fn character_splash_skill_and_constellation_icon_names_are_projected() {
    let output = temp_root("character-art-icons");
    build(&options(&output)).expect("builds fixture");
    let document = read_json(&output.join("locales/zh-CN/characters.json"));
    let entry = &document["entries"][0];
    assert_eq!(entry["gachaIconName"], "UI_Gacha_AvatarImg_Hutao");
    let depot = &entry["skillDepots"]["depot"];
    assert_eq!(depot["normalAttack"]["iconName"], "Skill_A_03");
    assert_eq!(depot["elementalSkill"]["iconName"], "Skill_A_03");
    assert_eq!(depot["elementalBurst"]["iconName"], "Skill_A_03");
    assert_eq!(
        depot["passives"][0]["iconName"],
        "UI_Talent_Inherent_Hutao_01"
    );
    assert_eq!(
        depot["constellations"][0]["iconName"],
        "UI_Talent_S_Hutao_01"
    );
}

#[test]
fn snap_dendro_main_affixes_map_to_dendro_damage_bonus() {
    let output = temp_root("dendro-main-props");
    build(&options(&output)).expect("builds fixture");
    let capture = read_json(&output.join("core/capture-protocol.json"));
    let main_props = &capture["tables"]["mainProps"];
    assert_eq!(main_props["15014"], "dendro_dmg_");
    assert_eq!(main_props["50900"], "dendro_dmg_");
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
fn observation_snapshot_fills_icons_and_is_recorded_in_manifest() {
    let output = temp_root("observation");
    let report = build(&observation_options(&output)).expect("builds with observation snapshot");
    for kind in [
        "characters",
        "weapons",
        "artifact-sets",
        "domains",
        "enemies",
        "materials",
        "foods",
        "achievement-groups",
    ] {
        assert_eq!(report.icons.get(kind), Some(&1), "{kind}");
    }

    let manifest = read_json(&output.join("manifest.json"));
    assert_eq!(manifest["observation"]["fetchedAt"], "2026-01-02T03:04:05Z");
    let snapshot_bytes =
        std::fs::read(fixture("observation/snapshot.json")).expect("reads snapshot");
    let expected = checksum_hex(&snapshot_bytes);
    assert_eq!(manifest["observation"]["sha256"], expected);

    for (file, name, url) in [
        (
            "domains",
            "祝圣秘境：炽炎 I",
            "https://webstatic.mihoyo.com/upload/op/domain/autumn-hunti.png",
        ),
        (
            "enemies",
            "丘丘人",
            "https://upload-bbs.mihoyo.com/upload/op/enemy/hilichurl.png",
        ),
        (
            "materials",
            "「勤劳」的指引",
            "https://webstatic.mihoyo.com/upload/op/material/guile-of-diligence.png",
        ),
        (
            "foods",
            "提瓦特煎蛋",
            "https://webstatic.mihoyo.com/upload/op/food/teyvat-fried-egg.png",
        ),
        (
            "achievement-groups",
            "尘世巡游·第一辑",
            "https://webstatic.mihoyo.com/upload/op/achievement/wanderer-1.png",
        ),
    ] {
        let document = read_json(&output.join(format!("locales/zh-CN/{file}.json")));
        let entry = document["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .find(|entry| entry["name"] == name)
            .expect("named entry");
        assert_eq!(entry["iconUrl"], url, "{file}");
    }

    verify(&output).expect("verifies observed repository");
}

#[test]
fn third_party_observation_icon_is_rejected_with_non_zero_exit() {
    let root = temp_root("bad-observation");
    let snapshot = root.join("snapshot.json");
    let source =
        std::fs::read_to_string(fixture("observation/snapshot.json")).expect("reads snapshot");
    std::fs::write(
        &snapshot,
        source.replace("webstatic.mihoyo.com", "icons.evil.example"),
    )
    .expect("writes bad snapshot");
    let output = root.join("repository");
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_genshin-data-gen"))
        .args([
            "build",
            "--anime-game-data",
            fixture("anime").to_str().expect("anime path"),
            "--snap-metadata",
            fixture("snap").to_str().expect("snap path"),
            "--genshin-db",
            fixture("genshin-db").to_str().expect("genshin-db path"),
            "--observation-snapshot",
            snapshot.to_str().expect("snapshot path"),
            "--output",
            output.to_str().expect("output path"),
            "--game-version",
            "7.2",
        ])
        .output()
        .expect("runs generator");
    assert_eq!(status.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&status.stderr);
    assert!(stderr.contains("icons.evil.example"), "{stderr}");
    assert!(stderr.contains("白名单"), "{stderr}");
    assert!(!output.join("manifest.json").exists());

    let error = build(&BuildOptions {
        observation_snapshot: Some(snapshot),
        ..observation_options(&output)
    })
    .expect_err("third-party icon fails");
    assert!(error.to_string().contains("icons.evil.example"));
}

#[test]
fn pack_products_pass_checksum_deflate_typed_and_minimum_gates() {
    let repository = temp_root("pack-repository");
    build(&observation_options(&repository)).expect("builds fixture");
    let dist = temp_root("pack-dist");
    let report = pack(&PackOptions {
        repository,
        output: dist.clone(),
        overwrite: true,
    })
    .expect("packs fixture");
    assert_eq!(report.files.len(), 4);
    for name in [
        "encyclopedia-v3.json",
        "encyclopedia-v3.json.deflate",
        "game-data-v2.json",
        "game-data-v2.json.deflate",
    ] {
        let artifact = report.files.get(name).expect("artifact report");
        let bytes = std::fs::read(dist.join(name)).expect("reads artifact");
        assert_eq!(artifact.bytes, bytes.len());
        assert_eq!(artifact.sha256, checksum_hex(&bytes));
    }

    let plain = std::fs::read(dist.join("encyclopedia-v3.json")).expect("reads encyclopedia");
    let deflated = std::fs::read(dist.join("encyclopedia-v3.json.deflate")).expect("reads deflate");
    assert_eq!(inflate_document(&deflated).expect("inflates"), plain);
    let pack = GamePack::<EntityCatalog>::from_bytes(&plain).expect("typed encyclopedia parses");
    assert_eq!(pack.body().characters.len(), 1);
    assert_eq!(
        pack.body().characters[0].icon.icon_url.as_deref(),
        Some("https://webstatic.mihoyo.com/upload/op/character/hutao.png")
    );
    assert!(pack.body().growth_table.is_some());
    assert!(
        pack.body()
            .materials
            .iter()
            .any(|material| material.icon.icon_url.is_some())
    );

    let game_plain = std::fs::read(dist.join("game-data-v2.json")).expect("reads game data");
    let game_deflated =
        std::fs::read(dist.join("game-data-v2.json.deflate")).expect("reads game deflate");
    assert_eq!(
        inflate_document(&game_deflated).expect("inflates game data"),
        game_plain
    );
    let table = GameDataTable::from_bytes(&game_plain).expect("typed game data parses");
    assert_eq!(table.tables().characters.len(), 1);
    assert_eq!(table.tables().artifacts.len(), 5);

    let verified = verify_pack(&dist, false).expect("pack gates pass");
    assert_eq!(verified.game_version, "7.2");
    let error = verify_pack(&dist, true).expect_err("fixture is below release minimums");
    assert!(error.to_string().contains("少于最低"));

    let mut tampered = plain;
    tampered.push(b'\n');
    std::fs::write(dist.join("encyclopedia-v3.json"), tampered).expect("tampers encyclopedia");
    assert!(verify_pack(&dist, false).is_err());
}

#[test]
fn second_pack_is_byte_identical() {
    let repository = temp_root("pack-determinism-repository");
    build(&observation_options(&repository)).expect("builds fixture");
    let first = temp_root("pack-determinism-a");
    let second = temp_root("pack-determinism-b");
    for dist in [&first, &second] {
        pack(&PackOptions {
            repository: repository.clone(),
            output: dist.clone(),
            overwrite: true,
        })
        .expect("packs fixture");
    }
    assert_eq!(all_files(&first), all_files(&second));
}

#[test]
fn unnamed_materials_use_the_explicit_exclusion_list() {
    let source = temp_root("unnamed-material-source");
    copy_dir(&fixture("anime"), &source);
    append_array_rows(
        &source.join("ExcelBinOutput/MaterialExcelConfigData.json"),
        &[
            // ID 2800 is on the reviewed exclusion list and must be skipped.
            serde_json::json!({
                "id": 2800,
                "rankLevel": 1,
                "itemType": "ITEM_MATERIAL",
                "materialType": "MATERIAL_ADSORBATE"
            }),
        ],
    );
    let output = temp_root("unnamed-material-output");
    let mut build_options = options(&output);
    build_options.anime_game_data = source;
    build(&build_options).expect("explicitly excluded nameless material is skipped");

    let materials = read_json(&output.join("locales/zh-CN/materials.json"));
    assert!(
        materials["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .all(|entry| entry["id"] != 2800)
    );
    let coverage = read_json(&output.join("reports/coverage.json"));
    assert!(
        coverage["warnings"]
            .as_array()
            .expect("warnings")
            .iter()
            .any(|warning| warning["id"] == 2800 && warning["field"] == "name")
    );
}

#[test]
fn unlisted_nameless_material_still_fails_closed() {
    let source = temp_root("unlisted-unnamed-source");
    copy_dir(&fixture("anime"), &source);
    append_array_rows(
        &source.join("ExcelBinOutput/MaterialExcelConfigData.json"),
        &[serde_json::json!({
            "id": 2900,
            "rankLevel": 1,
            "itemType": "ITEM_MATERIAL",
            "materialType": "MATERIAL_ADSORBATE"
        })],
    );
    let output = temp_root("unlisted-unnamed-output");
    let mut build_options = options(&output);
    build_options.anime_game_data = source;
    let error = build(&build_options).expect_err("unlisted nameless material must fail");
    let message = error.to_string();
    assert!(message.contains("2900"), "{message}");
    assert!(message.contains("name"), "{message}");
}

#[test]
fn key_sigil_family_uses_distinct_official_keys() {
    let source = temp_root("key-sigil-source");
    copy_dir(&fixture("anime"), &source);
    let mut rows = Vec::new();
    let mut chs = Vec::new();
    let mut en = Vec::new();
    for (index, id) in (100_934..=100_938).enumerate() {
        let hash = 7_001 + u64::try_from(index).expect("small index");
        rows.push(serde_json::json!({
            "id": id,
            "nameTextMapHash": hash,
            "rankLevel": 1,
            "itemType": "ITEM_MATERIAL",
            "materialType": "CONSUME",
            "icon": "UI_ItemIcon_KeySigil"
        }));
        chs.push((hash.to_string(), "键纹".to_owned()));
        en.push((hash.to_string(), "Key Sigil".to_owned()));
    }
    append_array_rows(
        &source.join("ExcelBinOutput/MaterialExcelConfigData.json"),
        &rows,
    );
    append_text_entries(&source.join("TextMap/TextMapCHS.json"), &chs);
    append_text_entries(&source.join("TextMap/TextMapEN.json"), &en);

    let output = temp_root("key-sigil-output");
    let mut build_options = options(&output);
    build_options.anime_game_data = source;
    build(&build_options).expect("Key Sigil family builds");

    let materials = read_json(&output.join("locales/zh-CN/materials.json"));
    let keys: BTreeMap<u64, String> = materials["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter_map(|entry| {
            let id = entry["id"].as_u64()?;
            if (100_934..=100_938).contains(&id) {
                Some((id, entry["key"].as_str()?.to_owned()))
            } else {
                None
            }
        })
        .collect();
    for (id, expected) in [
        (100_934, "KeySigil0"),
        (100_935, "KeySigil1"),
        (100_936, "KeySigil2"),
        (100_937, "KeySigil3"),
        (100_938, "KeySigil4"),
    ] {
        assert_eq!(keys.get(&id).map(String::as_str), Some(expected), "{id}");
    }
}

#[test]
fn festive_cheer_family_keeps_existing_key_and_fixes_the_new_variant() {
    let source = temp_root("festive-cheer-source");
    copy_dir(&fixture("anime"), &source);
    append_array_rows(
        &source.join("ExcelBinOutput/MaterialExcelConfigData.json"),
        &[
            serde_json::json!({
                "id": 402,
                "nameTextMapHash": 7_301,
                "descTextMapHash": 7_311,
                "rankLevel": 3,
                "itemType": "ITEM_VIRTUAL",
                "icon": "UI_ItemIcon_402"
            }),
            serde_json::json!({
                "id": 408,
                "nameTextMapHash": 7_302,
                "descTextMapHash": 7_312,
                "rankLevel": 3,
                "itemType": "ITEM_VIRTUAL",
                "icon": "UI_ItemIcon_408"
            }),
        ],
    );
    append_text_entries(
        &source.join("TextMap/TextMapCHS.json"),
        &[
            ("7301".to_owned(), "庆典氛围".to_owned()),
            ("7302".to_owned(), "庆典氛围".to_owned()),
            ("7311".to_owned(), "旧版活动氛围。".to_owned()),
            ("7312".to_owned(), "新版活动氛围。".to_owned()),
        ],
    );
    append_text_entries(
        &source.join("TextMap/TextMapEN.json"),
        &[
            ("7301".to_owned(), "Festive Cheer".to_owned()),
            ("7302".to_owned(), "Festive Cheer".to_owned()),
            ("7311".to_owned(), "Older event cheer.".to_owned()),
            ("7312".to_owned(), "Newer event cheer.".to_owned()),
        ],
    );

    let output = temp_root("festive-cheer-output");
    let mut build_options = options(&output);
    build_options.anime_game_data = source;
    build(&build_options).expect("Festive Cheer family builds");

    let materials = read_json(&output.join("locales/zh-CN/materials.json"));
    let keys: BTreeMap<u64, String> = materials["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter_map(|entry| {
            let id = entry["id"].as_u64()?;
            if id == 402 || id == 408 {
                Some((id, entry["key"].as_str()?.to_owned()))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(keys.get(&402).map(String::as_str), Some("FestiveCheer"));
    assert_eq!(keys.get(&408).map(String::as_str), Some("FestiveCheer408"));
}

#[test]
fn unregistered_material_name_collision_still_fails_closed() {
    let source = temp_root("material-collision-source");
    copy_dir(&fixture("anime"), &source);
    append_array_rows(
        &source.join("ExcelBinOutput/MaterialExcelConfigData.json"),
        &[
            serde_json::json!({
                "id": 290_001,
                "nameTextMapHash": 7_101,
                "rankLevel": 1,
                "itemType": "ITEM_MATERIAL",
                "materialType": "CONSUME"
            }),
            serde_json::json!({
                "id": 290_002,
                "nameTextMapHash": 7_102,
                "rankLevel": 1,
                "itemType": "ITEM_MATERIAL",
                "materialType": "CONSUME"
            }),
        ],
    );
    append_text_entries(
        &source.join("TextMap/TextMapCHS.json"),
        &[
            ("7101".to_owned(), "双生测试素材".to_owned()),
            ("7102".to_owned(), "双生测试素材".to_owned()),
        ],
    );
    append_text_entries(
        &source.join("TextMap/TextMapEN.json"),
        &[
            ("7101".to_owned(), "Twin Test Relic".to_owned()),
            ("7102".to_owned(), "Twin Test Relic".to_owned()),
        ],
    );

    let output = temp_root("material-collision-output");
    let mut build_options = options(&output);
    build_options.anime_game_data = source;
    let error = build(&build_options).expect_err("unregistered material collision fails");
    let message = error.to_string();
    assert!(message.contains("TwinTestRelic"), "{message}");
    assert!(message.contains("290001"), "{message}");
    assert!(message.contains("290002"), "{message}");
    assert!(message.contains("建议"), "{message}");
}

#[test]
fn unregistered_key_sigil_variant_still_fails_closed() {
    let source = temp_root("unregistered-key-sigil-source");
    copy_dir(&fixture("anime"), &source);
    append_array_rows(
        &source.join("ExcelBinOutput/MaterialExcelConfigData.json"),
        &[
            serde_json::json!({
                "id": 290_101,
                "nameTextMapHash": 7_201,
                "rankLevel": 1,
                "itemType": "ITEM_MATERIAL",
                "materialType": "CONSUME"
            }),
            serde_json::json!({
                "id": 290_102,
                "nameTextMapHash": 7_202,
                "rankLevel": 1,
                "itemType": "ITEM_MATERIAL",
                "materialType": "CONSUME"
            }),
        ],
    );
    append_text_entries(
        &source.join("TextMap/TextMapCHS.json"),
        &[
            ("7201".to_owned(), "新键纹变体".to_owned()),
            ("7202".to_owned(), "新键纹变体".to_owned()),
        ],
    );
    append_text_entries(
        &source.join("TextMap/TextMapEN.json"),
        &[
            ("7201".to_owned(), "Brand New Key Sigil".to_owned()),
            ("7202".to_owned(), "Brand New Key Sigil".to_owned()),
        ],
    );

    let output = temp_root("unregistered-key-sigil-output");
    let mut build_options = options(&output);
    build_options.anime_game_data = source;
    let error = build(&build_options).expect_err("unregistered Key Sigil variant fails");
    let message = error.to_string();
    assert!(message.contains("BrandNewKeySigil"), "{message}");
    assert!(message.contains("290101"), "{message}");
    assert!(message.contains("290102"), "{message}");
}

fn append_array_rows(path: &Path, rows: &[Value]) {
    let mut document = read_json(path);
    let array = document.as_array_mut().expect("fixture is an array");
    array.extend(rows.iter().cloned());
    let mut bytes = serde_json::to_vec_pretty(&document).expect("serializes fixture");
    bytes.push(b'\n');
    std::fs::write(path, bytes).expect("writes fixture");
}

fn append_text_entries(path: &Path, entries: &[(String, String)]) {
    let mut document = read_json(path);
    let object = document.as_object_mut().expect("text map is an object");
    for (key, value) in entries {
        object.insert(key.clone(), Value::String(value.clone()));
    }
    let mut bytes = serde_json::to_vec_pretty(&document).expect("serializes text map");
    bytes.push(b'\n');
    std::fs::write(path, bytes).expect("writes text map");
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
        observation_snapshot: std::env::var("GENSHIN_DATA_GEN_OBSERVATION_SNAPSHOT")
            .ok()
            .map(PathBuf::from),
        output: output.clone(),
        game_version: "7.2".to_owned(),
        generated_at: Some("2026-01-01T00:00:00Z".to_owned()),
        overwrite: true,
    };
    build(&options).expect("builds real upstream");
    verify(&output).expect("verifies real upstream");
    let dist = temp_root("real-upstream-dist");
    let packed = pack(&PackOptions {
        repository: output,
        output: dist.clone(),
        overwrite: true,
    })
    .expect("packs real upstream");
    assert_eq!(packed.files.len(), 4);
    verify_pack(&dist, true).expect("verifies release-sized packs");
}
