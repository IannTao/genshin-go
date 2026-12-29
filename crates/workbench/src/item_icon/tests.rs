use super::*;
use crate::encyclopedia::{Category, Data, EntryRef, bundled_bytes};
use crate::wishes::archive::ItemKind;

fn data() -> Result<Data, String> {
    Data::parse(&bundled_bytes()?)
}

fn data_from(mut value: serde_json::Value) -> Result<Data, String> {
    use sha2::{Digest, Sha256};

    let object = value.as_object_mut().ok_or("pack must be an object")?;
    object.remove("checksum");
    let payload = serde_json::to_vec(&value).map_err(|error| error.to_string())?;
    let checksum = crate::hex::encode_lower(&Sha256::digest(&payload));
    let mut signed = payload;
    signed.pop();
    signed.extend_from_slice(format!(",\"checksum\":\"{checksum}\"}}").as_bytes());
    Data::parse(&signed)
}

#[test]
fn official_icon_url_maps_verified_categories_and_rejects_unsafe_or_unmapped() {
    assert_eq!(
        official_icon_url(Category::Characters, "UI_AvatarIcon_Ayaka").as_deref(),
        Some(
            "https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/UI_AvatarIcon_Ayaka.png"
        )
    );
    for (category, folder, icon_name) in [
        (Category::Weapons, "equip", "UI_EquipIcon_Sword_Blunt"),
        (Category::ArtifactSets, "equip", "UI_RelicIcon_10001_4"),
        (Category::Materials, "equip", "UI_ItemIcon_101"),
        (Category::Foods, "equip", "UI_ItemIcon_Recipe_1002"),
        (Category::Domains, "dungeon_icon", "UI_DungeonPic_Ice"),
        (
            Category::Enemies,
            "monster_icon",
            "UI_MonsterIcon_Slime_Grass_02",
        ),
        (
            Category::AchievementGroups,
            "achievement_icon",
            "UI_AchievementIcon_O001",
        ),
        (
            Category::Achievements,
            "achievement_icon",
            "UI_AchievementIcon_A001",
        ),
    ] {
        assert_eq!(
            official_icon_url(category, icon_name).as_deref(),
            Some(
                format!(
                    "https://upload-os-bbs.mihoyo.com/game_record/genshin/{folder}/{icon_name}.png"
                )
                .as_str()
            ),
            "{category:?}"
        );
    }
    for bad in [
        "",
        "   ",
        "../evil",
        "UI/Icon",
        "UI Icon",
        "UI-Icon",
        "UI_Icon.PNG",
        "UI_Icon?x=1",
    ] {
        assert!(
            official_icon_url(Category::Characters, bad).is_none(),
            "unsafe icon name should be rejected: {bad:?}"
        );
    }
    assert!(
        official_icon_url(Category::Crafts, "UI_ItemIcon_101").is_none(),
        "Crafts has no verified icon-name folder mapping"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one coverage test audits all new icon categories and portrait variants together"
)]
fn bundled_icons_cover_new_categories_and_portrait_variants() -> Result<(), String> {
    let data = data()?;
    let overrides = icon_overrides();
    let mut counts = [0_usize; 8];
    for &entry in data.entries(Category::Characters) {
        assert!(entry_icon_url(&data, entry).is_some(), "character icon");
        assert_eq!(
            character_side_icon_url(&data, entry).as_deref(),
            Some(
                format!(
                    "{ORIGIN}/character_side_icon/{}.png",
                    data.character(entry)
                        .ok_or("character entry")?
                        .side_icon
                        .side_icon_name
                )
                .as_str()
            )
        );
        counts[0] += 1;
        counts[1] += 1;
    }
    for &entry in data.entries(Category::Weapons) {
        assert!(entry_icon_url(&data, entry).is_some(), "weapon icon");
        assert_eq!(
            weapon_ascension_icon_url(&data, entry).as_deref(),
            Some(
                format!(
                    "{ORIGIN}/equip/{}.png",
                    data.weapon(entry)
                        .ok_or("weapon entry")?
                        .ascension_icon
                        .ascension_icon_name
                )
                .as_str()
            )
        );
        counts[2] += 1;
        counts[3] += 1;
    }
    for &entry in data.entries(Category::Domains) {
        let url = entry_icon_url(&data, entry)
            .ok_or_else(|| format!("domain {} has no icon URL", data.slug(entry)))?;
        assert!(
            url.starts_with(&format!("{ORIGIN}/dungeon_icon/")),
            "domain {} => {url}",
            data.slug(entry)
        );
        counts[4] += 1;
    }
    let mut enemies_total = 0_usize;
    let mut enemies_with_icon = 0_usize;
    for &entry in data.entries(Category::Enemies) {
        enemies_total += 1;
        let enemy = data.enemy(entry).ok_or("enemy entry")?;
        let url = entry_icon_url(&data, entry);
        if enemy.icon.icon_name.trim().is_empty() {
            assert!(url.is_none());
        } else {
            let url = url.ok_or_else(|| format!("enemy {} has no icon URL", data.slug(entry)))?;
            let expected = overrides
                .enemies
                .get(&enemy.id.get().to_string())
                .cloned()
                .unwrap_or_else(|| format!("{ORIGIN}/monster_icon/{}.png", enemy.icon.icon_name));
            assert_eq!(url, expected, "enemy {}", data.slug(entry));
            enemies_with_icon += 1;
        }
    }
    assert_eq!(enemies_total, 490);
    assert_eq!(enemies_with_icon, 479);
    counts[5] = enemies_with_icon;
    let mut foods_total = 0_usize;
    let mut foods_with_icon = 0_usize;
    for &entry in data.entries(Category::Foods) {
        foods_total += 1;
        let food = data.food(entry).ok_or("food entry")?;
        let url = entry_icon_url(&data, entry);
        if food.icon.icon_name.trim().is_empty() {
            assert!(url.is_none());
        } else {
            assert_eq!(
                url.as_deref(),
                Some(format!("{ORIGIN}/equip/{}.png", food.icon.icon_name).as_str()),
                "food {}",
                data.slug(entry)
            );
            foods_with_icon += 1;
        }
    }
    assert_eq!(foods_total, 413);
    assert_eq!(foods_with_icon, 290);
    counts[6] = foods_with_icon;
    for &entry in data.entries(Category::AchievementGroups) {
        let group = data
            .achievement_group(entry)
            .ok_or("achievement group entry")?;
        let key = group.id.get().to_string();
        let url = entry_icon_url(&data, entry)
            .ok_or_else(|| format!("achievement group {key} has no icon URL"))?;
        assert_eq!(url, overrides.achievement_groups[&key], "group {key}");
        counts[7] += 1;
    }
    assert_eq!(counts, [125, 125, 259, 259, 288, 479, 290, 75]);
    Ok(())
}

