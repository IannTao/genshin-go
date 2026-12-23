#![expect(
    clippy::expect_used,
    reason = "fixture construction and assertions fail fast with their context"
)]

use super::*;
use crate::http::MemoryTransport;
use genshin_data::container::{DocumentMeta, GameDataTable, checksum_hex};
use std::{
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

struct TempDir {
    root: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Result<Self, String> {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "genshin-go-game-data-v2-{name}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        Ok(Self { root })
    }

    fn cache_path(&self) -> PathBuf {
        self.root.join("game-data-v2.json")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn bundled_plain() -> &'static [u8] {
    include_bytes!("../../../../../assets/game-data-v2.json")
}

fn bundled() -> GameData {
    GameData::parse(bundled_plain()).expect("bundled game data parses")
}

fn with_revision(revision: &str) -> GameData {
    let data = bundled();
    GameData::new(
        DocumentMeta {
            game_version: data.meta().game_version.clone(),
            source_revision: revision.to_owned(),
            generated_at: data.meta().generated_at.clone(),
        },
        data.tables().clone(),
    )
}

fn encode(data: &GameData) -> Vec<u8> {
    GameDataTable::new(data.meta().clone(), data.tables().clone())
        .to_bytes()
        .expect("encodes a game data document")
}

fn valid_bytes(revision: &str) -> Vec<u8> {
    encode(&with_revision(revision))
}

/// Wraps one JSON object with its trailing checksum member.
fn seal(payload: &str) -> Vec<u8> {
    assert!(payload.ends_with('}'), "payload must be a JSON object");
    let checksum = checksum_hex(payload.as_bytes());
    let mut document = payload[..payload.len() - 1].to_owned();
    document.push_str(",\"checksum\":\"");
    document.push_str(&checksum);
    document.push_str("\"}");
    document.into_bytes()
}

fn first_id<T>(table: &BTreeMap<TableId, T>) -> u32 {
    table.keys().next().map_or(0, |id| id.get())
}

fn assert_major_minor(version: &str) {
    let mut parts = version.split('.');
    let major = parts.next().unwrap_or_default();
    let minor = parts.next().unwrap_or_default();
    assert!(
        parts.next().is_none()
            && !major.is_empty()
            && major.chars().all(|ch| ch.is_ascii_digit())
            && major != "0"
            && !minor.is_empty()
            && minor.chars().all(|ch| ch.is_ascii_digit()),
        "版本号应为 major.minor 数字格式，实际为 {version:?}"
    );
}

fn corrupted(case: &str) -> Vec<u8> {
    match case {
        "checksum" => {
            let mut document = valid_bytes("corrupted");
            let index = document.len() - 3;
            document[index] ^= 0x01;
            document
        }
        "version" => seal(
            r#"{"format":"genshin-go-game-data","version":3,"gameVersion":"7.2","sourceRevision":"corrupted","generatedAt":"2026-01-01T00:00:00Z","characters":{},"skills":{},"weapons":{},"artifacts":{},"mainProps":{},"subAffixes":{},"materials":{}}"#,
        ),
        "catalog" => {
            let mut data = with_revision("corrupted");
            data.tables_mut().characters.clear();
            encode(&data)
        }
        other => panic!("unknown corruption case {other}"),
    }
}

#[test]
fn embedded_baseline_inflates_to_the_plain_asset_byte_for_byte() -> Result<(), String> {
    let inflated = super::bundled_bytes()?;
    assert_eq!(inflated.as_slice(), bundled_plain());
    let data = GameData::parse(&inflated)?;
    assert_eq!(data.tables(), bundled().tables());
    assert_eq!(data.meta(), bundled().meta());
    Ok(())
}

#[test]
fn bundled_document_passes_production_validation_and_exposes_v2_rows() {
    let data = bundled();
    assert_major_minor(&data.meta().game_version);
    assert!(data.tables().characters.len() >= MINIMUMS.characters);
    assert!(data.tables().skills.len() >= MINIMUMS.skills);
    assert!(data.tables().weapons.len() >= MINIMUMS.weapons);
    assert!(data.tables().artifacts.len() >= MINIMUMS.artifacts);
    assert!(data.tables().main_props.len() >= MINIMUMS.main_props);
    assert!(data.tables().sub_affixes.len() >= MINIMUMS.sub_affixes);
    assert!(data.tables().materials.len() >= MINIMUMS.materials);
    let mut resolver = data.resolver();
    assert_eq!(
        resolver.character(10_000_003).map(|row| row.key.as_str()),
        Some("Jean")
    );
    assert_eq!(
        resolver.weapon(11_101).map(|row| row.key.as_str()),
        Some("DullBlade")
    );
    assert_eq!(
        resolver.artifact(20_412).map(|row| row.slot.as_str()),
        Some("goblet")
    );
    assert_eq!(resolver.main_prop(15_002), Some("hp_"));
    assert_eq!(resolver.main_prop(15_014), Some("dendro_dmg_"));
    assert_eq!(resolver.main_prop(50_900), Some("dendro_dmg_"));
    assert_eq!(
        resolver.sub_affix(101_031).map(|row| row.property.as_str()),
        Some("hp_")
    );
    assert_eq!(resolver.material(202), Some("Mora"));
    assert!(resolver.warnings().is_empty(), "{:?}", resolver.warnings());
}

#[tokio::test]
async fn fresh_cache_is_reused_without_downloading() -> Result<(), String> {
    let dir = TempDir::new("fresh")?;
    let path = dir.cache_path();
    write_cache(&path, 1_000, &with_revision("cached"))?;
    let transport = MemoryTransport::connect_failure();
    let loaded = load_with(
        &path,
        "https://example.invalid/game-data-v2.json".into(),
        1_000 + CACHE_TTL_SECS - 1,
        &transport,
    )
    .await;
    assert_eq!(transport.calls(), 0);
    assert_eq!(loaded.source, Source::Cache);
    assert_eq!(loaded.data.meta().source_revision, "cached");
    assert!(loaded.warning.is_none());
    Ok(())
}

#[tokio::test]
async fn future_cache_timestamp_is_refreshed_instead_of_trusted() -> Result<(), String> {
    let dir = TempDir::new("future")?;
    let path = dir.cache_path();
    write_cache(&path, 5_000, &with_revision("cached"))?;
    let next = valid_bytes("downloaded");
    let transport = MemoryTransport::body(next);
    let loaded = load_with(
        &path,
        "https://example.invalid/game-data-v2.json".into(),
        1_000,
        &transport,
    )
    .await;
    assert_eq!(loaded.source, Source::Downloaded);
    assert_eq!(loaded.data.meta().source_revision, "downloaded");
    Ok(())
}

#[tokio::test]
async fn expired_cache_downloads_and_replaces_the_cache() -> Result<(), String> {
    let dir = TempDir::new("expired")?;
    let path = dir.cache_path();
    write_cache(&path, 1_000, &with_revision("cached"))?;
    let next = valid_bytes("downloaded");
    let transport = MemoryTransport::body(next);
    let loaded = load_with(
        &path,
        "https://example.invalid/game-data-v2.json".into(),
        1_000 + CACHE_TTL_SECS,
        &transport,
    )
    .await;
    assert_eq!(loaded.source, Source::Downloaded);
    assert_eq!(loaded.data.meta().source_revision, "downloaded");
    assert!(loaded.warning.is_none());
    let refreshed = read_cache(&path)?.ok_or("刷新后未写入本地缓存")?;
    assert_eq!(refreshed.0, 1_000 + CACHE_TTL_SECS);
    assert_eq!(refreshed.1.meta().source_revision, "downloaded");
    Ok(())
}

#[tokio::test]
async fn download_failure_keeps_the_stale_cache() -> Result<(), String> {
    let dir = TempDir::new("offline")?;
    let path = dir.cache_path();
    write_cache(&path, 1_000, &with_revision("cached"))?;
    let transport = MemoryTransport::connect_failure();
    let loaded = load_with(
        &path,
        "https://example.invalid/game-data-v2.json".into(),
        1_000 + CACHE_TTL_SECS,
        &transport,
    )
    .await;
    assert_eq!(loaded.source, Source::Cache);
    assert_eq!(loaded.data.meta().source_revision, "cached");
    let warning = loaded.warning.ok_or("回退缓存时缺少告警")?;
    assert!(warning.contains("无法连接下载服务器"));
    assert!(warning.contains("本地缓存"));
    Ok(())
}

#[tokio::test]
async fn download_timeout_keeps_the_stale_cache() -> Result<(), String> {
    let dir = TempDir::new("timeout")?;
    let path = dir.cache_path();
    write_cache(&path, 1_000, &with_revision("cached"))?;
    let transport = MemoryTransport::timeout();
    let loaded = load_with(
        &path,
        "https://example.invalid/game-data-v2.json".into(),
        1_000 + CACHE_TTL_SECS,
        &transport,
    )
    .await;
    assert_eq!(loaded.source, Source::Cache);
    assert_eq!(loaded.data.meta().source_revision, "cached");
    let warning = loaded.warning.ok_or("超时回退时缺少告警")?;
    assert!(warning.contains("超时"));
    assert!(warning.contains("本地缓存"));
    Ok(())
}

#[tokio::test]
async fn invalid_download_is_rejected_and_preserves_the_previous_cache() -> Result<(), String> {
    let dir = TempDir::new("invalid")?;
    let path = dir.cache_path();
    write_cache(&path, 1_000, &with_revision("cached"))?;
    let before = fs::read(&path).map_err(|error| error.to_string())?;
    for (case, expected) in [
        ("checksum", "校验失配"),
        ("version", "版本不受支持"),
        ("catalog", "目录不完整"),
    ] {
        let payload = corrupted(case);
        let transport = MemoryTransport::body(payload);
        let loaded = load_with(
            &path,
            "https://example.invalid/game-data-v2.json".into(),
            1_000 + CACHE_TTL_SECS,
            &transport,
        )
        .await;
        assert_eq!(loaded.source, Source::Cache, "{case}");
        assert_eq!(loaded.data.meta().source_revision, "cached", "{case}");
        let warning = loaded.warning.ok_or("拒绝新数据时缺少告警")?;
        assert!(warning.contains(expected), "{case}: {warning}");
        assert!(warning.contains("本地缓存"), "{case}: {warning}");
        let after = fs::read(&path).map_err(|error| error.to_string())?;
        assert_eq!(after, before, "{case}");
    }
    Ok(())
}

#[tokio::test]
async fn corrupt_cache_and_offline_download_use_bundled_tables() -> Result<(), String> {
    let dir = TempDir::new("corrupt")?;
    let path = dir.cache_path();
    fs::write(&path, b"not json").map_err(|error| error.to_string())?;
    let transport = MemoryTransport::connect_failure();
    let loaded = load_with(
        &path,
        "https://example.invalid/game-data-v2.json".into(),
        1_000 + CACHE_TTL_SECS,
        &transport,
    )
    .await;
    assert_eq!(loaded.source, Source::Bundled);
    assert!(loaded.data.tables().weapons.len() >= MINIMUMS.weapons);
    let warning = loaded.warning.ok_or("坏缓存回退时缺少告警")?;
    assert!(warning.contains("无法连接下载服务器"));
    assert!(warning.contains("本地缓存不可用"));
    assert!(warning.contains("内置基础映射"));
    Ok(())
}

#[tokio::test]
async fn first_run_offline_uses_bundled_tables() -> Result<(), String> {
    let dir = TempDir::new("first-run")?;
    let transport = MemoryTransport::connect_failure();
    let loaded = load_with(
        &dir.cache_path(),
        "https://example.invalid/game-data-v2.json".into(),
        1_000,
        &transport,
    )
    .await;
    assert_eq!(loaded.source, Source::Bundled);
    assert!(loaded.data.tables().weapons.len() >= MINIMUMS.weapons);
    let warning = loaded.warning.ok_or("首次离线时缺少告警")?;
    assert!(warning.contains("无法连接下载服务器"));
    assert!(warning.contains("内置基础映射"));
    Ok(())
}

#[test]
fn local_override_document_is_used_without_network() -> Result<(), String> {
    let dir = TempDir::new("override")?;
    let path = dir.cache_path();
    fs::write(&path, valid_bytes("fixture")).map_err(|error| error.to_string())?;
    let resource = test_resource(&path, &data_url());
    let loaded = load_local(&path, &resource);
    assert_eq!(loaded.source, Source::Local);
    assert_eq!(loaded.data.meta().source_revision, "fixture");
    assert!(loaded.warning.is_none());
    Ok(())
}

#[test]
fn invalid_local_override_falls_back_to_bundled_tables() -> Result<(), String> {
    let dir = TempDir::new("bad-override")?;
    let path = dir.cache_path();
    fs::write(&path, b"broken").map_err(|error| error.to_string())?;
    let resource = test_resource(&path, &data_url());
    let loaded = load_local(&path, &resource);
    assert_eq!(loaded.source, Source::Bundled);
    let warning = loaded.warning.ok_or("自定义数据损坏时缺少告警")?;
    assert!(warning.contains("自定义游戏数据表不可用"));
    assert!(warning.contains("内置基础映射"));
    Ok(())
}

#[test]
fn missing_mappings_warn_per_category_without_dropping_other_entries() {
    let data = bundled();
    let weapon = first_id(&data.tables().weapons);
    let artifact = first_id(&data.tables().artifacts);
    let main_prop = first_id(&data.tables().main_props);
    let sub_affix = first_id(&data.tables().sub_affixes);
    let character = first_id(&data.tables().characters);
    let skill = first_id(&data.tables().skills);
    let material = first_id(&data.tables().materials);

    let mut resolver = data.resolver();
    assert_eq!(resolver.weapon(999_999).map(|_| ()), None);
    assert_eq!(resolver.weapon(999_999).map(|_| ()), None);
    assert!(resolver.weapon(weapon).is_some());
    assert!(resolver.artifact(artifact).is_some());
    assert!(resolver.main_prop(main_prop).is_some());
    assert!(resolver.sub_affix(sub_affix).is_some());
    assert!(resolver.character(character).is_some());
    assert!(resolver.skill(skill).is_some());
    assert!(resolver.material(material).is_some());
    assert_eq!(resolver.artifact(999_998).map(|_| ()), None);
    assert_eq!(resolver.main_prop(999_997).map(|_| ()), None);
    assert_eq!(resolver.sub_affix(999_996).map(|_| ()), None);
    assert_eq!(resolver.character(999_995).map(|_| ()), None);
    assert_eq!(resolver.skill(999_994).map(|_| ()), None);
    assert_eq!(resolver.material(999_993).map(|_| ()), None);

    let warnings = resolver.warnings();
    assert_eq!(warnings.len(), 7);
    for (label, id) in [
        ("武器", "999999"),
        ("圣遗物", "999998"),
        ("主词条", "999997"),
        ("副词条", "999996"),
        ("角色", "999995"),
        ("技能", "999994"),
        ("材料", "999993"),
    ] {
        let warning = warnings
            .iter()
            .find(|warning| warning.contains(label))
            .unwrap_or_else(|| panic!("missing {label} warning: {warnings:?}"));
        assert!(warning.contains(id), "{label}: {warning}");
    }
}

#[test]
fn table_rows_are_validated_before_use() {
    assert!(with_revision("invalid").validate().is_ok());

    let mut invalid_weapon = with_revision("invalid");
    invalid_weapon
        .tables_mut()
        .weapons
        .values_mut()
        .next()
        .expect("a weapon row")
        .rarity = 0;
    assert!(invalid_weapon.validate().is_err());

    let mut invalid_main_prop = with_revision("invalid");
    invalid_main_prop
        .tables_mut()
        .main_props
        .values_mut()
        .next()
        .expect("a main prop row")
        .push_str("_not-a-key");
    assert!(invalid_main_prop.validate().is_err());
}
