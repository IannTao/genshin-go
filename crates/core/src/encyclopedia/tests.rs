use super::*;

use crate::http::{Client, Config as HttpConfig, MemoryTransport};
use genshin_data::entities::Character;
use serde_json::{Map, Value};
use std::{
    fs,
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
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
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("encyclopedia-tests")
            .join(format!(
                "genshin-go-encyclopedia-{name}-{}-{unique}",
                std::process::id()
            ));
        fs::create_dir_all(&root).map_err(|error| format!("{}：{error}", root.display()))?;
        Ok(Self { root })
    }

    fn cache_path(&self) -> PathBuf {
        self.root.join("encyclopedia-v3.json")
    }

    fn fixture_path(&self) -> PathBuf {
        self.root.join("fixture-encyclopedia-v3.json")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn bundled_data() -> Result<Arc<Data>, String> {
    let data = Data::parse(&super::bundled_bytes()?)?;
    Ok(Arc::new(data))
}

fn bundled_value() -> Result<Value, String> {
    serde_json::from_slice(&super::bundled_bytes()?).map_err(|error| error.to_string())
}

fn resign(value: &Value) -> Result<Vec<u8>, String> {
    let mut object = value
        .as_object()
        .cloned()
        .ok_or("测试资料包必须是 JSON 对象")?;
    object.remove("checksum");
    let payload = serde_json::to_vec(&Value::Object(object)).map_err(|error| error.to_string())?;
    let checksum = genshin_data::container::checksum_hex(&payload);
    let mut signed = payload;
    signed.pop();
    signed.extend_from_slice(format!(",\"checksum\":\"{checksum}\"}}").as_bytes());
    Ok(signed)
}

fn modified(mutate: impl FnOnce(&mut Map<String, Value>)) -> Result<Vec<u8>, String> {
    let mut value = bundled_value()?;
    let object = value.as_object_mut().ok_or("测试资料包必须是 JSON 对象")?;
    mutate(object);
    resign(&Value::Object(object.clone()))
}

fn bundled_document() -> Result<String, String> {
    String::from_utf8(trim_newlines(&super::bundled_bytes()?).to_vec())
        .map_err(|error| error.to_string())
}

fn bundled_game_version() -> Result<String, String> {
    let value = bundled_value()?;
    value
        .get("gameVersion")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "内置资料包缺少 gameVersion".to_owned())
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

fn http_transport(timeout: Duration) -> Client {
    Client::new(HttpConfig {
        timeout: Some(timeout),
        connect_timeout: timeout,
        ..HttpConfig::default()
    })
}

fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 0.01,
        "期望 {expected}，实际 {actual}"
    );
}

fn lookup(data: &Data, key: &str) -> Result<EntryRef, String> {
    data.by_good_key(key).ok_or_else(|| format!("未反查 {key}"))
}

fn character<'a>(data: &'a Data, key: &str) -> Result<&'a Character, String> {
    data.character(lookup(data, key)?)
        .ok_or_else(|| format!("{key} 不是角色"))
}

fn depot(character: &Character) -> Result<&genshin_data::entities::SkillDepot, String> {
    character
        .skill_depots()
        .first()
        .copied()
        .ok_or_else(|| "角色缺少技能库".to_owned())
}

#[test]
fn bundled_blob_decodes_to_the_asset_file() -> Result<(), String> {
    let asset = include_bytes!("../../../../assets/encyclopedia-v3.json");
    assert_eq!(super::bundled_bytes()?.as_slice(), asset.as_slice());
    Ok(())
}

#[test]
fn bundled_pack_is_a_typed_v3_document() -> Result<(), String> {
    let document: Value = bundled_value()?;
    assert_eq!(document["format"], "genshin-go-encyclopedia");
    assert_eq!(document["version"], 3);
    let data = bundled_data()?;
    assert_major_minor(data.game_version());
    assert_ne!(data.source_revision(), "");
    assert_ne!(data.generated_at(), "");
    for category in Category::ALL {
        assert!(
            data.entries(category).len() >= category.minimum(),
            "{} 条目少于最低要求",
            category.label()
        );
    }
    assert!(data.growth().is_some());
    Ok(())
}

#[test]
fn bundled_pack_passes_generator_verification() -> Result<(), String> {
    // The runtime validator and the generator share the same strong typed
    // container, so the published artifact must round-trip byte for byte.
    let bytes = super::bundled_bytes()?;
    let deflated = include_bytes!("../../../../assets/encyclopedia-v3.json.deflate");
    assert_eq!(
        genshin_data::container::inflate_document(deflated).map_err(|error| error.to_string())?,
        bytes,
        "raw deflate baseline must inflate to the plain document"
    );
    let data = Data::parse(&bytes)?;
    let catalog = data.catalog();
    for (label, actual, minimum) in [
        (
            "characters",
            catalog.characters.len(),
            Category::Characters.minimum(),
        ),
        (
            "weapons",
            catalog.weapons.len(),
            Category::Weapons.minimum(),
        ),
        (
            "artifact-sets",
            catalog.artifact_sets.len(),
            Category::ArtifactSets.minimum(),
        ),
        (
            "materials",
            catalog.materials.len(),
            Category::Materials.minimum(),
        ),
        (
            "domains",
            catalog.domains.len(),
            Category::Domains.minimum(),
        ),
        (
            "enemies",
            catalog.enemies.len(),
            Category::Enemies.minimum(),
        ),
        (
            "achievements",
            catalog.achievements.len(),
            Category::Achievements.minimum(),
        ),
        (
            "achievement-groups",
            catalog.achievement_groups.len(),
            Category::AchievementGroups.minimum(),
        ),
        ("foods", catalog.foods.len(), Category::Foods.minimum()),
        ("crafts", catalog.crafts.len(), Category::Crafts.minimum()),
    ] {
        assert!(
            actual >= minimum,
            "{label} 条目 {actual} 少于最低要求 {minimum}"
        );
    }
    Ok(())
}