#[test]
fn bundled_achievement_groups_primogem_and_reward_namecards_resolve_official_icons()
-> Result<(), String> {
    let data = data()?;
    let overrides = icon_overrides();
    let mut groups = 0_usize;
    for &entry in data.entries(Category::AchievementGroups) {
        let group = data
            .achievement_group(entry)
            .ok_or("achievement group entry missing")?;
        let key = group.id.get().to_string();
        let expected = overrides
            .achievement_groups
            .get(&key)
            .ok_or_else(|| format!("missing achievement group override {key}"))?;
        let url = entry_icon_url(&data, entry)
            .ok_or_else(|| format!("achievement group {key} has no icon URL"))?;
        assert_eq!(&url, expected, "achievement group {key}");
        assert!(
            url.starts_with("https://"),
            "group {key} icon must be HTTPS"
        );
        groups += 1;
    }
    assert_eq!(
        groups, 75,
        "all 75 achievement groups must have official icons"
    );

    let primogem = data
        .by_internal_id(Category::Materials, 201)
        .ok_or("missing primogem material 201")?;
    let primogem_material = data.material(primogem).ok_or("primogem entry")?;
    assert_eq!(primogem_material.icon.icon_name, "UI_ItemIcon_201");
    assert_eq!(
        entry_icon_url(&data, primogem).as_deref(),
        Some(format!("{ORIGIN}/equip/UI_ItemIcon_201.png").as_str())
    );

    let mut namecards = 0_usize;
    let catalog = data.catalog();
    for group in &catalog.achievement_groups {
        let Some(reward) = &group.reward else {
            continue;
        };
        let entry = data
            .by_internal_id(Category::Materials, i64::from(reward.id.get()))
            .ok_or_else(|| format!("missing reward material {}", reward.id.get()))?;
        let material = data.material(entry).ok_or("reward material entry")?;
        let url = entry_icon_url(&data, entry)
            .ok_or_else(|| format!("reward material {} has no icon URL", reward.id.get()))?;
        assert!(
            url.starts_with("https://"),
            "reward material {} must resolve official icon",
            reward.id.get()
        );
        assert!(
            material.icon.icon_name.starts_with("UI_NameCardIcon_"),
            "reward material {} is unexpected icon {}",
            reward.id.get(),
            material.icon.icon_name
        );
        assert_eq!(reward.name.as_str(), material.name.as_str());
        namecards += 1;
    }
    assert_eq!(
        namecards, 73,
        "all 73 rewarded groups must expose namecards"
    );
    Ok(())
}

