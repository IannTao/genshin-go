use super::*;
use std::{
    cell::Cell,
    fs,
    rc::Rc,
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
            "genshin-go-game-data-{name}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        Ok(Self { root })
    }

    fn cache_path(&self) -> PathBuf {
        self.root.join("game-data.json")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn valid_data(revision: &str) -> GameData {
    let mut weapons = BTreeMap::new();
    for offset in 0..201_u32 {
        weapons.insert(
            100_000 + offset,
            Weapon {
                key: format!("Weapon{offset}"),
                name: "测试武器".into(),
                rarity: 5,
            },
        );
    }
    let mut artifacts = BTreeMap::new();
    for offset in 0..3_001_u32 {
        artifacts.insert(
            200_000 + offset,
            Artifact {
                set: "TestSet".into(),
                set_name: "测试套装".into(),
                slot: Slot::Flower,
                rarity: 5,
            },
        );
    }
    let mut affixes = BTreeMap::new();
    for offset in 0..201_u32 {
        affixes.insert(
            300_000 + offset,
            Affix {
                property: "critRate_".into(),
                value: 3.5,
            },
        );
    }
    let mut characters = BTreeMap::new();
    for offset in 0..101_u32 {
        characters.insert(
            400_000 + offset,
            Character {
                key: format!("Character{offset}"),
                name: "测试角色".into(),
            },
        );
    }
    let mut skills = BTreeMap::new();
    for offset in 0..101_u32 {
        skills.insert(500_000 + offset, SkillType::Auto);
    }
    let counts = Counts {
        weapons: weapons.len(),
        artifacts: artifacts.len(),
        affixes: affixes.len(),
        characters: characters.len(),
        skills: skills.len(),
    };
    GameData {
        format: FORMAT.into(),
        version: SCHEMA_VERSION,
        source_revision: revision.into(),
        game_version: "7.2".into(),
        counts,
        weapons,
        artifacts,
        affixes,
        characters,
        skills,
    }
}

fn valid_bytes(revision: &str) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&valid_data(revision)).map_err(|error| error.to_string())
}

fn corrupted(case: &str) -> Result<Vec<u8>, String> {
    let mut data = valid_data("corrupted");
    match case {
        "format" => data.format = "other-format".into(),
        "version" => data.version = SCHEMA_VERSION + 1,
        "game-version" => data.game_version.clear(),
        "catalog" => data.artifacts.clear(),
        other => return Err(format!("未知损坏场景：{other}")),
    }
    serde_json::to_vec(&data).map_err(|error| error.to_string())
}

#[test]
fn bundled_blob_decodes_to_the_asset_file() -> Result<(), String> {
    let asset = include_bytes!("../../../../../assets/game-data.json");
    assert_eq!(super::bundled_bytes()?.as_slice(), asset.as_slice());
    Ok(())
}

#[test]
fn bundled_document_passes_production_validation() -> Result<(), String> {
    let data = GameData::parse(&super::bundled_bytes()?)?;
    assert_eq!(data.version, SCHEMA_VERSION);
    assert!(data.weapons.len() >= MINIMUMS.weapons);
    assert!(data.artifacts.len() >= MINIMUMS.artifacts);
    assert!(data.affixes.len() >= MINIMUMS.affixes);
    assert!(data.characters.len() >= MINIMUMS.characters);
    assert!(data.skills.len() >= MINIMUMS.skills);
    Ok(())
}

#[tokio::test]
async fn fresh_cache_is_reused_without_downloading() -> Result<(), String> {
    let dir = TempDir::new("fresh")?;
    let path = dir.cache_path();
    write_cache(&path, 1_000, &valid_data("cached"))?;
    let calls = Rc::new(Cell::new(0));
    let observed = calls.clone();
    let loaded = load_with(
        &path,
        "https://example.invalid/game-data.json".into(),
        1_000 + CACHE_TTL_SECS - 1,
        |_url| async move {
            observed.set(observed.get() + 1);
            Err("缓存有效期内不应下载".to_owned())
        },
    )
    .await;
    assert_eq!(calls.get(), 0);
    assert_eq!(loaded.source, Source::Cache);
    assert_eq!(loaded.data.source_revision, "cached");
    assert!(loaded.warning.is_none());
    Ok(())
}

#[tokio::test]
async fn future_cache_timestamp_is_refreshed_instead_of_trusted() -> Result<(), String> {
    let dir = TempDir::new("future")?;
    let path = dir.cache_path();
    write_cache(&path, 5_000, &valid_data("cached"))?;
    let next = valid_bytes("downloaded")?;
    let loaded = load_with(
        &path,
        "https://example.invalid/game-data.json".into(),
        1_000,
        |_url| async move { Ok(next) },
    )
    .await;
    assert_eq!(loaded.source, Source::Downloaded);
    assert_eq!(loaded.data.source_revision, "downloaded");
    Ok(())
}