#[test]
fn search_stays_chinese_and_hides_internal_keys() -> Result<(), String> {
    let data = bundled_data()?;
    let hutao = lookup(&data, "HuTao")?;
    assert!(data.search("胡桃").contains(&hutao), "中文名称未命中角色");
    // Skill and constellation names locate the owning character directly.
    for query in ["血梅香", "安神秘法", "蝶引来生"] {
        assert!(
            data.search(query).contains(&hutao),
            "技能或命座关键词 {query} 未命中胡桃"
        );
    }
    for query in ["HuTao", "hutao", "10000046", "StaffOfHoma"] {
        assert!(
            data.search(query).is_empty(),
            "搜索暴露了 GOOD 键或内部 ID：{query}"
        );
    }
    assert_eq!(data.search("  "), Vec::new());
    Ok(())
}

#[test]
fn search_accepts_version_numbers_and_letters_without_exposing_keys() -> Result<(), String> {
    let data = bundled_data()?;
    for version in ["4.2", "5.0"] {
        let target = data
            .catalog()
            .achievements
            .iter()
            .enumerate()
            .find(|(_, achievement)| achievement.version == version)
            .map(|(index, _)| EntryRef {
                category: Category::Achievements,
                index,
            })
            .ok_or_else(|| format!("missing achievement version {version}"))?;
        assert!(
            data.search(version).contains(&target),
            "version query {version} should find its achievement"
        );
    }
    // Latin letters are allowed, but hidden keys and internal IDs still never match.
    for query in ["HuTao", "10000046", "StaffOfHoma"] {
        assert!(
            data.search(query).is_empty(),
            "search must not expose keys or internal IDs: {query}"
        );
    }
    Ok(())
}

#[test]
fn bundled_artifact_sets_do_not_contain_acquisition_note_as_two_piece_effect() -> Result<(), String>
{
    let data = bundled_data()?;
    let mut checked = 0_usize;
    for &entry in data.entries(Category::ArtifactSets) {
        let set = data
            .artifact_set(entry)
            .ok_or("artifact set entry missing")?;
        let two_piece = set.two_piece_effect.as_deref().unwrap_or_default();
        assert!(
            !two_piece.contains("还圣奥迹获得"),
            "artifact set {} still carries the acquisition note",
            data.slug(entry)
        );
        if !two_piece.trim().is_empty() {
            checked += 1;
        }
    }
    assert!(
        checked >= 60,
        "expected two-piece effects for the catalog: {checked}"
    );
    Ok(())
}

#[test]
fn silent_lookup_resolves_known_keys_and_falls_back() -> Result<(), String> {
    let data = bundled_data()?;
    let hutao = lookup(&data, "HuTao")?;
    assert_eq!(data.name(hutao), "胡桃");
    assert_eq!(data.slug(hutao), "hutao");
    assert_eq!(data.name(lookup(&data, "StaffOfHoma")?), "护摩之杖");
    assert_eq!(
        data.name(lookup(&data, "CrimsonWitchOfFlames")?),
        "炽烈的炎之魔女"
    );
    assert_eq!(
        data.name(lookup(&data, "GuideToDiligence")?),
        "「勤劳」的指引"
    );
    let achievement = data.achievement_by_id(81_669).ok_or("未反查成就")?;
    assert_eq!(data.name(achievement), "二十五只甘撒");

    assert!(data.by_good_key("UnknownKey123").is_none());
    assert!(data.by_good_key("").is_none());
    let traveler = data
        .by_good_key("TravelerAnemo")
        .ok_or("未反查旅行者元素别名")?;
    assert_eq!(data.name(traveler), "旅行者");
    assert!(data.by_internal_id(Category::Characters, -1).is_none());
    assert!(data.achievement_by_id(1).is_none());
    assert_eq!(
        data.by_internal_id(Category::Characters, 10_000_046)
            .map(|entry| data.name(entry)),
        Some("胡桃")
    );
    Ok(())
}

#[test]
fn typed_character_stats_cover_levels_and_phases() -> Result<(), String> {
    let data = bundled_data()?;
    let growth = data.growth().ok_or("缺少成长表")?;
    let hutao = character(&data, "HuTao")?;
    assert_eq!(
        data.character_level_caps(hutao),
        [20, 40, 50, 60, 70, 80, 90]
    );

    let level_one = calc::character_stats(hutao, growth, calc::CharacterTrial::new(1, 0))
        .map_err(|error| error.to_string())?;
    approx(level_one.hp, 1210.7164);
    approx(level_one.attack, 8.2859);
    approx(level_one.defense, 68.2062);
    approx(level_one.crit_rate, 0.05);
    approx(level_one.crit_damage, 0.5);

    let level_max = calc::character_stats(hutao, growth, calc::CharacterTrial::new(90, 6))
        .map_err(|error| error.to_string())?;
    assert!(level_max.hp > level_one.hp * 10.0);
    assert!(level_max.attack > level_one.attack * 10.0);
    let specialized = level_max.specialized.ok_or("缺少满级突破加成")?;
    assert_eq!(specialized.stat, genshin_data::keys::StatKey::CritDamage);
    approx(specialized.value, 0.384);

    let caps = [20_u8, 40, 50, 60, 70, 80, 90];
    for phase in 0..=6_u8 {
        let minimum = if phase == 0 {
            1
        } else {
            caps[usize::from(phase - 1)]
        };
        for level in 1..=90_u8 {
            let expected = level >= minimum && level <= caps[usize::from(phase)];
            assert_eq!(
                calc::character_stats(hutao, growth, calc::CharacterTrial::new(level, phase))
                    .is_ok(),
                expected,
                "{level} 级 / {phase} 阶可用性不符"
            );
        }
    }
    Ok(())
}