#[test]
fn bundled_icons_cover_characters_weapons_artifacts_slots_and_materials() -> Result<(), String> {
    let data = data()?;
    let overrides = icon_overrides();
    for (category, folder) in [
        (Category::Characters, "character_icon"),
        (Category::Weapons, "equip"),
        (Category::ArtifactSets, "equip"),
    ] {
        for &entry in data.entries(category) {
            let url = entry_icon_url(&data, entry).ok_or_else(|| {
                format!("{category:?} entry {} has no icon URL", data.slug(entry))
            })?;
            let expected = match category {
                Category::Characters => data
                    .character(entry)
                    .and_then(|character| overrides.characters.get(character.key.as_str())),
                Category::Weapons => data
                    .weapon(entry)
                    .and_then(|weapon| overrides.weapons.get(weapon.key.as_str())),
                Category::ArtifactSets => data.artifact_set(entry).and_then(|set| {
                    overrides
                        .artifact_sets
                        .get(&format!("{}:set", set.key.as_str()))
                }),
                _ => None,
            };
            if let Some(expected) = expected {
                assert_eq!(&url, expected, "{category:?} {} => {url}", data.slug(entry));
            } else {
                assert!(
                    url.starts_with(&format!("{ORIGIN}/{folder}/")),
                    "{category:?} {} => {url}",
                    data.slug(entry)
                );
            }
            assert!(
                ["png", "jpg", "jpeg", "gif", "webp"].iter().any(|want| {
                    std::path::Path::new(&url)
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case(want))
                }),
                "{category:?} {} => {url}",
                data.slug(entry)
            );
        }
    }
    let mut material_without_icon = 0_usize;
    for &entry in data.entries(Category::Materials) {
        let material = data.material(entry).ok_or("material entry missing")?;
        let url = entry_icon_url(&data, entry);
        if material.icon.icon_name.trim().is_empty() {
            assert!(url.is_none(), "missing iconName must not invent a URL");
            material_without_icon += 1;
            continue;
        }
        let expected = overrides
            .materials
            .get(material.key.as_str())
            .cloned()
            .unwrap_or_else(|| format!("{ORIGIN}/equip/{}.png", material.icon.icon_name));
        assert_eq!(url.as_deref(), Some(expected.as_str()));
    }
    assert!(
        material_without_icon <= 10,
        "unexpected growth of material entries without iconName: {material_without_icon}"
    );

    let mut checked_slots = 0_usize;
    for &entry in data.entries(Category::ArtifactSets) {
        let set = data
            .artifact_set(entry)
            .ok_or("artifact set entry missing")?;
        for &slot in &set.slots {
            let slot_key = slot.as_key();
            let expected_suffix = artifact_slot_suffix(slot_key)
                .ok_or_else(|| format!("missing suffix mapping for slot {slot_key}"))?;
            let expected = overrides
                .artifact_sets
                .get(&format!("{}:{slot_key}", set.key.as_str()))
                .cloned()
                .unwrap_or_else(|| {
                    format!(
                        "{ORIGIN}/equip/UI_RelicIcon_{}_{expected_suffix}.png",
                        set.id.get()
                    )
                });
            let url = entry_icon_url_for_slot(&data, entry, Some(slot_key))
                .ok_or_else(|| format!("{} {slot_key} has no icon URL", data.slug(entry)))?;
            assert_eq!(url, expected, "{} {slot_key}", data.slug(entry));
            checked_slots += 1;
        }
    }
    assert!(
        checked_slots >= 300,
        "checked too few artifact slots: {checked_slots}"
    );
    Ok(())
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one regression test audits override keys, trusted HTTPS hosts, and representative page items together"
)]
fn official_icon_overrides_use_trusted_hosts_and_cover_missing_game_record_assets()
-> Result<(), String> {
    let data = data()?;
    let overrides = icon_overrides();
    assert!(overrides.characters.len() >= 50);
    assert!(overrides.weapons.len() >= 90);
    assert!(overrides.artifact_sets.len() >= 90);
    assert!(overrides.materials.len() >= 3_400);
    assert_eq!(overrides.achievement_groups.len(), 75);
    assert!(
        overrides.achievement_groups.contains_key("0"),
        "global 天地万象 achievement group must keep its official icon override"
    );
    assert!(overrides.enemies.len() >= 370);
    assert_eq!(overrides.gacha.len(), 124);
    assert_eq!(overrides.skills.len(), 393);
    assert_eq!(overrides.passives.len(), 418);
    assert_eq!(overrides.constellations.len(), 786);

    let character_keys: std::collections::BTreeSet<&str> = data
        .entries(Category::Characters)
        .iter()
        .filter_map(|&entry| {
            data.character(entry)
                .map(|character| character.key.as_str())
        })
        .collect();
    for key in overrides.characters.keys() {
        assert!(
            character_keys.contains(key.as_str()),
            "stale character key {key}"
        );
    }
    for key in overrides.gacha.keys() {
        assert!(
            character_keys.contains(key.as_str()),
            "stale gacha character key {key}"
        );
        assert_ne!(key, "Traveler", "Traveler gacha falls back per config id");
    }
    for (section, map) in [
        ("skills", &overrides.skills),
        ("passives", &overrides.passives),
        ("constellations", &overrides.constellations),
    ] {
        for key in map.keys() {
            let character_key = key.split(':').next().unwrap_or_default();
            assert!(
                character_keys.contains(character_key),
                "stale {section} character key {key}"
            );
        }
    }
    let weapon_keys: std::collections::BTreeSet<&str> = data
        .entries(Category::Weapons)
        .iter()
        .filter_map(|&entry| data.weapon(entry).map(|weapon| weapon.key.as_str()))
        .collect();
    for key in overrides.weapons.keys() {
        assert!(weapon_keys.contains(key.as_str()), "stale weapon key {key}");
    }
    let material_keys: std::collections::BTreeSet<&str> = data
        .entries(Category::Materials)
        .iter()
        .filter_map(|&entry| data.material(entry).map(|material| material.key.as_str()))
        .collect();
    for key in overrides.materials.keys() {
        assert!(
            material_keys.contains(key.as_str()),
            "stale material key {key}"
        );
    }
    let artifact_keys: std::collections::BTreeSet<&str> = data
        .entries(Category::ArtifactSets)
        .iter()
        .filter_map(|&entry| data.artifact_set(entry).map(|set| set.key.as_str()))
        .collect();
    let achievement_group_keys: std::collections::BTreeSet<String> = data
        .entries(Category::AchievementGroups)
        .iter()
        .filter_map(|&entry| {
            data.achievement_group(entry)
                .map(|group| group.id.get().to_string())
        })
        .collect();
    for key in overrides.achievement_groups.keys() {
        assert!(
            achievement_group_keys.contains(key),
            "stale achievement group key {key}"
        );
    }
    let valid_slots = ["flower", "plume", "sands", "goblet", "circlet", "set"];
    for key in overrides.artifact_sets.keys() {
        let (set_key, slot) = key
            .rsplit_once(':')
            .ok_or_else(|| format!("bad key {key}"))?;
        assert!(artifact_keys.contains(set_key), "stale set key {key}");
        assert!(valid_slots.contains(&slot), "bad slot key {key}");
    }

    for (section, map) in [
        ("characters", &overrides.characters),
        ("weapons", &overrides.weapons),
        ("artifactSets", &overrides.artifact_sets),
        ("materials", &overrides.materials),
        ("achievementGroups", &overrides.achievement_groups),
        ("enemies", &overrides.enemies),
        ("gacha", &overrides.gacha),
        ("skills", &overrides.skills),
        ("passives", &overrides.passives),
        ("constellations", &overrides.constellations),
    ] {
        for (key, url) in map {
            let parsed =
                url::Url::parse(url).map_err(|error| format!("{section}/{key}: {error}"))?;
            assert_eq!(parsed.scheme(), "https", "{section}/{key}");
            let host = parsed
                .host_str()
                .ok_or_else(|| format!("{section}/{key}: no host"))?;
            assert!(
                crate::image_cache::is_trusted_host(host),
                "{section}/{key} uses a non-whitelisted host: {url}"
            );
            assert!(
                ["png", "jpg", "jpeg", "gif", "webp"].iter().any(|want| {
                    std::path::Path::new(parsed.path())
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case(want))
                }),
                "{section}/{key} is not a supported image: {url}"
            );
        }
    }

    let furina = data.by_good_key("Furina").ok_or("missing Furina")?;
    let furina_url = character_icon_url(&data, furina, None).ok_or("Furina icon")?;
    assert_eq!(
        furina_url, overrides.characters["Furina"],
        "Furina must use the official HoYoWiki fallback"
    );
    assert!(!furina_url.starts_with(ORIGIN));
    let ayaka = data.by_good_key("KamisatoAyaka").ok_or("missing Ayaka")?;
    assert_eq!(
        character_icon_url(&data, ayaka, None).as_deref(),
        Some(format!("{ORIGIN}/character_icon/UI_AvatarIcon_Ayaka.png").as_str())
    );
    let splendor = data
        .by_good_key("SplendorOfTranquilWaters")
        .ok_or("missing Splendor")?;
    assert_eq!(
        entry_icon_url(&data, splendor),
        overrides.weapons.get("SplendorOfTranquilWaters").cloned()
    );
    let golden = data
        .by_good_key("GoldenTroupe")
        .ok_or("missing GoldenTroupe")?;
    let golden_plume = entry_icon_url_for_slot(&data, golden, Some("plume"));
    assert_eq!(
        golden_plume,
        overrides.artifact_sets.get("GoldenTroupe:plume").cloned()
    );
    assert_ne!(
        golden_plume,
        entry_icon_url_for_slot(&data, golden, Some("flower"))
    );
    let eel = data.by_good_key("EelMeat").ok_or("missing EelMeat")?;
    assert_eq!(
        entry_icon_url(&data, eel),
        overrides.materials.get("EelMeat").cloned()
    );
    let suspicious = data
        .by_good_key("SuspiciousSunshineSprat")
        .ok_or("missing suspicious dish")?;
    let normal = data
        .by_good_key("SunshineSprat")
        .ok_or("missing normal dish")?;
    let delicious = data
        .by_good_key("DeliciousSunshineSprat")
        .ok_or("missing delicious dish")?;
    let dish_urls = [
        entry_icon_url(&data, suspicious).ok_or("suspicious dish icon")?,
        entry_icon_url(&data, normal).ok_or("normal dish icon")?,
        entry_icon_url(&data, delicious).ok_or("delicious dish icon")?,
    ];
    assert_eq!(
        std::collections::BTreeSet::from(dish_urls).len(),
        3,
        "dish qualities keep distinct official icons"
    );
    Ok(())
}

