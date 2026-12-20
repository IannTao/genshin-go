use super::*;

fn data() -> Result<Data, String> {
    Data::parse(&super::super::bundled_bytes()?)
}

fn slug(data: &Data, entry: EntryRef) -> String {
    data.slug(entry)
}

fn filters(
    element: Option<&str>,
    weapon: Option<&str>,
    rarity: Option<&str>,
    kind: Option<&str>,
) -> Filters {
    let mut filters = Filters::default();
    filters.set(Field::Element, element.map(str::to_owned));
    filters.set(Field::Weapon, weapon.map(str::to_owned));
    filters.set(Field::Rarity, rarity.map(str::to_owned));
    filters.set(Field::Kind, kind.map(str::to_owned));
    filters
}

#[test]
fn nine_tabs_and_metadata_keep_one_ordered_source() {
    assert_eq!(TAB_META.len(), 9);
    assert_eq!(Tab::ALL.len(), 9);
    for (index, tab) in Tab::ALL.into_iter().enumerate() {
        assert_eq!(tab.index(), index);
        assert_eq!(tab.category().label(), tab.label());
        assert!(!tab.label().is_empty() && !tab.unit().is_empty());
    }
    assert_eq!(
        Tab::ALL
            .iter()
            .map(|tab| tab.category())
            .collect::<Vec<_>>(),
        vec![
            Category::Characters,
            Category::Weapons,
            Category::ArtifactSets,
            Category::Materials,
            Category::Domains,
            Category::Enemies,
            Category::Foods,
            Category::Crafts,
            Category::Achievements,
        ]
    );
}

#[test]
fn detail_state_starts_at_base_level_and_first_refinement() {
    let detail = Detail::new(EntryRef {
        category: Category::Characters,
        index: 0,
    });
    assert_eq!(
        (detail.level, detail.phase, detail.rank, detail.talent_level),
        (1, 0, 1, 1)
    );
}

#[test]
fn filter_fields_map_to_distinct_slots() {
    for (index, field) in [Field::Element, Field::Weapon, Field::Rarity, Field::Kind]
        .into_iter()
        .enumerate()
    {
        assert_eq!(field.index(), index);
    }
}

#[test]
fn template_descriptions_are_hidden_from_players() {
    assert_eq!(player_blurb("恢复生命{param0}点。"), "");
    assert_eq!(player_blurb("正常的中文说明。"), "正常的中文说明。");
    assert_eq!(
        player_blurb("对敌人造成<color=#FFD780FF>火焰</color>伤害。"),
        "对敌人造成火焰伤害。"
    );
}

#[test]
fn every_category_browses_with_its_own_filters() -> Result<(), String> {
    let data = data()?;
    for tab in Tab::ALL {
        let empty = filters(None, None, None, None);
        assert!(
            !filtered_entries(&data, tab, &empty).is_empty(),
            "{} 分类没有可浏览条目",
            tab.label()
        );
        for group in filter_groups(&data, tab) {
            assert!(!group.options.is_empty(), "{} 分类筛选为空", tab.label());
        }
    }
    Ok(())
}

#[test]
fn character_filters_combine_element_weapon_and_rarity() -> Result<(), String> {
    let data = data()?;
    let filters = filters(Some("火"), Some("长柄武器"), Some("5"), None);
    let entries = filtered_entries(&data, Tab::Characters, &filters);
    assert!(
        entries.iter().any(|&entry| data.name(entry) == "胡桃"),
        "expected 胡桃 in the combined filter"
    );
    assert!(
        !entries.iter().any(|&entry| data.name(entry) == "旅行者"),
        "旅行者 must not match the Pyro polearm filter"
    );
    Ok(())
}

#[test]
fn selected_filter_summary_names_each_active_condition() -> Result<(), String> {
    let data = data()?;
    let active = filters(Some("火"), Some("长柄武器"), Some("5"), None);
    assert_eq!(
        selected_filter_summary(&data, Tab::Characters, &active),
        vec!["元素 · 火", "武器 · 长柄武器", "星级 · 5 星"]
    );
    assert_eq!(
        selected_filter_summary(&data, Tab::Characters, &Filters::default()).len(),
        0
    );
    Ok(())
}

#[test]
fn placeholders_use_neutral_stroked_icons_instead_of_name_characters() {
    for category in [
        Category::Characters,
        Category::Weapons,
        Category::ArtifactSets,
        Category::Materials,
        Category::Domains,
        Category::Enemies,
        Category::Foods,
        Category::Crafts,
        Category::Achievements,
        Category::AchievementGroups,
    ] {
        let icon = placeholder_icon(category);
        assert!(icon.contains("stroke=\"currentColor\""), "{category:?}");
        assert!(
            !icon.contains("<text"),
            "{category:?} placeholder must not embed a glyph"
        );
    }
    assert_eq!(placeholder_icon(Category::Weapons), icons::STAR);
}

