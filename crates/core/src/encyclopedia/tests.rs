use super::*;

use serde_json::{Map, Value, json};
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
        self.root.join("encyclopedia.json")
    }

    fn fixture_path(&self) -> PathBuf {
        self.root.join("fixture-encyclopedia.json")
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
    let checksum = sha256_hex(&payload);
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

fn approx(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 0.01,
        "期望 {expected}，实际 {actual}"
    );
}

#[test]
fn bundled_blob_decodes_to_the_asset_file() -> Result<(), String> {
    let asset = include_bytes!("../../../../assets/encyclopedia.json");
    assert_eq!(super::bundled_bytes()?.as_slice(), asset.as_slice());
    Ok(())
}

#[test]
fn bundled_pack_passes_production_validation() -> Result<(), String> {
    let data = bundled_data()?;
    assert_ne!(data.game_version(), "");
    assert_ne!(data.source_revision(), "");
    assert_ne!(data.generated_at(), "");
    for category in Category::ALL {
        assert!(
            data.entries(category).len() >= category.minimum(),
            "{} 条目少于最低要求",
            category.label()
        );
    }
    Ok(())
}

#[test]
fn bundled_pack_carries_growth_rules() -> Result<(), String> {
    let data = bundled_data()?;
    let growth = data.growth();
    assert_eq!(growth.character_experience.len(), 90);
    assert_eq!(growth.weapon_experience.len(), 5);
    assert!(
        growth
            .weapon_experience
            .iter()
            .all(|curve| matches!(curve.len(), 70 | 90))
    );
    assert_eq!(growth.characters.len(), 131);
    assert_eq!(growth.weapons.len(), 256);
    let traveler = growth
        .characters
        .iter()
        .find(|character| character.key == "traveler-704")
        .ok_or("缺少风元素旅行者养成规则")?;
    assert_eq!(traveler.name, "旅行者（风元素）");
    assert_eq!(traveler.ascension.len(), 6);
    assert_eq!(traveler.talents.len(), 9);
    assert_eq!(traveler.talents[0].first(), Some(&(202, 12_500)));
    let wonderland = growth
        .characters
        .iter()
        .find(|character| character.key == "10000117")
        .ok_or("缺少奇偶养成规则")?;
    assert!(wonderland.wonderland);
    let quest = growth
        .weapons
        .iter()
        .find(|weapon| weapon.key == "11521")
        .ok_or("缺少星锋剑养成规则")?;
    assert_eq!(quest.quest_levels, [1, 20, 40, 60, 80, 90]);
    assert_eq!(quest.ascension.len(), 6);
    assert_eq!(
        growth.materials.get(&100_055).map(String::as_str),
        Some("小灯草")
    );
    Ok(())
}

#[test]
fn search_stays_chinese_and_hides_internal_keys() -> Result<(), String> {
    let data = bundled_data()?;
    let hits = data.search("胡桃");
    assert!(
        hits.iter().any(|entry| data.name(*entry) == "胡桃"),
        "中文名称未命中"
    );
    assert!(
        data.search("血梅香")
            .iter()
            .any(|entry| data.name(*entry) == "胡桃"),
        "天赋效果文案未命中"
    );
    for query in ["HuTao", "hutao", "10000046"] {
        assert!(data.search(query).is_empty(), "搜索暴露了内部键：{query}");
    }
    Ok(())
}

#[test]
fn silent_lookup_resolves_known_keys_and_falls_back() -> Result<(), String> {
    let data = bundled_data()?;
    let character = data.by_good_key("HuTao").ok_or("未反查角色")?;
    assert_eq!(data.name(character), "胡桃");
    assert_eq!(data.entry(character).slug(), "hutao");
    let weapon = data.by_good_key("StaffOfHoma").ok_or("未反查武器")?;
    assert_eq!(data.name(weapon), "护摩之杖");
    let artifact = data
        .by_good_key("CrimsonWitchOfFlames")
        .ok_or("未反查圣遗物")?;
    assert_eq!(data.name(artifact), "炽烈的炎之魔女");
    let material = data.by_good_key("GuideToDiligence").ok_or("未反查材料")?;
    assert_eq!(data.name(material), "「勤劳」的指引");
    let achievement = data.achievement_by_id(81_669).ok_or("未反查成就")?;
    assert_eq!(data.name(achievement), "二十五只甘撒");

    assert!(data.by_good_key("UnknownKey123").is_none());
    assert!(data.by_internal_id(Category::Characters, -1).is_none());
    assert!(data.achievement_by_id(1).is_none());
    Ok(())
}