#[test]
fn gacha_overrides_are_official_splashes_distinct_from_avatars() -> Result<(), String> {
    let data = data()?;
    let overrides = icon_overrides();
    let mut avatar_urls = std::collections::BTreeSet::new();
    for &entry in data.entries(Category::Characters) {
        if let Some(url) = character_icon_url(&data, entry, None) {
            avatar_urls.insert(url);
        }
    }
    for url in overrides.characters.values() {
        avatar_urls.insert(url.clone());
    }

    let expected_sources = [
        (
            "Amber",
            "https://bbs.hoyolab.com/hoyowiki/picture/character/%E5%AE%89%E6%9F%8F/avatar.png",
        ),
        (
            "Furina",
            "https://upload-static.hoyoverse.com/hoyolab-wiki/2023/11/09/169177528/091538e3a538397a6f6a97725a293802_4677310585144326289.png",
        ),
        (
            "Nahida",
            "https://upload-static.hoyoverse.com/hoyolab-wiki/2022/11/01/47826599/6e1e5196da96bd65e549abe7fa861915_3411839031089085040.png",
        ),
        (
            "KamisatoAyaka",
            "https://bbs.hoyolab.com/hoyowiki/picture/character/%E7%A5%9E%E9%87%8C%E7%BB%AB%E5%8D%8E/avatar.png",
        ),
    ];
    for (key, expected) in expected_sources {
        assert_eq!(
            overrides.gacha[key], expected,
            "{key} official splash source"
        );
    }
    for key in ["Amber", "Nahida", "Furina", "KamisatoAyaka", "Mavuika"] {
        let entry = data
            .by_good_key(key)
            .ok_or_else(|| format!("missing representative {key}"))?;
        let gacha = gacha_icon_url(&data, entry, None)
            .ok_or_else(|| format!("{key} is missing its official gacha splash override"))?;
        let avatar = character_icon_url(&data, entry, None)
            .ok_or_else(|| format!("{key} is missing its character avatar"))?;
        assert_eq!(gacha, overrides.gacha[key], "{key} gacha override");
        assert_ne!(gacha, avatar, "{key} gacha must not equal the avatar URL");
        assert!(
            !avatar_urls.contains(&gacha),
            "{key} gacha must not match any character avatar URL: {gacha}"
        );
        assert!(!gacha.contains("UI_AvatarIcon_"), "{key} avatar asset");
        assert!(
            !gacha.contains("UI_Gacha_AvatarImg_"),
            "{key} unsupported gacha CDN asset"
        );
        assert!(
            !gacha.starts_with(&format!("{ORIGIN}/character_icon/")),
            "{key} gacha must not use the character icon CDN path"
        );
        let parsed = url::Url::parse(&gacha).map_err(|error| format!("{key}: {error}"))?;
        assert_eq!(parsed.scheme(), "https", "{key}");
        let host = parsed
            .host_str()
            .ok_or_else(|| format!("{key}: missing gacha host"))?;
        assert!(
            crate::image_cache::is_trusted_host(host),
            "{key} gacha host is not trusted: {gacha}"
        );
    }

    for (key, url) in &overrides.gacha {
        assert!(
            !avatar_urls.contains(url),
            "gacha/{key} equals a character avatar URL: {url}"
        );
        assert_ne!(
            overrides.characters.get(key),
            Some(url),
            "gacha/{key} equals its characters override"
        );
        let entry = data
            .by_good_key(key)
            .ok_or_else(|| format!("stale gacha character key {key}"))?;
        let avatar = character_icon_url(&data, entry, None)
            .ok_or_else(|| format!("{key} missing avatar for gacha comparison"))?;
        assert_ne!(url, &avatar, "gacha/{key} equals its avatar URL");
    }

    let traveler = data.by_good_key("Traveler").ok_or("missing Traveler")?;
    assert!(
        !overrides.gacha.contains_key("Traveler"),
        "Traveler has no single official splash override"
    );
    assert!(
        gacha_icon_url(&data, traveler, Some("10000005")).is_none(),
        "Traveler gacha must not fall back to the male avatar"
    );
    assert!(
        gacha_icon_url(&data, traveler, Some("10000007")).is_none(),
        "Traveler gacha must not fall back to the female avatar"
    );
    Ok(())
}

#[test]
fn version_7_3_overrides_project_official_icons_and_keep_safe_fallback() -> Result<(), String> {
    let data = data()?;
    let overrides = icon_overrides();

    for key in ["Anastasya", "Danica"] {
        let entry = data
            .by_good_key(key)
            .ok_or_else(|| format!("missing character {key}"))?;
        let expected = overrides
            .characters
            .get(key)
            .ok_or_else(|| format!("missing character override {key}"))?;
        let url = character_icon_url(&data, entry, None).ok_or("missing character icon URL")?;
        assert_eq!(&url, expected, "{key}");
        assert!(
            !url.starts_with(ORIGIN),
            "{key} must use the official HoYoWiki fallback"
        );
        let parsed = url::Url::parse(&url).map_err(|error| format!("{key}: {error}"))?;
        assert_eq!(parsed.scheme(), "https");
        assert!(
            crate::image_cache::is_trusted_host(
                parsed.host_str().ok_or_else(|| format!("{key}: no host"))?
            ),
            "{key}: {url}"
        );
    }

    for key in ["TorrentsOfSpring", "Silverdawn"] {
        let entry = data
            .by_good_key(key)
            .ok_or_else(|| format!("missing weapon {key}"))?;
        assert_eq!(
            entry_icon_url(&data, entry),
            overrides.weapons.get(key).cloned(),
            "{key}"
        );
    }

    for key in ["EpochalAdvent", "EmpyreanSojourn"] {
        let entry = data
            .by_good_key(key)
            .ok_or_else(|| format!("missing artifact set {key}"))?;
        assert_eq!(
            entry_icon_url(&data, entry),
            overrides.artifact_sets.get(&format!("{key}:set")).cloned(),
            "{key}:set"
        );
        for slot in ["flower", "plume", "sands", "goblet", "circlet"] {
            let url = entry_icon_url_for_slot(&data, entry, Some(slot))
                .ok_or_else(|| format!("{key} {slot} has no icon URL"))?;
            assert_eq!(
                Some(&url),
                overrides.artifact_sets.get(&format!("{key}:{slot}")),
                "{key}:{slot}"
            );
        }
    }

    for key in [
        "AnastasyaThemedIceCream",
        "DanicaThemedIceCream",
        "WinterlightFrostpane",
    ] {
        let entry = data
            .by_good_key(key)
            .ok_or_else(|| format!("missing material {key}"))?;
        assert_eq!(
            entry_icon_url(&data, entry),
            overrides.materials.get(key).cloned(),
            "{key}"
        );
    }

    let lion = data
        .by_good_key("BlazingLionfang")
        .ok_or("missing BlazingLionfang")?;
    assert!(
        !overrides.weapons.contains_key("BlazingLionfang"),
        "an unreleased HoYoWiki weapon must stay without an override"
    );
    assert_eq!(
        entry_icon_url(&data, lion).as_deref(),
        Some(format!("{ORIGIN}/equip/UI_EquipIcon_Claymore_NatlanEventVennessa.png").as_str())
    );
    Ok(())
}