#[test]
fn typed_weapon_stats_and_refinement_cover_all_steps() -> Result<(), String> {
    let data = bundled_data()?;
    let growth = data.growth().ok_or("缺少成长表")?;
    let homa = data
        .weapon(lookup(&data, "StaffOfHoma")?)
        .ok_or("缺少护摩之杖")?;
    assert_eq!(data.weapon_level_caps(homa), [20, 40, 50, 60, 70, 80, 90]);

    let level_one = calc::weapon_stats(homa, growth, calc::WeaponTrial::new(1, 0, 1))
        .map_err(|error| error.to_string())?;
    approx(level_one.attack, 45.9364);
    let specialized = level_one.secondary.ok_or("缺少武器副属性")?;
    assert_eq!(specialized.stat, genshin_data::keys::StatKey::CritDamage);
    approx(specialized.value, 0.144);

    let level_max = calc::weapon_stats(homa, growth, calc::WeaponTrial::new(90, 6, 1))
        .map_err(|error| error.to_string())?;
    approx(level_max.attack, 608.074_597);
    let specialized = level_max.secondary.ok_or("缺少满级武器副属性")?;
    approx(specialized.value, 0.661_536);

    let rank_one = data.weapon_refinement(homa, 1)?;
    assert!(rank_one.description.contains("生命值提升20%"));
    assert_eq!(rank_one.values, ["20%", "0.8%", "1%"]);
    let rank_five = data.weapon_refinement(homa, 5)?;
    assert!(rank_five.description.contains("生命值提升40%"));
    assert_eq!(rank_five.values, ["40%", "1.6%", "1.8%"]);
    for rank in [0, 6] {
        assert!(data.weapon_refinement(homa, rank).is_err());
    }
    Ok(())
}

#[test]
fn material_users_cross_link_characters_and_weapons() -> Result<(), String> {
    let data = bundled_data()?;
    let silk = lookup(&data, "SilkFlower")?;
    let silk_users = data.material_users(silk);
    assert!(
        silk_users
            .characters
            .iter()
            .any(|&entry| data.name(entry) == "胡桃"),
        "霓裳花应关联胡桃"
    );
    assert_eq!(silk_users.weapons.len(), 0);

    let branch = data
        .find_name(Category::Materials, "地脉的旧枝")
        .ok_or("未找到地脉的旧枝")?;
    assert_ne!(data.material_users(branch).weapons.len(), 0);

    // The 7.2 pack records no talent material costs, so a talent book that only
    // appears in the capture tables must not invent a consumer.
    let guide = lookup(&data, "GuideToDiligence")?;
    assert!(
        data.material_users(guide).characters.is_empty(),
        "无天赋材料数据时不应虚构角色关联"
    );
    Ok(())
}

#[test]
fn linked_lookups_cross_reference_details() -> Result<(), String> {
    let data = bundled_data()?;
    assert_eq!(
        data.find_linked(Some(100_029), "霓裳花")
            .map(|entry| data.name(entry)),
        Some("霓裳花")
    );
    let artifact = lookup(&data, "CrimsonWitchOfFlames")?;
    assert!(
        !data.artifact_domains(artifact).is_empty(),
        "圣遗物未关联产出秘境"
    );
    let group = data
        .find_name(Category::AchievementGroups, "天地万象")
        .ok_or("未找到成就合辑")?;
    assert_ne!(data.achievement_group_members(group).len(), 0);
    Ok(())
}

#[test]
fn talent_multipliers_cover_levels_one_to_fifteen() -> Result<(), String> {
    let data = bundled_data()?;
    let hutao = character(&data, "HuTao")?;
    let depot = depot(hutao)?;
    let level_one = data.talent_rows(depot, Talent::NormalAttack.combat(), 1)?;
    assert_eq!(level_one[0].label, "一段伤害");
    assert_eq!(level_one[0].value, "46.9%");
    let level_ten = data.talent_rows(depot, Talent::NormalAttack.combat(), 10)?;
    assert_eq!(level_ten[0].value, "83.6%");
    let level_fifteen = data.talent_rows(depot, Talent::NormalAttack.combat(), 15)?;
    assert_eq!(level_fifteen[0].value, "107.6%");
    for talent in [
        Talent::NormalAttack,
        Talent::ElementalSkill,
        Talent::ElementalBurst,
    ] {
        for level in 1..=15_u8 {
            let rows = data.talent_rows(depot, talent.combat(), level)?;
            assert!(!rows.is_empty(), "{} {level} 级缺少倍率", talent.label());
        }
    }
    for level in [0, 16] {
        assert!(
            data.talent_rows(depot, Talent::NormalAttack.combat(), level)
                .is_err()
        );
    }
    Ok(())
}

#[test]
fn cache_ttl_controls_refresh_eligibility() -> Result<(), String> {
    let dir = TempDir::new("ttl")?;
    let document = bundled_document()?;
    write_cache(&dir.cache_path(), 1_000, &document)?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    assert_eq!(encyclopedia.status().source, Source::Cache);
    assert!(!encyclopedia.needs_refresh_at(1_000 + CACHE_TTL_SECS - 1));
    assert!(encyclopedia.needs_refresh_at(1_000 + CACHE_TTL_SECS));
    assert!(encyclopedia.needs_refresh_at(999));
    Ok(())
}

#[test]
fn data_url_points_at_the_versioned_release_asset() {
    assert_eq!(
        DATA_URL,
        "https://github.com/IannTao/genshin-go/releases/download/genshin-db/encyclopedia-v3.json"
    );
    assert!(DATA_URL.ends_with("/genshin-db/encyclopedia-v3.json"));
}

#[test]
fn override_path_must_be_absolute() -> Result<(), String> {
    assert!(local_path(None)?.is_none());
    let error = local_path(Some("relative.json".into()))
        .err()
        .ok_or("相对覆盖路径应被拒绝")?;
    assert!(error.contains("绝对路径"));
    let absolute =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../assets/encyclopedia-v3.json");
    let resolved =
        local_path(Some(absolute.clone().into_os_string()))?.ok_or("绝对覆盖路径应被接受")?;
    assert_eq!(resolved, absolute);
    Ok(())
}

#[test]
fn first_run_without_cache_uses_bundled_pack() -> Result<(), String> {
    let dir = TempDir::new("first-run")?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    assert_eq!(encyclopedia.status().source, Source::Bundled);
    assert!(encyclopedia.needs_refresh_at(1_000));
    assert!(encyclopedia.status().warning.is_none());
    Ok(())
}