#[test]
fn impossible_character_combination_is_empty() -> Result<(), String> {
    let data = data()?;
    let filters = filters(Some("火"), Some("长柄武器"), Some("1"), None);
    assert_eq!(filtered_entries(&data, Tab::Characters, &filters).len(), 0);
    Ok(())
}

#[test]
fn natural_chinese_search_groups_materials_and_domains() -> Result<(), String> {
    let data = data()?;
    let groups = grouped_search(&data, "秘境");
    let materials = &groups[Tab::Materials.index()];
    let domains = &groups[Tab::Domains.index()];
    assert!(!materials.is_empty(), "expected material hits for 秘境");
    assert!(!domains.is_empty(), "expected domain hits for 秘境");
    let mut seen = BTreeSet::new();
    for (index, entries) in groups.iter().enumerate() {
        for &entry in entries {
            assert!(
                seen.insert((index, slug(&data, entry))),
                "search results must not repeat one entry"
            );
        }
    }
    Ok(())
}

#[test]
fn search_covers_name_title_material_and_skill_keywords() -> Result<(), String> {
    let data = data()?;
    for (query, tab) in [
        ("胡桃", Tab::Characters),
        ("雪霁梅香", Tab::Characters),
        ("霓裳花", Tab::Materials),
        ("血梅香", Tab::Characters),
        ("安神秘法", Tab::Characters),
    ] {
        let groups = grouped_search(&data, query);
        assert!(
            !groups[tab.index()].is_empty(),
            "expected {tab:?} results for {query}"
        );
    }
    let hutao = data.by_good_key("HuTao").ok_or("missing HuTao")?;
    for query in ["血梅香", "安神秘法", "蝶引来生"] {
        assert!(
            data.search(query).contains(&hutao),
            "skill or constellation keyword {query} did not locate HuTao"
        );
    }
    Ok(())
}

#[test]
fn player_search_never_matches_good_keys_or_internal_ids() -> Result<(), String> {
    let data = data()?;
    for query in ["HuTao", "StaffOfHoma", "10000046", "11515", "goodKey"] {
        assert!(
            data.search(query).is_empty(),
            "player search matched a lookup field: {query}"
        );
    }
    Ok(())
}