#[test]
fn artifact_slot_naming_handles_circlet_only_sets_and_explicit_fields() -> Result<(), String> {
    assert_eq!(
        artifact_slot_icon_name("UI_RelicIcon_10001_4", "goblet").as_deref(),
        Some("UI_RelicIcon_10001_1")
    );
    assert_eq!(
        artifact_slot_icon_name("UI_RelicIcon_15009_3", "circlet").as_deref(),
        Some("UI_RelicIcon_15009_3")
    );
    assert!(artifact_slot_icon_name("", "flower").is_none());
    assert!(artifact_slot_icon_name("UI_RelicIcon_10001_4", "unknown").is_none());

    let data = data()?;
    let set_entry: EntryRef = data
        .by_good_key("BlizzardStrayer")
        .ok_or("missing BlizzardStrayer")?;
    for (slot, suffix) in [
        ("flower", "4"),
        ("plume", "2"),
        ("sands", "5"),
        ("goblet", "1"),
        ("circlet", "3"),
    ] {
        assert_eq!(
            entry_icon_url_for_slot(&data, set_entry, Some(slot)).as_deref(),
            Some(format!("{ORIGIN}/equip/UI_RelicIcon_14001_{suffix}.png").as_str()),
            "{slot}"
        );
    }
    let circlet_only = data
        .by_good_key("PrayersForIllumination")
        .ok_or("missing PrayersForIllumination")?;
    assert_eq!(
        entry_icon_url_for_slot(&data, circlet_only, Some("circlet")).as_deref(),
        Some(format!("{ORIGIN}/equip/UI_RelicIcon_15009_3.png").as_str())
    );

    let mut value: serde_json::Value =
        serde_json::from_slice(&bundled_bytes()?).map_err(|error| error.to_string())?;
    let explicit_slot_url = "https://upload-os-bbs.mihoyo.com/slot/flower.png";
    let explicit_set_url = "https://upload-os-bbs.mihoyo.com/set/override.png";
    let characters = value["characters"].as_array_mut().ok_or("characters")?;
    characters[0]["iconUrl"] = serde_json::Value::String(explicit_set_url.to_owned());
    let sets = value["artifactSets"].as_array_mut().ok_or("sets")?;
    sets[0]["flowerIconUrl"] = serde_json::Value::String(explicit_slot_url.to_owned());
    sets[0]["plumeIconUrl"] =
        serde_json::Value::String("http://example.com/insecure.png".to_owned());
    let modified = data_from(value)?;
    let character = modified
        .entries(Category::Characters)
        .first()
        .copied()
        .ok_or("missing character")?;
    assert_eq!(
        entry_icon_url(&modified, character).as_deref(),
        Some(explicit_set_url),
        "explicit iconUrl must win"
    );
    let set = modified
        .entries(Category::ArtifactSets)
        .first()
        .copied()
        .ok_or("missing artifact set")?;
    assert_eq!(
        entry_icon_url_for_slot(&modified, set, Some("flower")).as_deref(),
        Some(explicit_slot_url),
        "explicit slot iconUrl must win"
    );
    assert!(
        entry_icon_url_for_slot(&modified, set, Some("plume")).is_none(),
        "insecure explicit slot URL must be rejected instead of falling back"
    );
    Ok(())
}

#[test]
fn resolver_matches_good_keys_localized_names_ids_and_aliases() -> Result<(), String> {
    let data = data()?;
    let cases = [
        (Category::Characters, "KamisatoAyaka", "神里绫华"),
        (Category::Characters, "kamisato ayaka", "神里绫华"),
        (Category::Characters, "神里绫华", "神里绫华"),
        (Category::Characters, "TravelerAnemo", "旅行者"),
        (Category::Characters, "Aether", "旅行者"),
        (Category::Characters, "荧", "旅行者"),
        (Category::Weapons, "MistsplitterReforged", "雾切之回光"),
        (Category::Weapons, "Mistsplitter Reforged", "雾切之回光"),
        (Category::Weapons, "雾切之回光", "雾切之回光"),
        (Category::ArtifactSets, "BlizzardStrayer", "冰风迷途的勇士"),
        (Category::ArtifactSets, "Blizzard Strayer", "冰风迷途的勇士"),
        (Category::ArtifactSets, "冰风迷途的勇士", "冰风迷途的勇士"),
        (Category::Materials, "Mora", "摩拉"),
        (Category::Materials, "mora", "摩拉"),
        (Category::Materials, "摩拉", "摩拉"),
        (Category::Materials, "HerosWit", "大英雄的经验"),
        (Category::Materials, "Hero's Wit", "大英雄的经验"),
        (Category::Materials, "大英雄的经验", "大英雄的经验"),
        (Category::Materials, "202", "摩拉"),
    ];
    for (category, query, expected_name) in cases {
        let entry = resolve_item_entry(&data, category, query)
            .ok_or_else(|| format!("failed to resolve {category:?} {query:?}"))?;
        assert_eq!(data.name(entry), expected_name, "{category:?} {query:?}");
    }
    assert!(resolve_item_entry(&data, Category::Weapons, "神里绫华").is_none());
    assert!(resolve_item_entry(&data, Category::Characters, "").is_none());
    assert!(resolve_item_entry(&data, Category::Characters, "not-a-character").is_none());

    let weapon = resolve_item_entry_any(
        &data,
        "Mistsplitter Reforged",
        &[Category::Characters, Category::Weapons],
    )
    .ok_or("missing weapon")?;
    assert_eq!(data.name(weapon), "雾切之回光");
    Ok(())
}

#[test]
fn traveler_avatars_follow_the_captured_body() -> Result<(), String> {
    let data = data()?;
    let traveler = data
        .by_good_key("Traveler")
        .ok_or("missing Traveler entry")?;
    assert_eq!(
        character_icon_url(&data, traveler, Some("10000005")).as_deref(),
        Some(format!("{ORIGIN}/character_icon/UI_AvatarIcon_PlayerBoy.png").as_str())
    );
    assert_eq!(
        character_icon_url(&data, traveler, Some("10000007")).as_deref(),
        Some(format!("{ORIGIN}/character_icon/UI_AvatarIcon_PlayerGirl.png").as_str())
    );
    let ayaka = data
        .by_good_key("KamisatoAyaka")
        .ok_or("missing KamisatoAyaka")?;
    assert_eq!(
        character_icon_url(&data, ayaka, Some("10000002")).as_deref(),
        Some(format!("{ORIGIN}/character_icon/UI_AvatarIcon_Ayaka.png").as_str())
    );
    Ok(())
}