#[test]
fn character_growth_covers_levels_and_phases() -> Result<(), String> {
    let data = bundled_data()?;
    let level_one = data.character_stats("hutao", 1, 0)?;
    approx(level_one.hp, 1210.7164);
    approx(level_one.attack, 8.2859);
    approx(level_one.defense, 68.2062);
    approx(level_one.crit_rate, 0.05);
    approx(level_one.crit_damage, 0.5);
    let specialized = level_one.specialized.ok_or("缺少突破加成")?;
    approx(specialized.value, 0.0);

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
                data.character_stats("hutao", level, phase).is_ok(),
                expected,
                "{level} 级 / {phase} 阶可用性不符"
            );
        }
    }
    let level_max = data.character_stats("hutao", 90, 6)?;
    approx(level_max.hp, 15_552.306_620);
    approx(level_max.attack, 106.434_380);
    approx(level_max.defense, 876.151_982);
    let specialized = level_max.specialized.ok_or("缺少满级突破加成")?;
    assert_eq!(specialized.label, "暴击伤害");
    approx(specialized.value, 0.384);

    assert!(data.character_stats("unknown", 1, 0).is_err());
    Ok(())
}

#[test]
fn weapon_growth_and_refinement_cover_all_steps() -> Result<(), String> {
    let data = bundled_data()?;
    let level_one = data.weapon_stats("staffofhoma", 1, 0)?;
    approx(level_one.attack, 45.9364);
    let specialized = level_one.specialized.ok_or("缺少武器副属性")?;
    assert_eq!(specialized.label, "暴击伤害");
    assert!(specialized.percent);
    approx(specialized.value, 0.144);

    let level_max = data.weapon_stats("staffofhoma", 90, 6)?;
    approx(level_max.attack, 608.074_597);
    let specialized = level_max.specialized.ok_or("缺少满级武器副属性")?;
    approx(specialized.value, 0.661_536);

    let rank_one = data.weapon_refinement("staffofhoma", 1)?;
    assert!(rank_one.description.contains("生命值提升20%"));
    assert_eq!(rank_one.values, ["20%", "0.8%", "1%"]);
    let rank_five = data.weapon_refinement("staffofhoma", 5)?;
    assert!(rank_five.description.contains("生命值提升40%"));
    assert_eq!(rank_five.values, ["40%", "1.6%", "1.8%"]);
    for rank in 1..=5_u8 {
        let refinement = data.weapon_refinement("staffofhoma", rank)?;
        assert!(!refinement.description.is_empty(), "{rank} 阶缺少说明");
        assert!(!refinement.values.is_empty(), "{rank} 阶缺少数值");
    }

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
                data.weapon_stats("staffofhoma", level, phase).is_ok(),
                expected,
                "{level} 级 / {phase} 阶可用性不符"
            );
        }
    }
    for rank in [0, 6] {
        assert!(data.weapon_refinement("staffofhoma", rank).is_err());
    }
    assert!(data.weapon_refinement("unknown", 1).is_err());
    Ok(())
}

#[test]
fn enemy_resistances_cover_elements_in_player_order() -> Result<(), String> {
    let data = bundled_data()?;
    let resistances = data.enemy_resistances("pyroslime")?;
    assert_eq!(resistances.len(), 8);
    assert_eq!(resistances[0].label, "物理");
    assert!(
        resistances
            .iter()
            .any(|entry| entry.label == "火" && (entry.value - 0.1).abs() < 0.001)
    );
    assert!(data.enemy_resistances("unknown").is_err());
    Ok(())
}