#[test]
fn every_player_facing_card_value_is_readable() -> Result<(), String> {
    let data = data()?;
    for tab in Tab::ALL {
        for &entry in data.entries(tab.category()) {
            let facts = entry_facts(&data, entry);
            let blurb = player_blurb(&blurb(&data, entry));
            for value in [display_name(&data, entry), facts, blurb] {
                for bad in ["NaN", "null", "{", "}", "goodKey"] {
                    assert!(!value.contains(bad), "{tab:?} card leaked {bad:?}: {value}");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn player_facts_do_not_expose_internal_lookup_fields() -> Result<(), String> {
    let data = data()?;
    for tab in Tab::ALL {
        let Some(&entry) = data.entries(tab.category()).first() else {
            continue;
        };
        let facts = entry_facts(&data, entry);
        let key = match entry.category() {
            Category::Characters => data.character(entry).map(|item| item.key.to_string()),
            Category::Weapons => data.weapon(entry).map(|item| item.key.to_string()),
            Category::ArtifactSets => data.artifact_set(entry).map(|item| item.key.to_string()),
            Category::Materials => data.material(entry).map(|item| item.key.to_string()),
            _ => None,
        }
        .unwrap_or_default();
        let id = data.internal_id(entry).map_or_default(|id| id.to_string());
        for hidden in [key, id, "goodKey".to_owned()] {
            assert!(
                hidden.is_empty() || !facts.contains(hidden.as_str()),
                "{tab:?} facts leaked {hidden:?}: {facts}"
            );
        }
    }
    Ok(())
}

#[test]
fn bundled_character_weapon_artifact_and_material_icons_resolve_to_official_cdn()
-> Result<(), String> {
    let data = data()?;
    for (category, folder, icon_name) in [
        (
            Category::Characters,
            "character_icon",
            "UI_AvatarIcon_Ayaka",
        ),
        (Category::Weapons, "equip", "UI_EquipIcon_Sword_Blunt"),
        (Category::ArtifactSets, "equip", "UI_RelicIcon_10001_4"),
        (Category::Materials, "equip", "UI_ItemIcon_101"),
    ] {
        let entry = match category {
            Category::Materials => data
                .by_good_key("CharacterEXP")
                .ok_or("missing CharacterEXP material")?,
            _ => data
                .entries(category)
                .first()
                .copied()
                .ok_or_else(|| format!("{category:?} has no entry"))?,
        };
        let expected = format!(
            "https://upload-os-bbs.mihoyo.com/game_record/genshin/{folder}/{icon_name}.png"
        );
        assert_eq!(image_url(&data, entry).as_deref(), Some(expected.as_str()));
    }

    // Every bundled asset in these four categories with an icon name maps to a
    // concrete HTTPS PNG URL; the few material rows whose upstream iconName is
    // empty are the only ones allowed to fall back to the placeholder.
    for category in [
        Category::Characters,
        Category::Weapons,
        Category::ArtifactSets,
        Category::Materials,
    ] {
        for &entry in data.entries(category) {
            let url = image_url(&data, entry);
            if category == Category::Materials
                && data
                    .material(entry)
                    .is_some_and(|material| material.icon.icon_name.trim().is_empty())
            {
                assert!(url.is_none(), "missing iconName must stay unmapped");
                continue;
            }
            let url = url.ok_or_else(|| format!("{category:?} bundle entry has no icon URL"))?;
            let parsed = url::Url::parse(&url).map_err(|error| error.to_string())?;
            assert_eq!(parsed.scheme(), "https", "{url}");
            let host = parsed.host_str().ok_or("missing host")?;
            assert!(
                crate::image_cache::is_trusted_host(host),
                "{url} must stay on an official trusted host"
            );
            assert!(
                ["png", "jpg", "jpeg", "gif", "webp"].iter().any(|want| {
                    std::path::Path::new(parsed.path())
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case(want))
                }),
                "{url}"
            );
            assert!(!url.contains(".."), "{url}");
        }
    }
    Ok(())
}

#[test]
fn typed_icon_url_takes_priority_and_insecure_url_is_rejected() -> Result<(), String> {
    // A pack that does carry an official URL hands that exact URL to the
    // existing trusted-origin disk cache instead of fetching it directly.
    let mut value: serde_json::Value = serde_json::from_slice(&super::super::bundled_bytes()?)
        .map_err(|error| error.to_string())?;
    let url = "https://upload-os-bbs.mihoyo.com/avatar/aether.png";
    value["characters"][0]["iconUrl"] = serde_json::Value::String(url.to_owned());
    let signed = sign_document(value)?;
    let data = Data::parse(&signed)?;
    let entry = data
        .entries(Category::Characters)
        .first()
        .copied()
        .ok_or("missing character")?;
    assert_eq!(image_url(&data, entry).as_deref(), Some(url));

    let mut insecure: serde_json::Value = serde_json::from_slice(&super::super::bundled_bytes()?)
        .map_err(|error| error.to_string())?;
    insecure["characters"][0]["iconUrl"] =
        serde_json::Value::String("http://example.com/aether.png".to_owned());
    let data = Data::parse(&sign_document(insecure)?)?;
    assert!(
        image_url(&data, entry).is_none(),
        "only https icon URLs may reach the cache"
    );
    Ok(())
}

#[test]
fn official_icon_url_rejects_unsafe_names_and_unmapped_categories() {
    assert_eq!(
        official_icon_url(Category::Characters, "UI_AvatarIcon_Ayaka").as_deref(),
        Some(
            "https://upload-os-bbs.mihoyo.com/game_record/genshin/character_icon/UI_AvatarIcon_Ayaka.png"
        )
    );
    assert_eq!(
        official_icon_url(Category::Weapons, "UI_EquipIcon_Sword_Blunt").as_deref(),
        Some(
            "https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/UI_EquipIcon_Sword_Blunt.png"
        )
    );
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
    assert_eq!(
        official_icon_url(Category::Materials, "UI_ItemIcon_101").as_deref(),
        Some("https://upload-os-bbs.mihoyo.com/game_record/genshin/equip/UI_ItemIcon_101.png")
    );
    for category in [
        Category::Domains,
        Category::Enemies,
        Category::Foods,
        Category::Crafts,
        Category::Achievements,
        Category::AchievementGroups,
    ] {
        assert!(
            official_icon_url(category, "UI_ItemIcon_101").is_none(),
            "{category:?} has no icon-name mapping"
        );
    }
}

fn sign_document(mut value: serde_json::Value) -> Result<Vec<u8>, String> {
    use sha2::{Digest, Sha256};

    let object = value.as_object_mut().ok_or("pack must be an object")?;
    object.remove("checksum");
    let payload = serde_json::to_vec(&value).map_err(|error| error.to_string())?;
    let checksum = crate::hex::encode_lower(&Sha256::digest(&payload));
    let mut signed = payload;
    signed.pop();
    signed.extend_from_slice(format!(",\"checksum\":\"{checksum}\"}}").as_bytes());
    Ok(signed)
}