#[test]
fn wish_resolution_prefers_ids_and_falls_back_to_names_and_good_keys() -> Result<(), String> {
    let data = data()?;
    let ayaka = resolve_wish_entry(&data, "10000002", Some("神里绫华"), ItemKind::Character)
        .ok_or("missing Ayaka by id")?;
    assert_eq!(data.name(ayaka), "神里绫华");
    let by_name = resolve_wish_entry(&data, "99999999", Some("神里绫华"), ItemKind::Character)
        .ok_or("missing Ayaka by name fallback")?;
    assert_eq!(by_name, ayaka);
    let by_good_key = resolve_wish_entry(&data, "MistsplitterReforged", None, ItemKind::Weapon)
        .ok_or("missing weapon by GOOD key")?;
    assert_eq!(data.name(by_good_key), "雾切之回光");
    let unknown_mismatch =
        resolve_wish_entry(&data, "10000002", Some("神里绫华"), ItemKind::Weapon);
    assert!(
        unknown_mismatch.is_none(),
        "character ID must not resolve as a weapon"
    );
    assert!(resolve_wish_entry(&data, "99999999", Some("不存在"), ItemKind::Unknown).is_none());
    Ok(())
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one contract test covers gacha, skills, passives, constellations, fallbacks and representative heroes"
)]
fn gacha_and_ability_icon_urls_use_official_overrides_and_avatar_fallback() -> Result<(), String> {
    use crate::encyclopedia::entities::CharacterDepots;

    let data = data()?;
    let overrides = icon_overrides();
    let ayaka_entry = data.by_good_key("KamisatoAyaka").ok_or("missing Ayaka")?;
    let ayaka = data
        .character(ayaka_entry)
        .ok_or("missing Ayaka character")?;
    let ayaka_depot = ayaka
        .skill_depots()
        .into_iter()
        .next()
        .ok_or("Ayaka depot")?;
    let ayaka_avatar =
        character_icon_url(&data, ayaka_entry, Some("10000002")).ok_or("missing Ayaka avatar")?;
    let ayaka_gacha =
        gacha_icon_url(&data, ayaka_entry, Some("10000002")).ok_or("missing Ayaka gacha")?;
    assert_eq!(
        ayaka_gacha, overrides.gacha["KamisatoAyaka"],
        "Ayaka gacha must use the generated official splash override"
    );
    assert_ne!(
        ayaka_gacha, ayaka_avatar,
        "Ayaka gacha must not equal her avatar"
    );
    assert!(!ayaka_gacha.contains("UI_AvatarIcon_"));
    assert!(!ayaka_gacha.starts_with(&format!("{ORIGIN}/character_icon/")));
    assert!(!ayaka_gacha.contains("UI_Gacha_AvatarImg_"));
    assert!(
        !overrides
            .gacha
            .values()
            .any(|url| url.contains("UI_Gacha_AvatarImg_"))
    );

    let ayaka_normal = ability_icon_url_by_kind(
        &data,
        ayaka_entry,
        AbilityKind::Skill(AbilitySlot::NormalAttack),
        &ayaka_depot.normal_attack.icon_name,
        Some("10000002"),
        Some("Cryo"),
    )
    .ok_or("missing Ayaka normal attack icon")?;
    assert_eq!(ayaka_normal, overrides.skills["KamisatoAyaka:normalAttack"]);
    assert!(!ayaka_normal.contains("/equip/"));
    assert!(!ayaka_normal.contains("Skill_A_01"));
    let ayaka_passive = ability_icon_url_by_kind(
        &data,
        ayaka_entry,
        AbilityKind::Passive(0),
        &ayaka_depot.passives[0].icon_name,
        Some("10000002"),
        Some("Cryo"),
    )
    .ok_or("missing Ayaka passive icon")?;
    assert_eq!(ayaka_passive, overrides.passives["KamisatoAyaka:0"]);
    let ayaka_constellation = ability_icon_url_by_kind(
        &data,
        ayaka_entry,
        AbilityKind::Constellation(1),
        &ayaka_depot.constellations[0].icon_name,
        Some("10000002"),
        Some("Cryo"),
    )
    .ok_or("missing Ayaka constellation icon")?;
    assert_eq!(
        ayaka_constellation,
        overrides.constellations["KamisatoAyaka:1"]
    );

    let jean_entry = data.by_good_key("Jean").ok_or("missing Jean")?;
    let jean = data.character(jean_entry).ok_or("missing Jean character")?;
    let jean_depot = jean.skill_depots().into_iter().next().ok_or("Jean depot")?;
    let jean_normal = ability_icon_url_by_kind(
        &data,
        jean_entry,
        AbilityKind::Skill(AbilitySlot::NormalAttack),
        &jean_depot.normal_attack.icon_name,
        Some("10000003"),
        Some("Anemo"),
    )
    .ok_or("missing Jean normal attack icon")?;
    assert_eq!(jean_normal, overrides.skills["Jean:normalAttack"]);
    assert_ne!(
        ayaka_normal, jean_normal,
        "colliding Skill_A_01 normal attacks must resolve per character"
    );

    let nahida_entry = data.by_good_key("Nahida").ok_or("missing Nahida")?;
    let nahida_avatar =
        character_icon_url(&data, nahida_entry, Some("10000073")).ok_or("missing Nahida avatar")?;
    assert_eq!(
        nahida_avatar,
        format!("{ORIGIN}/character_icon/UI_AvatarIcon_Nahida.png")
    );
    let raiden_entry = data
        .by_good_key("RaidenShogun")
        .ok_or("missing RaidenShogun")?;
    let raiden_avatar = character_icon_url(&data, raiden_entry, Some("10000052"))
        .ok_or("missing RaidenShogun avatar")?;
    assert_eq!(
        ability_icon_url_by_kind(
            &data,
            raiden_entry,
            AbilityKind::Passive(2),
            "UI_Talent_Unmapped_99",
            Some("10000052"),
            Some("Electro"),
        )
        .as_deref(),
        Some(raiden_avatar.as_str()),
        "unmapped ability icons must fall back to the official avatar"
    );

    for key in ["Nahida", "KamisatoAyaka", "Furina", "Mavuika"] {
        let entry = data
            .by_good_key(key)
            .ok_or_else(|| format!("missing representative {key}"))?;
        let character = data
            .character(entry)
            .ok_or_else(|| format!("missing representative character {key}"))?;
        let depot = character.skill_depots().into_iter().next().ok_or("depot")?;
        let prefix = character.key.as_str();
        let gacha =
            gacha_icon_url(&data, entry, None).ok_or_else(|| format!("{key} has no gacha URL"))?;
        let avatar = character_icon_url(&data, entry, None)
            .ok_or_else(|| format!("{key} has no avatar URL"))?;
        assert_eq!(gacha, overrides.gacha[prefix], "{key} gacha override");
        assert_ne!(gacha, avatar, "{key} gacha must not equal the avatar");
        assert!(trusted_https_url(&gacha).is_some(), "{key} gacha host");
        assert!(
            !gacha.starts_with(&format!("{ORIGIN}/character_icon/")),
            "{key} gacha must not use avatar CDN path"
        );
        assert!(
            !gacha.contains("UI_Gacha_AvatarImg_"),
            "{key} old gacha URL"
        );
        let skill = ability_icon_url_by_kind(
            &data,
            entry,
            AbilityKind::Skill(AbilitySlot::ElementalSkill),
            &depot.elemental_skill.icon_name,
            None,
            None,
        )
        .ok_or_else(|| format!("{key} has no skill URL"))?;
        assert_eq!(
            skill,
            overrides.skills[&format!("{prefix}:elementalSkill")],
            "{key} skill override"
        );
        let passive = ability_icon_url_by_kind(
            &data,
            entry,
            AbilityKind::Passive(0),
            &depot.passives[0].icon_name,
            None,
            None,
        )
        .ok_or_else(|| format!("{key} has no passive URL"))?;
        assert_eq!(
            passive,
            overrides.passives[&format!("{prefix}:0")],
            "{key} passive override"
        );
        let constellation = ability_icon_url_by_kind(
            &data,
            entry,
            AbilityKind::Constellation(depot.constellations[0].level),
            &depot.constellations[0].icon_name,
            None,
            None,
        )
        .ok_or_else(|| format!("{key} has no constellation URL"))?;
        assert_eq!(
            constellation,
            overrides.constellations[&format!("{prefix}:1")],
            "{key} constellation override"
        );
        for url in [&gacha, &skill, &passive, &constellation] {
            assert!(trusted_https_url(url).is_some(), "{key} trusted URL {url}");
            assert!(
                ["png", "jpg", "jpeg", "gif", "webp"].iter().any(|want| {
                    std::path::Path::new(url)
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case(want))
                }),
                "{key} image extension {url}"
            );
        }
        let old_skill = format!("{ORIGIN}/equip/{}.png", depot.elemental_skill.icon_name);
        assert_ne!(skill, old_skill, "{key} must not build the old 404 path");
    }

    let traveler_entry = data.by_good_key("Traveler").ok_or("missing Traveler")?;
    assert!(
        !overrides.gacha.contains_key("Traveler"),
        "Traveler has no single official splash override"
    );
    assert_eq!(
        gacha_icon_url(&data, traveler_entry, Some("10000005")),
        None,
        "Traveler gacha must stay missing instead of falling back to the avatar"
    );
    assert_eq!(
        gacha_icon_url(&data, traveler_entry, Some("10000007")),
        None,
        "Traveler gacha must stay missing instead of falling back to the avatar"
    );

    let traveler = data
        .character(traveler_entry)
        .ok_or("missing Traveler character")?;
    let CharacterDepots::Traveler(depots) = &traveler.skill_depots else {
        return Err("Traveler depots missing".to_owned());
    };
    for depot in &depots.skill_depots {
        let element = depot.element.as_key();
        let element_skill = ability_icon_url_by_kind(
            &data,
            traveler_entry,
            AbilityKind::Skill(AbilitySlot::ElementalSkill),
            &depot.skills.elemental_skill.icon_name,
            Some("10000005"),
            Some(element),
        )
        .ok_or_else(|| format!("Traveler {element} skill URL"))?;
        assert_eq!(
            element_skill,
            overrides.skills[&format!("Traveler:{element}:elementalSkill")]
        );
    }

    assert!(
        ability_icon_url_by_kind(
            &data,
            raiden_entry,
            AbilityKind::Passive(2),
            "../evil",
            Some("10000052"),
            Some("Electro"),
        )
        .is_none()
    );
    assert!(
        ability_icon_url_by_kind(
            &data,
            raiden_entry,
            AbilityKind::Passive(2),
            "",
            Some("10000052"),
            Some("Electro"),
        )
        .is_none()
    );
    assert!(
        ability_icon_url_by_kind(
            &data,
            ayaka_entry,
            AbilityKind::Skill(AbilitySlot::NormalAttack),
            "",
            Some("10000002"),
            Some("Cryo"),
        )
        .is_some(),
        "a matched override must not be blocked by a missing pack iconName"
    );
    assert!(official_asset_url("bad/folder", "UI_Icon").is_none());
    Ok(())
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one coverage test audits every character skill, passive and constellation override"
)]
fn bundled_character_abilities_cover_overrides_or_avatar_fallback() -> Result<(), String> {
    use crate::encyclopedia::entities::CharacterDepots;

    let data = data()?;
    let overrides = icon_overrides();
    let mut counts = [0_usize; 4];
    let mut fallback_keys = Vec::new();
    for &entry in data.entries(Category::Characters) {
        let character = data.character(entry).ok_or("character entry missing")?;
        let prefix = character.key.as_str();
        if let Some(expected) = overrides.gacha.get(prefix) {
            let gacha = gacha_icon_url(&data, entry, None)
                .ok_or_else(|| format!("{prefix} has no gacha icon URL"))?;
            assert_eq!(&gacha, expected, "{prefix} gacha override");
            assert!(
                trusted_https_url(&gacha).is_some(),
                "{prefix} gacha {gacha}"
            );
            assert!(!gacha.contains("UI_Gacha_AvatarImg_"));
            assert!(!gacha.contains("UI_AvatarIcon_"));
            let avatar = character_icon_url(&data, entry, None)
                .ok_or_else(|| format!("{prefix} missing avatar"))?;
            assert_ne!(gacha, avatar, "{prefix} gacha must not equal avatar");
        } else {
            assert!(
                gacha_icon_url(&data, entry, None).is_none(),
                "{prefix} missing gacha override must not fall back to the avatar"
            );
        }
        counts[0] += 1;

        let depots: Vec<_> = match &character.skill_depots {
            CharacterDepots::Single(depot) => vec![(depot.as_ref(), None)],
            CharacterDepots::Traveler(traveler) => traveler
                .skill_depots
                .iter()
                .map(|depot| (&depot.skills, Some(depot.element.as_key())))
                .collect(),
        };
        for (depot, element) in depots {
            let key_prefix = match element {
                Some(element) => format!("{prefix}:{element}"),
                None => prefix.to_owned(),
            };
            for (slot, key_name, skill) in [
                (
                    AbilitySlot::NormalAttack,
                    "normalAttack",
                    &depot.normal_attack,
                ),
                (
                    AbilitySlot::ElementalSkill,
                    "elementalSkill",
                    &depot.elemental_skill,
                ),
                (
                    AbilitySlot::ElementalBurst,
                    "elementalBurst",
                    &depot.elemental_burst,
                ),
            ] {
                let key = format!("{key_prefix}:{key_name}");
                let expected = overrides
                    .skills
                    .get(&key)
                    .ok_or_else(|| format!("missing skill override {key}"))?;
                let url = ability_icon_url_by_kind(
                    &data,
                    entry,
                    AbilityKind::Skill(slot),
                    &skill.icon_name,
                    None,
                    element,
                )
                .ok_or_else(|| format!("missing skill URL for {key}"))?;
                assert_eq!(&url, expected, "{key}");
                assert!(trusted_https_url(&url).is_some(), "{key} trusted {url}");
                assert!(
                    !url.contains("/equip/"),
                    "{key} must not use CDN equip {url}"
                );
                counts[1] += 1;
            }
            for (index, passive) in depot.passives.iter().enumerate() {
                let key = format!("{key_prefix}:{index}");
                let url = ability_icon_url_by_kind(
                    &data,
                    entry,
                    AbilityKind::Passive(index),
                    &passive.icon_name,
                    None,
                    element,
                )
                .ok_or_else(|| format!("missing passive URL for {key}"))?;
                assert!(trusted_https_url(&url).is_some(), "{key} trusted {url}");
                if let Some(expected) = overrides.passives.get(&key) {
                    assert_eq!(&url, expected, "{key}");
                } else {
                    fallback_keys.push(key);
                    let avatar = character_icon_url(&data, entry, None)
                        .ok_or_else(|| format!("missing avatar fallback for {prefix}"))?;
                    assert_eq!(url, avatar, "{prefix} passive must fall back to avatar");
                }
                counts[2] += 1;
            }
            for constellation in &depot.constellations {
                let key = format!("{key_prefix}:{}", constellation.level);
                let expected = overrides
                    .constellations
                    .get(&key)
                    .ok_or_else(|| format!("missing constellation override {key}"))?;
                let url = ability_icon_url_by_kind(
                    &data,
                    entry,
                    AbilityKind::Constellation(constellation.level),
                    &constellation.icon_name,
                    None,
                    element,
                )
                .ok_or_else(|| format!("missing constellation URL for {key}"))?;
                assert_eq!(&url, expected, "{key}");
                assert!(trusted_https_url(&url).is_some(), "{key} trusted {url}");
                assert!(
                    !url.contains("/equip/"),
                    "{key} must not use CDN equip {url}"
                );
                counts[3] += 1;
            }
        }
    }
    assert_eq!(counts, [125, 393, 419, 786]);
    assert_eq!(
        fallback_keys,
        vec!["RaidenShogun:2".to_owned()],
        "only the placeholder passive without a HoYoWiki icon may fall back to the avatar"
    );
    Ok(())
}