#[test]
fn material_users_cross_link_characters_and_weapons() -> Result<(), String> {
    let data = bundled_data()?;
    let silk = data
        .by_slug(Category::Materials, "silkflower")
        .ok_or("未找到霓裳花")?;
    let silk_users = data.material_users(silk);
    assert!(
        silk_users
            .characters
            .iter()
            .any(|&entry| data.entry(entry).slug() == "hutao"),
        "霓裳花应关联胡桃"
    );
    assert_eq!(silk_users.weapons.len(), 0);

    let branch = data
        .by_slug(Category::Materials, "deadleylinebranch")
        .ok_or("未找到地脉的旧枝")?;
    let branch_users = data.material_users(branch);
    assert_ne!(branch_users.weapons.len(), 0);

    let guide = data
        .by_slug(Category::Materials, "guidetodiligence")
        .ok_or("未找到「勤劳」的指引")?;
    assert!(
        data.material_users(guide)
            .characters
            .iter()
            .any(|&entry| data.entry(entry).slug() == "hutao"),
        "天赋材料应关联胡桃"
    );
    assert_eq!(
        data.find_name(Category::Materials, "地脉的旧枝")
            .map(|entry| data.entry(entry).slug()),
        Some("deadleylinebranch")
    );
    Ok(())
}

#[test]
fn growth_caps_expose_every_ascension_phase() -> Result<(), String> {
    let data = bundled_data()?;
    assert_eq!(
        data.character_level_caps("hutao")?,
        [20_u8, 40, 50, 60, 70, 80, 90]
    );
    assert_eq!(
        data.weapon_level_caps("staffofhoma")?,
        [20_u8, 40, 50, 60, 70, 80, 90]
    );
    assert!(data.character_level_caps("unknown").is_err());
    assert!(data.weapon_level_caps("unknown").is_err());
    Ok(())
}

#[test]
fn linked_lookups_cross_reference_details() -> Result<(), String> {
    let data = bundled_data()?;
    assert_eq!(
        data.find_linked(Some(100_029), "霓裳花")
            .map(|entry| data.entry(entry).slug()),
        Some("silkflower")
    );
    let artifact = data
        .by_slug(Category::Artifacts, "crimsonwitchofflames")
        .ok_or("未找到炽烈的炎之魔女")?;
    assert!(
        data.artifact_domains(artifact)
            .iter()
            .any(|&entry| data.entry(entry).slug() == "domainofblessingroaringfirei")
    );
    let group = data
        .by_slug(Category::AchievementGroups, "arealmbeyondseriesi")
        .ok_or("未找到成就合辑")?;
    assert_ne!(data.achievement_group_members(group).len(), 0);
    Ok(())
}