#[tokio::test]
async fn successful_refresh_swaps_snapshot_and_rewrites_cache() -> Result<(), String> {
    let dir = TempDir::new("refresh")?;
    let document = bundled_document()?;
    write_cache(&dir.cache_path(), 1_000, &document)?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    let next = modified(|object| {
        object.insert("gameVersion".into(), Value::String("9.9-test".into()));
    })?;
    let now = 1_000 + CACHE_TTL_SECS;

    let transport = MemoryTransport::body(next);
    let outcome = encyclopedia.refresh_with_transport(now, &transport).await;
    assert_eq!(outcome, RefreshOutcome::Updated);
    assert_eq!(encyclopedia.status().source, Source::Downloaded);
    assert_eq!(encyclopedia.status().game_version, "9.9-test");
    assert_eq!(encyclopedia.status().fetched_at, Some(now));
    assert_eq!(encyclopedia.status().checked_at, Some(now));
    assert_eq!(encyclopedia.revision(), 1);
    assert_eq!(encyclopedia.data()?.game_version(), "9.9-test");
    assert!(!encyclopedia.needs_refresh_at(now));

    let cached = crate::encyclopedia::read_cache(&dir.cache_path())?.ok_or("更新后未写入缓存")?;
    assert_eq!(cached.0, now);
    assert_eq!(cached.1.game_version(), "9.9-test");
    Ok(())
}