fn strip_ability_icon_fields(value: &mut serde_json::Value) {
    let Some(object) = value.as_object_mut() else {
        return;
    };
    object.remove("gachaIconName");
    for key in ["normalAttack", "elementalSkill", "elementalBurst"] {
        if let Some(skill) = object.get_mut(key).and_then(|item| item.as_object_mut()) {
            skill.remove("iconName");
        }
    }
    for list_key in ["passives", "constellations"] {
        if let Some(list) = object
            .get_mut(list_key)
            .and_then(|item| item.as_array_mut())
        {
            for entry in list {
                if let Some(entry) = entry.as_object_mut() {
                    entry.remove("iconName");
                }
            }
        }
    }
    if let Some(depot) = object
        .get_mut("skillDepots")
        .and_then(|item| item.as_object_mut())
        .and_then(|depots| depots.get_mut("depot"))
    {
        strip_ability_icon_fields(depot);
        if let Some(depots) = depot
            .get_mut("skillDepots")
            .and_then(|item| item.as_array_mut())
        {
            for entry in depots {
                if let Some(skills) = entry.get_mut("skills") {
                    strip_ability_icon_fields(skills);
                }
            }
        }
    }
}

#[test]
fn ability_overrides_resolve_when_pack_lacks_icon_names() -> Result<(), String> {
    let mut value: serde_json::Value =
        serde_json::from_slice(&bundled_bytes()?).map_err(|error| error.to_string())?;
    let characters = value
        .get_mut("characters")
        .and_then(|item| item.as_array_mut())
        .ok_or("bundled pack lacks characters")?;
    for character in characters {
        strip_ability_icon_fields(character);
    }
    let data = data_from(value)?;
    let overrides = icon_overrides();

    for (key, element, config_id) in [
        ("Amber", "Pyro", "10000021"),
        ("Nahida", "Dendro", "10000073"),
    ] {
        let entry = data
            .by_good_key(key)
            .ok_or_else(|| format!("missing {key} entry"))?;
        let character = data
            .character(entry)
            .ok_or_else(|| format!("missing {key} character"))?;
        let depot = character.skill_depots().into_iter().next().ok_or("depot")?;
        assert!(
            depot.normal_attack.icon_name.is_empty(),
            "{key} old pack fixture"
        );
        assert!(
            character.gacha_icon_name.is_empty(),
            "{key} old gacha field"
        );

        for (slot, name, skill) in [
            (
                AbilitySlot::NormalAttack,
                "normalAttack",
                &depot.normal_attack,
            ),
            (
                AbilitySlot::ElementalSkill,
                "elementalSkill",
                &depot.elemental_skill,
            ),
            (
                AbilitySlot::ElementalBurst,
                "elementalBurst",
                &depot.elemental_burst,
            ),
        ] {
            let url = ability_icon_url_by_kind(
                &data,
                entry,
                AbilityKind::Skill(slot),
                &skill.icon_name,
                Some(config_id),
                Some(element),
            )
            .ok_or_else(|| format!("missing {key}:{name} override"))?;
            assert_eq!(url, overrides.skills[&format!("{key}:{name}")]);
            assert!(trusted_https_url(&url).is_some(), "{key}:{name} => {url}");
        }
        for (index, passive) in depot.passives.iter().enumerate() {
            let override_key = format!("{key}:{index}");
            let Some(expected) = overrides.passives.get(&override_key) else {
                continue;
            };
            let url = ability_icon_url_by_kind(
                &data,
                entry,
                AbilityKind::Passive(index),
                &passive.icon_name,
                Some(config_id),
                Some(element),
            )
            .ok_or_else(|| format!("missing {override_key} override"))?;
            assert_eq!(&url, expected, "{override_key}");
            assert!(trusted_https_url(&url).is_some(), "{override_key} => {url}");
        }
        for constellation in &depot.constellations {
            let override_key = format!("{key}:{}", constellation.level);
            let expected = overrides
                .constellations
                .get(&override_key)
                .ok_or_else(|| format!("missing {override_key} override"))?;
            let url = ability_icon_url_by_kind(
                &data,
                entry,
                AbilityKind::Constellation(constellation.level),
                &constellation.icon_name,
                Some(config_id),
                Some(element),
            )
            .ok_or_else(|| format!("missing {override_key} URL"))?;
            assert_eq!(&url, expected, "{override_key}");
            assert!(trusted_https_url(&url).is_some(), "{override_key} => {url}");
        }
    }
    Ok(())
}