#[test]
fn talent_multipliers_cover_levels_one_to_fifteen() -> Result<(), String> {
    let data = bundled_data()?;
    let level_one = data.talent_rows("hutao", Talent::NormalAttack, 1)?;
    assert_eq!(level_one[0].label, "一段伤害");
    assert_eq!(level_one[0].value, "46.9%");
    let level_ten = data.talent_rows("hutao", Talent::NormalAttack, 10)?;
    assert_eq!(level_ten[0].value, "83.6%");
    let level_fifteen = data.talent_rows("hutao", Talent::NormalAttack, 15)?;
    assert_eq!(level_fifteen[0].value, "107.6%");
    for talent in [
        Talent::NormalAttack,
        Talent::ElementalSkill,
        Talent::ElementalBurst,
    ] {
        for level in 1..=15_u8 {
            let rows = data.talent_rows("hutao", talent, level)?;
            assert!(!rows.is_empty(), "{} {level} 级缺少倍率", talent.label());
        }
    }
    for level in [0, 16] {
        assert!(
            data.talent_rows("hutao", Talent::NormalAttack, level)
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
fn data_url_points_at_the_published_release_asset() {
    assert_eq!(
        DATA_URL,
        "https://github.com/IannTao/genshin-go/releases/download/genshin-db/encyclopedia.json"
    );
    assert!(DATA_URL.ends_with("/genshin-db/encyclopedia.json"));
}

#[test]
fn override_path_must_be_absolute() -> Result<(), String> {
    assert!(local_path(None)?.is_none());
    let error = local_path(Some("relative.json".into()))
        .err()
        .ok_or("相对覆盖路径应被拒绝")?;
    assert!(error.contains("绝对路径"));
    let absolute =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../assets/encyclopedia.json");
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

    let outcome = encyclopedia
        .refresh_with(now, |_url| async move { Ok(next) })
        .await;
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
    assert_eq!(encyclopedia.data()?.game_version(), "7.2");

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
    let outcome = encyclopedia
        .refresh_with(1_000, |_url| async move { Ok(next) })
        .await;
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
                .starts_with(".encyclopedia.json.reset-")),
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
        if let Some(counts) = object.get_mut("counts").and_then(Value::as_object_mut) {
            counts.insert("characters".into(), json!(0));
        }
    })?;
    let count_mismatch = modified(|object| {
        if let Some(counts) = object.get_mut("counts").and_then(Value::as_object_mut) {
            counts.insert("characters".into(), json!(1));
        }
    })?;
    let bad_format = modified(|object| {
        object.insert("format".into(), Value::String("other".into()));
    })?;
    let bad_version = modified(|object| {
        object.insert("version".into(), json!(SCHEMA_VERSION + 1));
    })?;

    let failures: [(&str, Vec<u8>); 5] = [
        ("网络不可达", Vec::new()),
        ("校验和", tampered),
        ("少于最低", below_minimum),
        ("不符", count_mismatch),
        ("格式", bad_format),
    ];
    for (expected, payload) in failures {
        let outcome = if payload.is_empty() {
            encyclopedia
                .refresh_with(now, |_url| async move { Err("网络不可达".to_owned()) })
                .await
        } else {
            encyclopedia
                .refresh_with(now, |_url| async move { Ok(payload) })
                .await
        };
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

    let outcome = encyclopedia
        .refresh_with(now, |_url| async move { Ok(bad_version) })
        .await;
    assert!(matches!(outcome, RefreshOutcome::Failed(_)));
    Ok(())
}

#[tokio::test]
async fn cache_write_failure_rejects_the_new_pack() -> Result<(), String> {
    let dir = TempDir::new("cache-write-failure")?;
    let document = bundled_document()?;
    write_cache(&dir.cache_path(), 1_000, &document)?;
    let before = fs::read(dir.cache_path()).map_err(|error| error.to_string())?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(None))?;
    let baseline = encyclopedia.data()?;
    let next = modified(|object| {
        object.insert("gameVersion".into(), Value::String("9.9-test".into()));
    })?;
    let now = 1_000 + CACHE_TTL_SECS;

    let outcome = encyclopedia
        .refresh_with_writer(
            now,
            |_url| async move { Ok(next) },
            |_path, _now, _document| Err("磁盘已满".to_owned()),
        )
        .await;
    let RefreshOutcome::Failed(message) = outcome else {
        panic!("缓存写入失败时应拒绝新资料包");
    };
    assert!(message.contains("写入本地游戏资料包缓存失败"));
    assert!(message.contains("磁盘已满"));
    assert_eq!(encyclopedia.status().source, Source::Cache);
    assert_eq!(encyclopedia.status().fetched_at, Some(1_000));
    assert_eq!(encyclopedia.revision(), 0);
    assert_eq!(encyclopedia.data()?.game_version(), baseline.game_version());
    let after = fs::read(dir.cache_path()).map_err(|error| error.to_string())?;
    assert_eq!(after, before);
    Ok(())
}

#[tokio::test]
async fn local_override_never_downloads() -> Result<(), String> {
    let dir = TempDir::new("override")?;
    fs::write(dir.fixture_path(), super::bundled_bytes()?).map_err(|error| error.to_string())?;
    let encyclopedia = Encyclopedia::open_with(dir.cache_path(), Ok(Some(dir.fixture_path())))?;
    assert_eq!(encyclopedia.status().source, Source::Local);
    assert!(!encyclopedia.needs_refresh_at(1_000));
    let outcome = encyclopedia
        .refresh_with(1_000, |_url| async move {
            Err("覆盖模式不应联网".to_owned())
        })
        .await;
    assert_eq!(outcome, RefreshOutcome::LocalOverride);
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
    assert_eq!(encyclopedia.status().game_version, "7.2");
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
        r#"{"format":"broken","version":2,"gameVersion":"9.9-cache"}"#,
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