#[tokio::test]
async fn reset_cache_returns_to_bundled_and_keeps_unrelated_files() -> Result<(), String> {
    let dir = TempDir::new("reset")?;
    let document = bundled_document()?;
    write_cache(&dir.cache_path(), 1_000, &document)?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    assert_eq!(encyclopedia.data()?.game_version(), bundled_game_version()?);

    let settings = dir.root.join("settings.json");
    let database = dir.root.join("launcher.sqlite3");
    let image = dir.root.join("image-cache").join("avatar.png");
    fs::write(&settings, br#"{"version":1,"appearance":{"theme":"dark"}}"#)
        .map_err(|error| error.to_string())?;
    fs::write(&database, b"sqlite-bytes").map_err(|error| error.to_string())?;
    fs::create_dir_all(dir.root.join("image-cache")).map_err(|error| error.to_string())?;
    fs::write(&image, b"png-bytes").map_err(|error| error.to_string())?;

    encyclopedia.reset_cache()?;

    assert_eq!(encyclopedia.status().source, Source::Bundled);
    assert_eq!(encyclopedia.status().fetched_at, None);
    assert_eq!(encyclopedia.status().checked_at, None);
    assert_eq!(encyclopedia.status().warning, None);
    assert_eq!(encyclopedia.revision(), 1);
    assert!(encyclopedia.needs_refresh_at(1_000));
    assert!(!dir.cache_path().exists());
    assert_eq!(
        fs::read(&settings).map_err(|error| error.to_string())?,
        br#"{"version":1,"appearance":{"theme":"dark"}}"#
    );
    assert_eq!(
        fs::read(&database).map_err(|error| error.to_string())?,
        b"sqlite-bytes"
    );
    assert_eq!(
        fs::read(&image).map_err(|error| error.to_string())?,
        b"png-bytes"
    );

    let next = modified(|object| {
        object.insert("gameVersion".into(), Value::String("9.9-test".into()));
    })?;
    let transport = MemoryTransport::body(next);
    let outcome = encyclopedia.refresh_with_transport(1_000, &transport).await;
    assert_eq!(outcome, RefreshOutcome::Updated);
    assert_eq!(encyclopedia.status().source, Source::Downloaded);
    assert!(dir.cache_path().exists());
    Ok(())
}

#[test]
fn failed_cache_removal_restores_the_original_pack() -> Result<(), String> {
    let dir = TempDir::new("reset-failure")?;
    let document = bundled_document()?;
    write_cache(&dir.cache_path(), 1_000, &document)?;
    let before = fs::read(dir.cache_path()).map_err(|error| error.to_string())?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    let status = encyclopedia.status();

    let result = encyclopedia.reset_cache_with(
        |from, to| fs::rename(from, to),
        |_path| Err(std::io::Error::other("模拟删除失败")),
    );

    let error = result.err().ok_or("删除失败时重置应返回错误")?;
    assert!(error.contains("模拟删除失败"), "错误信息：{error}");
    assert_eq!(
        fs::read(dir.cache_path()).map_err(|error| error.to_string())?,
        before
    );
    assert_eq!(encyclopedia.status(), status);
    assert!(
        !fs::read_dir(&dir.root)
            .map_err(|error| error.to_string())?
            .filter_map(Result::ok)
            .any(|entry| entry
                .file_name()
                .to_string_lossy()
                .starts_with(".encyclopedia-v3.json.reset-")),
        "回滚后不应残留重置临时文件"
    );
    Ok(())
}

#[tokio::test]
async fn failed_refresh_preserves_snapshot_and_cache_bytes() -> Result<(), String> {
    let dir = TempDir::new("failed-refresh")?;
    let document = bundled_document()?;
    write_cache(&dir.cache_path(), 1_000, &document)?;
    let before = fs::read(dir.cache_path()).map_err(|error| error.to_string())?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    let baseline = encyclopedia.data()?;
    let now = 1_000 + CACHE_TTL_SECS;

    let mut tampered = modified(|object| {
        object.insert("gameVersion".into(), Value::String("9.9-test".into()));
    })?;
    let last = tampered.len() - 3;
    tampered[last] ^= 1;
    let below_minimum = modified(|object| {
        object.insert("characters".into(), Value::Array(Vec::new()));
    })?;
    let bad_format = modified(|object| {
        object.insert("format".into(), Value::String("other".into()));
    })?;
    let missing_growth = modified(|object| {
        object.remove("growthTable");
    })?;

    let failures: [(&str, Vec<u8>); 4] = [
        ("损坏", tampered),
        ("不完整", below_minimum),
        ("损坏", bad_format),
        ("养成资料", missing_growth),
    ];
    for (expected, payload) in failures {
        let transport = MemoryTransport::body(payload);
        let outcome = encyclopedia.refresh_with_transport(now, &transport).await;
        let RefreshOutcome::Failed(message) = outcome else {
            panic!("失败刷新应返回 Failed");
        };
        assert!(message.contains(expected), "告警缺少 {expected}：{message}");
        assert_eq!(encyclopedia.status().source, Source::Cache);
        assert_eq!(encyclopedia.data()?.game_version(), baseline.game_version());
        assert_eq!(encyclopedia.revision(), 0);
        let after = fs::read(dir.cache_path()).map_err(|error| error.to_string())?;
        assert_eq!(after, before, "失败刷新改写了缓存字节");
    }

    let transport = MemoryTransport::timeout();
    let timeout = encyclopedia.refresh_with_transport(now, &transport).await;
    let RefreshOutcome::Failed(message) = timeout else {
        panic!("超时应返回 Failed");
    };
    assert!(message.contains("超时"));
    assert_eq!(encyclopedia.revision(), 0);
    assert_eq!(
        fs::read(dir.cache_path()).map_err(|error| error.to_string())?,
        before
    );
    Ok(())
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "one loopback test walks the success, bad-pack and timeout paths in sequence"
)]
async fn loopback_update_atomically_switches_or_keeps_the_previous_pack() -> Result<(), String> {
    use std::time::Duration;
    use tokio::{
        io::{AsyncReadExt as _, AsyncWriteExt as _},
        net::TcpListener,
    };

    struct Loopback {
        url: String,
        task: tokio::task::JoinHandle<()>,
    }

    impl Loopback {
        async fn serve(body: Option<Vec<u8>>, delay: Duration) -> Result<Self, String> {
            let listener = TcpListener::bind(("127.0.0.1", 0))
                .await
                .map_err(|error| format!("绑定本地更新夹具失败：{error}"))?;
            let address = listener
                .local_addr()
                .map_err(|error| format!("读取本地更新夹具地址失败：{error}"))?;
            let task = tokio::spawn(async move {
                while let Ok((mut socket, _)) = listener.accept().await {
                    let body = body.clone();
                    tokio::spawn(async move {
                        let mut request = [0_u8; 1024];
                        let _ = socket.read(&mut request).await;
                        tokio::time::sleep(delay).await;
                        let Some(body) = body else {
                            return;
                        };
                        let head = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = socket.write_all(head.as_bytes()).await;
                        let _ = socket.write_all(&body).await;
                        let _ = socket.flush().await;
                    });
                }
            });
            Ok(Self {
                url: format!("http://{address}/encyclopedia-v3.json"),
                task,
            })
        }

        fn url(&self) -> String {
            self.url.clone()
        }
    }

    impl Drop for Loopback {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    // Success: the loopback pack replaces both the snapshot and the cache.
    let success = TempDir::new("loopback-success")?;
    let document = bundled_document()?;
    write_cache(&success.cache_path(), 1_000, &document)?;
    let next = modified(|object| {
        object.insert("gameVersion".into(), Value::String("9.9-loopback".into()));
    })?;
    let server = Loopback::serve(Some(next), Duration::ZERO).await?;
    let encyclopedia = Encyclopedia::open_with_url(success.cache_path(), Ok(None), server.url())?;
    let now = 1_000 + CACHE_TTL_SECS;
    assert_eq!(
        encyclopedia
            .refresh_with_transport(now, &http_transport(Duration::from_secs(5)))
            .await,
        RefreshOutcome::Updated
    );
    let status = encyclopedia.status();
    assert_eq!(status.source, Source::Downloaded);
    assert_eq!(status.game_version, "9.9-loopback");
    assert_eq!(status.fetched_at, Some(now));
    assert_eq!(status.checked_at, Some(now));
    assert!(status.warning.is_none());
    assert_eq!(encyclopedia.revision(), 1);
    assert_eq!(encyclopedia.data()?.game_version(), "9.9-loopback");
    let cached = read_cache(&success.cache_path())?.ok_or("更新后未写入缓存")?;
    assert_eq!(cached.0, now);
    assert_eq!(cached.1.game_version(), "9.9-loopback");

    // Bad pack: validation rejects it and neither the bytes nor the snapshot move.
    let bad = TempDir::new("loopback-bad-pack")?;
    write_cache(&bad.cache_path(), 1_000, &document)?;
    let before = fs::read(bad.cache_path()).map_err(|error| error.to_string())?;
    let server = Loopback::serve(Some(br#"{"format":"broken"}"#.to_vec()), Duration::ZERO).await?;
    let encyclopedia = Encyclopedia::open_with_url(bad.cache_path(), Ok(None), server.url())?;
    let outcome = encyclopedia
        .refresh_with_transport(now, &http_transport(Duration::from_secs(5)))
        .await;
    let RefreshOutcome::Failed(detail) = outcome else {
        panic!("坏包应返回 Failed");
    };
    assert!(detail.contains("无法读取"), "错误详情：{detail}");
    let baseline_version = bundled_game_version()?;
    let status = encyclopedia.status();
    assert_eq!(status.source, Source::Cache);
    assert_eq!(status.game_version, baseline_version);
    assert_eq!(encyclopedia.revision(), 0);
    let warning = status.warning.ok_or("坏包后缺少状态提示")?;
    assert!(warning.contains("新资料包暂时不可用"), "提示：{warning}");
    assert!(warning.contains("本地缓存"), "提示：{warning}");
    assert!(warning.contains(&baseline_version), "提示：{warning}");
    assert_eq!(
        fs::read(bad.cache_path()).map_err(|error| error.to_string())?,
        before,
        "坏包刷新改写了旧缓存"
    );

    // Timeout: the server stays silent, so the short client timeout keeps the
    // previous cache and reports a calm retry message.
    let timeout = TempDir::new("loopback-timeout")?;
    write_cache(&timeout.cache_path(), 1_000, &document)?;
    let before = fs::read(timeout.cache_path()).map_err(|error| error.to_string())?;
    let server = Loopback::serve(None, Duration::from_secs(5)).await?;
    let encyclopedia = Encyclopedia::open_with_url(timeout.cache_path(), Ok(None), server.url())?;
    let outcome = encyclopedia
        .refresh_with_transport(now, &http_transport(Duration::from_millis(250)))
        .await;
    let RefreshOutcome::Failed(detail) = outcome else {
        panic!("超时应返回 Failed");
    };
    assert!(detail.contains("超时"), "错误详情：{detail}");
    let status = encyclopedia.status();
    assert_eq!(status.source, Source::Cache);
    assert_eq!(status.game_version, baseline_version);
    assert_eq!(encyclopedia.revision(), 0);
    let warning = status.warning.ok_or("超时后缺少状态提示")?;
    assert!(warning.contains("检查更新超时"), "提示：{warning}");
    assert!(warning.contains("本地缓存"), "提示：{warning}");
    assert_eq!(
        fs::read(timeout.cache_path()).map_err(|error| error.to_string())?,
        before,
        "超时刷新改写了旧缓存"
    );
    Ok(())
}

#[tokio::test]
async fn cache_write_failure_rejects_the_new_pack() -> Result<(), String> {
    let dir = TempDir::new("cache-write-failure")?;
    let document = bundled_document()?;
    write_cache(&dir.cache_path(), 1_000, &document)?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    let baseline = encyclopedia.data()?;
    let next = modified(|object| {
        object.insert("gameVersion".into(), Value::String("9.9-test".into()));
    })?;
    let now = 1_000 + CACHE_TTL_SECS;

    // A directory at the cache path cannot be replaced by an atomic file move.
    fs::remove_file(dir.cache_path()).map_err(|error| error.to_string())?;
    fs::create_dir(dir.cache_path()).map_err(|error| error.to_string())?;
    let transport = MemoryTransport::body(next);
    let outcome = encyclopedia.refresh_with_transport(now, &transport).await;
    let RefreshOutcome::Failed(message) = outcome else {
        panic!("缓存写入失败时应拒绝新资料包");
    };
    assert!(message.contains("无法写入目标文件"), "错误详情：{message}");
    assert_eq!(encyclopedia.status().source, Source::Cache);
    assert_eq!(encyclopedia.status().fetched_at, Some(1_000));
    assert_eq!(encyclopedia.revision(), 0);
    assert_eq!(encyclopedia.data()?.game_version(), baseline.game_version());
    assert!(dir.cache_path().is_dir());
    Ok(())
}

#[tokio::test]
async fn local_override_never_downloads() -> Result<(), String> {
    let dir = TempDir::new("override")?;
    fs::write(dir.fixture_path(), super::bundled_bytes()?).map_err(|error| error.to_string())?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(Some(dir.fixture_path())))?;
    assert_eq!(encyclopedia.status().source, Source::Local);
    assert!(!encyclopedia.needs_refresh_at(1_000));
    let transport = MemoryTransport::connect_failure();
    let outcome = encyclopedia.refresh_with_transport(1_000, &transport).await;
    assert_eq!(outcome, RefreshOutcome::LocalOverride);
    assert_eq!(transport.calls(), 0);
    Ok(())
}

#[test]
fn relative_override_falls_back_without_network() -> Result<(), String> {
    let dir = TempDir::new("relative-override")?;
    let error = local_path(Some("relative.json".into()))
        .err()
        .ok_or("相对覆盖路径应被拒绝")?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Err(error))?;
    assert_eq!(encyclopedia.status().source, Source::Bundled);
    assert!(!encyclopedia.needs_refresh_at(1_000));
    let warning = encyclopedia.status().warning.ok_or("缺少覆盖告警")?;
    assert!(warning.contains("绝对路径"));
    assert!(warning.contains("内置资料包"));
    Ok(())
}

#[test]
fn open_defers_parsing_until_the_first_page_asks() -> Result<(), String> {
    let dir = TempDir::new("lazy-open")?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    assert_eq!(encyclopedia.status().source, Source::Bundled);
    assert_eq!(encyclopedia.status().game_version, bundled_game_version()?);
    let data = encyclopedia.data()?;
    assert_eq!(data.game_version(), encyclopedia.status().game_version);
    // A second ask hands out the same parsed snapshot instead of parsing again.
    assert!(Arc::ptr_eq(&data, &encyclopedia.data()?));
    Ok(())
}

#[test]
fn corrupt_cached_document_falls_back_when_the_pack_is_first_used() -> Result<(), String> {
    let dir = TempDir::new("corrupt-document")?;
    write_cache(
        &dir.cache_path(),
        1_000,
        r#"{"format":"broken","version":3,"gameVersion":"9.9-cache"}"#,
    )?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    assert_eq!(encyclopedia.status().source, Source::Cache);
    assert_eq!(encyclopedia.status().game_version, "9.9-cache");
    assert_eq!(
        encyclopedia.data()?.game_version(),
        bundled_data()?.game_version()
    );
    assert_eq!(encyclopedia.status().source, Source::Bundled);
    let warning = encyclopedia.status().warning.ok_or("缺少缓存告警")?;
    assert!(warning.contains("本地游戏资料包缓存不可用"));
    Ok(())
}

#[test]
fn corrupt_cache_falls_back_to_bundled_with_warning() -> Result<(), String> {
    let dir = TempDir::new("corrupt-cache")?;
    fs::write(dir.cache_path(), b"not json").map_err(|error| error.to_string())?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    assert_eq!(encyclopedia.status().source, Source::Bundled);
    let warning = encyclopedia.status().warning.ok_or("缺少缓存告警")?;
    assert!(warning.contains("本地游戏资料包缓存不可用"));
    assert!(warning.contains("内置资料包"));
    Ok(())
}

#[test]
fn invalid_override_falls_back_to_bundled_without_network() -> Result<(), String> {
    let dir = TempDir::new("bad-override")?;
    fs::write(dir.fixture_path(), b"not a pack").map_err(|error| error.to_string())?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(Some(dir.fixture_path())))?;
    assert_eq!(encyclopedia.status().source, Source::Bundled);
    assert!(!encyclopedia.needs_refresh_at(1_000));
    let warning = encyclopedia.status().warning.ok_or("缺少覆盖告警")?;
    assert!(warning.contains("自定义游戏资料包不可用"));
    Ok(())
}

