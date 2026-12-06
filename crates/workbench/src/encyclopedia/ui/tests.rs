use super::*;

fn data() -> Result<Data, String> {
    Data::parse(super::super::BUNDLED.as_bytes())
}

fn slug(data: &Data, entry: EntryRef) -> &str {
    data.entry(entry).slug()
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
fn tabs_and_metadata_keep_one_ordered_source() {
    assert_eq!(TAB_META.len(), Tab::ALL.len());
    for (index, tab) in Tab::ALL.into_iter().enumerate() {
        assert_eq!(tab.index(), index);
        assert_eq!(tab.category(), tab.meta().category);
        assert!(!tab.label().is_empty() && !tab.unit().is_empty());
    }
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
}

#[test]
fn character_filters_combine_element_weapon_and_rarity() -> Result<(), String> {
    let data = data()?;
    let filters = filters(Some("火"), Some("长柄武器"), Some("5"), None);
    let entries = filtered_entries(&data, Tab::Characters, &filters);
    assert!(
        entries.iter().any(|&entry| slug(&data, entry) == "hutao"),
        "expected 胡桃 in the combined filter"
    );
    assert!(
        !entries.iter().any(|&entry| slug(&data, entry) == "aether"),
        "空 must not match the Pyro polearm filter"
    );
    Ok(())
}

#[test]
fn impossible_character_combination_is_empty() -> Result<(), String> {
    let data = data()?;
    let filters = filters(Some("无"), Some("长柄武器"), Some("5"), None);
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
                seen.insert((index, slug(&data, entry).to_owned())),
                "search results must not repeat one entry"
            );
        }
    }
    Ok(())
}

#[test]
fn search_covers_name_title_material_and_effect_keywords() -> Result<(), String> {
    let data = data()?;
    for (query, tab) in [
        ("胡桃", Tab::Characters),
        ("雪霁梅香", Tab::Characters),
        ("霓裳花", Tab::Materials),
        ("血梅香", Tab::Characters),
    ] {
        let groups = grouped_search(&data, query);
        assert!(
            !groups[tab.index()].is_empty(),
            "expected 角色/材料 results for {query}"
        );
    }
    Ok(())
}

#[test]
fn every_player_facing_card_value_is_readable() -> Result<(), String> {
    let data = data()?;
    for tab in Tab::ALL {
        for entry in unique_entries(&data, tab.category()) {
            let item = data.entry(entry);
            let facts = entry_facts(&data, entry);
            let blurb = player_blurb(&blurb(&data, entry));
            for text in [display_name(item), facts, blurb] {
                for bad in ["NaN", "null", "{", "}", "goodKey"] {
                    assert!(!text.contains(bad), "{tab:?} card leaked {bad:?}: {text}");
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
        let Some(&entry) = unique_entries(&data, tab.category()).first() else {
            continue;
        };
        let item = data.entry(entry);
        let facts = entry_facts(&data, entry);
        for hidden in [
            item.good_key().unwrap_or_default().to_owned(),
            item.internal_id()
                .map_or_else(String::new, |id| id.to_string()),
            "goodKey".to_owned(),
        ] {
            assert!(
                hidden.is_empty() || !facts.contains(hidden.as_str()),
                "{tab:?} facts leaked {hidden:?}: {facts}"
            );
        }
    }
    Ok(())
}