#[tokio::test]
async fn expired_cache_downloads_and_replaces_the_cache() -> Result<(), String> {
    let dir = TempDir::new("expired")?;
    let path = dir.cache_path();
    write_cache(&path, 1_000, &valid_data("cached"))?;
    let next = valid_bytes("downloaded")?;
    let loaded = load_with(
        &path,
        "https://example.invalid/game-data.json".into(),
        1_000 + CACHE_TTL_SECS,
        |_url| async move { Ok(next) },
    )
    .await;
    assert_eq!(loaded.source, Source::Downloaded);
    assert_eq!(loaded.data.source_revision, "downloaded");
    assert!(loaded.warning.is_none());
    let refreshed = read_cache(&path)?.ok_or("更新后未写入本地缓存")?;
    assert_eq!(refreshed.fetched_at, 1_000 + CACHE_TTL_SECS);
    assert_eq!(refreshed.data.source_revision, "downloaded");
    Ok(())
}

#[tokio::test]
async fn download_failure_keeps_the_stale_cache() -> Result<(), String> {
    let dir = TempDir::new("offline")?;
    let path = dir.cache_path();
    write_cache(&path, 1_000, &valid_data("cached"))?;
    let loaded = load_with(
        &path,
        "https://example.invalid/game-data.json".into(),
        1_000 + CACHE_TTL_SECS,
        |_url| async move { Err("网络不可达".to_owned()) },
    )
    .await;
    assert_eq!(loaded.source, Source::Cache);
    assert_eq!(loaded.data.source_revision, "cached");
    let warning = loaded.warning.ok_or("回退缓存时缺少告警")?;
    assert!(warning.contains("网络不可达"));
    assert!(warning.contains("本地缓存"));
    Ok(())
}

#[tokio::test]
async fn invalid_download_is_rejected_and_preserves_the_previous_cache() -> Result<(), String> {
    let dir = TempDir::new("invalid")?;
    let path = dir.cache_path();
    write_cache(&path, 1_000, &valid_data("cached"))?;
    let before = fs::read(&path).map_err(|error| error.to_string())?;
    for (case, expected) in [
        ("format", "格式不受支持"),
        ("version", "版本不受支持"),
        ("game-version", "游戏版本标记"),
        ("catalog", "目录不完整"),
    ] {
        let payload = corrupted(case)?;
        let loaded = load_with(
            &path,
            "https://example.invalid/game-data.json".into(),
            1_000 + CACHE_TTL_SECS,
            |_url| async move { Ok(payload) },
        )
        .await;
        assert_eq!(loaded.source, Source::Cache, "{case}");
        assert_eq!(loaded.data.source_revision, "cached", "{case}");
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
    let loaded = load_with(
        &path,
        "https://example.invalid/game-data.json".into(),
        1_000 + CACHE_TTL_SECS,
        |_url| async move { Err("网络不可达".to_owned()) },
    )
    .await;
    assert_eq!(loaded.source, Source::Bundled);
    assert!(loaded.data.weapons.len() >= MINIMUMS.weapons);
    let warning = loaded.warning.ok_or("回退内置数据时缺少告警")?;
    assert!(warning.contains("网络不可达"));
    assert!(warning.contains("本地缓存不可用"));
    assert!(warning.contains("内置基础映射"));
    Ok(())
}

#[tokio::test]
async fn first_run_offline_uses_bundled_tables() -> Result<(), String> {
    let dir = TempDir::new("first-run")?;
    let loaded = load_with(
        &dir.cache_path(),
        "https://example.invalid/game-data.json".into(),
        1_000,
        |_url| async move { Err("离线".to_owned()) },
    )
    .await;
    assert_eq!(loaded.source, Source::Bundled);
    assert!(loaded.data.weapons.len() >= MINIMUMS.weapons);
    let warning = loaded.warning.ok_or("首次离线时缺少告警")?;
    assert!(warning.contains("离线"));
    assert!(warning.contains("内置基础映射"));
    Ok(())
}

#[test]
fn local_override_document_is_used_without_network() -> Result<(), String> {
    let dir = TempDir::new("override")?;
    let path = dir.cache_path();
    fs::write(&path, valid_bytes("fixture")?).map_err(|error| error.to_string())?;
    let loaded = load_local(&path);
    assert_eq!(loaded.source, Source::Local);
    assert_eq!(loaded.data.source_revision, "fixture");
    assert!(loaded.warning.is_none());
    Ok(())
}

#[test]
fn missing_mappings_warn_without_dropping_other_entries() {
    let mut data = valid_data("resolver");
    data.weapons.insert(
        7,
        Weapon {
            key: "KnownWeapon".into(),
            name: "已知武器".into(),
            rarity: 5,
        },
    );
    let mut resolver = data.resolver();
    assert_eq!(resolver.weapon(999_999).map(|_| ()), None);
    assert_eq!(resolver.weapon(999_999).map(|_| ()), None);
    assert!(resolver.weapon(7).is_some());
    assert!(resolver.artifact(200_000).is_some());
    assert!(resolver.affix(300_000).is_some());
    assert!(resolver.character(400_000).is_some());
    assert!(resolver.skill(500_000).is_some());

    let warnings = resolver.warnings();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("武器"));
    assert!(warnings[0].contains("999999"));
    assert!(warnings[0].contains("已跳过"));
}

#[test]
fn affix_and_slot_expose_good_keys() {
    let percent = Affix {
        property: "critRate_".into(),
        value: 3.5,
    };
    let flat = Affix {
        property: "eleMas".into(),
        value: 20.0,
    };
    assert!(percent.is_percentage());
    assert!(!flat.is_percentage());
    assert_eq!(Slot::Flower.good_name(), "flower");
    assert_eq!(Slot::Goblet.good_name(), "goblet");
}