fn strip_ability_icon_fields(value: &mut Value) {
    let Some(object) = value.as_object_mut() else {
        return;
    };
    object.remove("gachaIconName");
    for key in ["normalAttack", "elementalSkill", "elementalBurst"] {
        if let Some(skill) = object.get_mut(key).and_then(Value::as_object_mut) {
            skill.remove("iconName");
        }
    }
    for list_key in ["passives", "constellations"] {
        if let Some(list) = object.get_mut(list_key).and_then(Value::as_array_mut) {
            for entry in list {
                if let Some(entry) = entry.as_object_mut() {
                    entry.remove("iconName");
                }
            }
        }
    }
    if let Some(depot) = object
        .get_mut("skillDepots")
        .and_then(Value::as_object_mut)
        .and_then(|depots| depots.get_mut("depot"))
    {
        strip_ability_icon_fields(depot);
        if let Some(depots) = depot.get_mut("skillDepots").and_then(Value::as_array_mut) {
            for entry in depots {
                if let Some(skills) = entry.get_mut("skills") {
                    strip_ability_icon_fields(skills);
                }
            }
        }
    }
}

fn capability_less_document() -> Result<String, String> {
    let mut value = bundled_value()?;
    let characters = value
        .get_mut("characters")
        .and_then(Value::as_array_mut)
        .ok_or("内置资料包缺少 characters")?;
    for character in characters {
        strip_ability_icon_fields(character);
    }
    String::from_utf8(resign(&value)?).map_err(|error| error.to_string())
}

fn commission_less_document() -> Result<String, String> {
    let mut value = bundled_value()?;
    let achievements = value
        .get_mut("achievements")
        .and_then(Value::as_array_mut)
        .ok_or("内置资料包缺少 achievements")?;
    let mut removed = 0_usize;
    for achievement in achievements {
        if let Some(object) = achievement.as_object_mut()
            && object.remove("commission").is_some()
        {
            removed += 1;
        }
    }
    if removed == 0 {
        return Err("内置资料包没有可移除的 commission 字段".to_owned());
    }
    String::from_utf8(resign(&value)?).map_err(|error| error.to_string())
}

fn no_commission_flags_document() -> Result<String, String> {
    let mut value = bundled_value()?;
    let achievements = value
        .get_mut("achievements")
        .and_then(Value::as_array_mut)
        .ok_or("内置资料包缺少 achievements")?;
    let mut flipped = 0_usize;
    for achievement in achievements {
        if let Some(object) = achievement.as_object_mut() {
            if object.get("commission") == Some(&Value::Bool(true)) {
                flipped += 1;
            }
            object.insert("commission".into(), Value::Bool(false));
        }
    }
    if flipped != 81 {
        return Err(format!("内置资料包应有 81 条委托成就，实际 {flipped}"));
    }
    String::from_utf8(resign(&value)?).map_err(|error| error.to_string())
}

#[test]
fn old_cache_without_commission_field_falls_back_to_bundled_and_is_discarded() -> Result<(), String>
{
    let dir = TempDir::new("commission-cache")?;
    let document = commission_less_document()?;
    let Err(error) =
        genshin_data::container::GamePack::<genshin_data::entities::EntityCatalog>::from_bytes(
            document.as_bytes(),
        )
    else {
        return Err("缺 commission 字段的旧包不应通过类型解析".into());
    };
    assert!(
        matches!(
            error,
            genshin_data::error::DataError::MissingField { ref field } if field == "commission"
        ),
        "{error}"
    );
    write_cache(&dir.cache_path(), 1_000, &document)?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;

    let data = encyclopedia.data()?;
    assert_eq!(data.game_version(), bundled_game_version()?);
    let status = encyclopedia.status();
    assert_eq!(status.source, Source::Bundled);
    assert_eq!(status.fetched_at, None);
    let warning = status.warning.ok_or("缺少旧缓存回退告警")?;
    assert!(warning.contains("缓存不可用"), "{warning}");
    assert!(warning.contains("内置资料包"), "{warning}");
    assert!(encyclopedia.needs_refresh_at(1_000));
    assert!(
        !dir.cache_path().exists(),
        "缺 commission 字段的旧缓存应被丢弃"
    );

    let commission_count = data
        .catalog()
        .achievements
        .iter()
        .filter(|achievement| achievement.commission)
        .count();
    assert_eq!(commission_count, 81);
    Ok(())
}

#[test]
fn cache_without_any_commission_flags_falls_back_to_bundled_and_is_discarded() -> Result<(), String>
{
    let dir = TempDir::new("commission-capability-cache")?;
    let document = no_commission_flags_document()?;
    write_cache(&dir.cache_path(), 1_000, &document)?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;

    let data = encyclopedia.data()?;
    assert_eq!(data.game_version(), bundled_game_version()?);
    let status = encyclopedia.status();
    assert_eq!(status.source, Source::Bundled);
    assert_eq!(status.fetched_at, None);
    let warning = status.warning.ok_or("缺少能力回退告警")?;
    assert!(warning.contains("成就委托字段"), "{warning}");
    assert!(encyclopedia.needs_refresh_at(1_000));
    assert!(!dir.cache_path().exists(), "无委托能力的缓存应被丢弃");
    Ok(())
}

#[test]
fn old_override_without_commission_field_falls_back_to_bundled_without_network()
-> Result<(), String> {
    let dir = TempDir::new("commission-override")?;
    fs::write(dir.fixture_path(), commission_less_document()?)
        .map_err(|error| error.to_string())?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(Some(dir.fixture_path())))?;
    assert_eq!(encyclopedia.data()?.game_version(), bundled_game_version()?);
    let status = encyclopedia.status();
    assert_eq!(status.source, Source::Bundled);
    assert!(!encyclopedia.needs_refresh_at(1_000));
    let warning = status.warning.ok_or("缺少覆盖告警")?;
    assert!(warning.contains("自定义游戏资料包不可用"), "{warning}");
    assert!(warning.contains("内置资料包"), "{warning}");
    Ok(())
}

#[tokio::test]
async fn old_cache_missing_commission_field_is_not_adopted_on_refresh() -> Result<(), String> {
    let dir = TempDir::new("commission-download")?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    let old = commission_less_document()?.into_bytes();
    let transport = MemoryTransport::body(old);
    let outcome = encyclopedia.refresh_with_transport(1_000, &transport).await;
    let RefreshOutcome::Failed(message) = outcome else {
        panic!("缺 commission 字段的下载资料包应被拒绝");
    };
    assert!(message.contains("资料包"), "{message}");
    assert_eq!(encyclopedia.status().source, Source::Bundled);
    assert!(!dir.cache_path().exists());
    Ok(())
}

#[test]
fn old_cache_without_ability_icons_falls_back_to_bundled_and_is_discarded() -> Result<(), String> {
    let dir = TempDir::new("capability-cache")?;
    let document = capability_less_document()?;
    write_cache(&dir.cache_path(), 1_000, &document)?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;

    let data = encyclopedia.data()?;
    assert_eq!(data.game_version(), bundled_game_version()?);
    let status = encyclopedia.status();
    assert_eq!(status.source, Source::Bundled);
    assert_eq!(status.fetched_at, None);
    let warning = status.warning.ok_or("缺少旧缓存回退告警")?;
    assert!(warning.contains("缓存不可用"), "{warning}");
    assert!(encyclopedia.needs_refresh_at(1_000));
    assert!(!dir.cache_path().exists(), "旧能力缓存应被丢弃");
    Ok(())
}

#[tokio::test]
async fn old_cache_missing_ability_icons_is_not_adopted_on_refresh() -> Result<(), String> {
    let dir = TempDir::new("capability-download")?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    let old = capability_less_document()?.into_bytes();
    let transport = MemoryTransport::body(old);
    let outcome = encyclopedia.refresh_with_transport(1_000, &transport).await;
    let RefreshOutcome::Failed(message) = outcome else {
        panic!("缺能力字段的下载资料包应被拒绝");
    };
    assert!(message.contains("能力图标字段"), "{message}");
    assert_eq!(encyclopedia.status().source, Source::Bundled);
    assert!(!dir.cache_path().exists());
    Ok(())
}

#[test]
fn cache_older_than_bundled_generated_at_falls_back_and_is_discarded() -> Result<(), String> {
    let dir = TempDir::new("stale-cache-age")?;
    let document = String::from_utf8(modified(|object| {
        object.insert(
            "generatedAt".into(),
            Value::String("2000-01-01T00:00:00Z".into()),
        );
    })?)
    .map_err(|error| error.to_string())?;
    write_cache(&dir.cache_path(), 1_000, &document)?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    let data = encyclopedia.data()?;
    assert_eq!(data.game_version(), bundled_game_version()?);
    assert_eq!(encyclopedia.status().source, Source::Bundled);
    assert_eq!(encyclopedia.status().fetched_at, None);
    assert!(encyclopedia.needs_refresh_at(1_000));
    assert!(!dir.cache_path().exists());
    Ok(())
}

#[tokio::test]
async fn download_older_than_bundled_generated_at_is_rejected() -> Result<(), String> {
    let dir = TempDir::new("stale-download-age")?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    let older = modified(|object| {
        object.insert(
            "generatedAt".into(),
            Value::String("2000-01-01T00:00:00Z".into()),
        );
    })?;
    let transport = MemoryTransport::body(older);
    let outcome = encyclopedia.refresh_with_transport(1_000, &transport).await;
    let RefreshOutcome::Failed(message) = outcome else {
        panic!("旧于内置资料包的下载应被拒绝");
    };
    assert!(message.contains("旧于内置资料包"), "{message}");
    assert_eq!(encyclopedia.status().source, Source::Bundled);
    assert!(!dir.cache_path().exists());
    Ok(())
}

#[test]
fn cache_with_newer_generated_at_is_still_used() -> Result<(), String> {
    let dir = TempDir::new("newer-cache-age")?;
    let document = String::from_utf8(modified(|object| {
        object.insert(
            "generatedAt".into(),
            Value::String("2030-01-01T00:00:00Z".into()),
        );
    })?)
    .map_err(|error| error.to_string())?;
    write_cache(&dir.cache_path(), 1_000, &document)?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    let data = encyclopedia.data()?;
    assert_eq!(encyclopedia.status().source, Source::Cache);
    assert_eq!(data.generated_at(), "2030-01-01T00:00:00Z");
    assert!(dir.cache_path().exists());
    Ok(())
}

/// Opt-in real-network check that the release behind `DATA_URL` exists and
/// still passes the production validation. Run it after publishing a pack:
/// `cargo test --locked --lib published_release_asset -- --ignored`.
#[tokio::test]
#[ignore = "需要访问 GitHub 发布资产：cargo test -- --ignored"]
async fn published_release_asset_refreshes_from_the_network() -> Result<(), String> {
    let dir = TempDir::new("published-release")?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    assert_eq!(encyclopedia.status().source, Source::Bundled);

    let outcome = encyclopedia.refresh().await;
    assert_eq!(outcome, RefreshOutcome::Updated);
    let status = encyclopedia.status();
    assert_eq!(status.source, Source::Downloaded);
    assert_eq!(status.source.label(), "在线更新");
    assert!(status.warning.is_none());
    assert_ne!(status.game_version, "");
    assert_eq!(status.game_version, encyclopedia.data()?.game_version());
    assert_eq!(status.fetched_at, status.checked_at);
    assert!(status.fetched_at.is_some());
    assert!(dir.cache_path().is_file(), "更新后应写入本地缓存");
    Ok(())
}
