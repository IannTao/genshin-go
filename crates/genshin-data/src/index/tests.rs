use super::*;

fn key_character(raw: &str) -> CharacterKey {
    CharacterKey::from_key(raw).expect("sample character key")
}

fn key_weapon(raw: &str) -> WeaponKey {
    WeaponKey::from_key(raw).expect("sample weapon key")
}

fn key_artifact_set(raw: &str) -> ArtifactSetKey {
    ArtifactSetKey::from_key(raw).expect("sample artifact set key")
}

fn key_material(raw: &str) -> MaterialKey {
    MaterialKey::from_key(raw).expect("sample material key")
}

fn sample_source() -> IndexSource {
    let hutao_id = InternalId::new(10_000_046);
    let hutao = CharacterRecord {
        key: key_character("HuTao"),
        id: hutao_id,
        name: "胡桃".to_owned(),
        aliases: Vec::new(),
        skill_names: vec![
            "普通攻击·往生秘传枪法".to_owned(),
            "蝶引来生".to_owned(),
            "安神秘法".to_owned(),
        ],
        constellation_names: vec![
            "赤团开时".to_owned(),
            "最不安神晴又复雨".to_owned(),
            "幽蝶能留一缕芳".to_owned(),
        ],
    };
    let zhongli = CharacterRecord {
        key: key_character("Zhongli"),
        id: InternalId::new(10_000_030),
        name: "钟离".to_owned(),
        aliases: Vec::new(),
        skill_names: vec!["岩雨".to_owned(), "地心".to_owned(), "天星".to_owned()],
        constellation_names: vec!["岩者坚壁".to_owned(), "卑以自牧".to_owned()],
    };

    IndexSource {
        characters: vec![hutao, zhongli],
        weapons: vec![KeyedRecord::new(
            key_weapon("StaffOfHoma"),
            InternalId::new(11_501),
            "护摩之杖",
        )],
        artifact_sets: vec![KeyedRecord::new(
            key_artifact_set("CrimsonWitchOfFlames"),
            InternalId::new(15_006),
            "炽烈的炎之魔女",
        )],
        materials: vec![
            KeyedRecord::new(
                key_material("SilkFlower"),
                InternalId::new(100_025),
                "霓裳花",
            ),
            KeyedRecord::new(key_material("Mora"), InternalId::new(202), "摩拉"),
        ],
        achievements: vec![AchievementRecord::new(
            InternalId::new(800_001),
            "异邦人与异邦人",
            vec![860_001, 860_002],
        )],
        material_usages: vec![
            MaterialUsageRecord::new(
                key_material("SilkFlower"),
                MaterialConsumer::new(
                    EntityRef::new(EntityKind::Character, hutao_id),
                    MaterialUsage::CharacterAscension,
                ),
            ),
            MaterialUsageRecord::new(
                key_material("SilkFlower"),
                MaterialConsumer::new(
                    EntityRef::new(EntityKind::Character, hutao_id),
                    MaterialUsage::CharacterTalent,
                ),
            ),
            MaterialUsageRecord::new(
                key_material("SilkFlower"),
                MaterialConsumer::new(
                    EntityRef::new(EntityKind::Weapon, InternalId::new(11_501)),
                    MaterialUsage::WeaponAscension,
                ),
            ),
            MaterialUsageRecord::new(
                key_material("Mora"),
                MaterialConsumer::new(
                    EntityRef::new(EntityKind::Character, hutao_id),
                    MaterialUsage::CharacterAscension,
                ),
            ),
        ],
        search_terms: vec![SearchTermRecord::new(
            EntityRef::new(EntityKind::Enemy, InternalId::new(20_010_101)),
            "丘丘人",
        )],
    }
}

fn sample_index() -> GameDataIndex {
    GameDataIndex::build(&sample_source()).expect("sample index builds")
}

#[test]
fn good_keys_and_internal_ids_resolve_in_both_directions() {
    let index = sample_index();
    let hutao_id = InternalId::new(10_000_046);
    let homa_id = InternalId::new(11_501);
    let witch_id = InternalId::new(15_006);
    let silk_id = InternalId::new(100_025);

    assert_eq!(index.character_id(&key_character("HuTao")), Some(hutao_id));
    assert_eq!(
        index.character_key(hutao_id).map(CharacterKey::as_str),
        Some("HuTao")
    );
    assert_eq!(index.weapon_id(&key_weapon("StaffOfHoma")), Some(homa_id));
    assert_eq!(
        index.weapon_key(homa_id).map(WeaponKey::as_str),
        Some("StaffOfHoma")
    );
    assert_eq!(
        index.artifact_set_id(&key_artifact_set("CrimsonWitchOfFlames")),
        Some(witch_id)
    );
    assert_eq!(
        index.artifact_set_key(witch_id).map(ArtifactSetKey::as_str),
        Some("CrimsonWitchOfFlames")
    );
    assert_eq!(
        index.material_id(&key_material("SilkFlower")),
        Some(silk_id)
    );
    assert_eq!(
        index.material_key(silk_id).map(MaterialKey::as_str),
        Some("SilkFlower")
    );

    assert_eq!(index.character_key(InternalId::new(1)), None);
    assert_eq!(index.weapon_id(&key_weapon("NotAWeapon")), None);
}

#[test]
fn unknown_aliases_report_the_original_value() {
    let index = sample_index();

    match index.resolve_weapon_key("NotAWeapon") {
        Ok(key) => panic!("expected an unknown weapon, resolved {key}"),
        Err(DataError::UnknownEnumValue { kind, value }) => {
            assert_eq!(kind, "WeaponKey");
            assert_eq!(value, "NotAWeapon");
        }
        Err(other) => panic!("expected UnknownEnumValue, got {other}"),
    }

    match index.resolve_character_key("NotACharacter") {
        Ok(key) => panic!("expected an unknown character, resolved {key}"),
        Err(DataError::UnknownEnumValue { kind, value }) => {
            assert_eq!(kind, "CharacterKey");
            assert_eq!(value, "NotACharacter");
        }
        Err(other) => panic!("expected UnknownEnumValue, got {other}"),
    }

    match index.resolve_character_key("hutao") {
        Ok(key) => panic!("expected a malformed character key, resolved {key}"),
        Err(DataError::UnknownEnumValue { kind, value }) => {
            assert_eq!(kind, "CharacterKey");
            assert_eq!(value, "hutao");
        }
        Err(other) => panic!("expected UnknownEnumValue, got {other}"),
    }

    let resolved = index
        .resolve_material_key("SilkFlower")
        .expect("known material resolves");
    assert_eq!(resolved.as_str(), "SilkFlower");
}

#[test]
fn character_aliases_resolve_to_the_same_internal_id() {
    let mut source = sample_source();
    source.characters[0].aliases = vec![
        key_character("TravelerAnemo"),
        key_character("TravelerDendro"),
    ];
    let index = GameDataIndex::build(&source).expect("alias index builds");
    let id = InternalId::new(10_000_046);

    assert_eq!(
        index
            .resolve_character_key("TravelerAnemo")
            .expect("alias resolves")
            .as_str(),
        "TravelerAnemo"
    );
    assert_eq!(
        index.character_id(&key_character("TravelerDendro")),
        Some(id)
    );
    assert_eq!(
        index.character_key(id).map(CharacterKey::as_str),
        Some("HuTao")
    );
}

#[test]
fn duplicate_internal_ids_and_aliases_are_rejected() {
    let mut source = sample_source();
    source.characters.push(CharacterRecord::new(
        key_character("AnotherHuTao"),
        InternalId::new(10_000_046),
        "另一个胡桃",
    ));
    match GameDataIndex::build(&source) {
        Ok(index) => panic!(
            "expected a duplicate ID, built {} characters",
            index.characters.by_key.len()
        ),
        Err(DataError::DuplicateInternalId { kind, id }) => {
            assert_eq!(kind, "CharacterKey");
            assert_eq!(id, 10_000_046);
        }
        Err(other) => panic!("expected DuplicateInternalId, got {other}"),
    }

    let mut source = sample_source();
    source.weapons.push(KeyedRecord::new(
        key_weapon("StaffOfHoma"),
        InternalId::new(11_502),
        "重复武器",
    ));
    match GameDataIndex::build(&source) {
        Ok(_) => panic!("expected a duplicate GOOD key"),
        Err(DataError::DuplicateGoodKey { kind, key }) => {
            assert_eq!(kind, "WeaponKey");
            assert_eq!(key, "StaffOfHoma");
        }
        Err(other) => panic!("expected DuplicateGoodKey, got {other}"),
    }

    let mut source = sample_source();
    source.characters[1].aliases = vec![key_character("HuTao")];
    match GameDataIndex::build(&source) {
        Ok(_) => panic!("expected a duplicate character alias"),
        Err(DataError::DuplicateGoodKey { kind, key }) => {
            assert_eq!(kind, "CharacterKey");
            assert_eq!(key, "HuTao");
        }
        Err(other) => panic!("expected DuplicateGoodKey, got {other}"),
    }
}

#[test]
fn achievement_stage_ids_resolve_to_their_achievement() {
    let index = sample_index();
    let achievement_id = InternalId::new(800_001);

    assert_eq!(index.achievement_for_stage(860_001), Some(achievement_id));
    assert_eq!(index.achievement_for_stage(860_002), Some(achievement_id));
    assert_eq!(index.achievement_for_stage(860_003), None);

    let stages = index
        .achievement_stages(achievement_id)
        .expect("achievement stages are indexed");
    assert_eq!(
        stages.iter().copied().collect::<Vec<_>>(),
        vec![860_001, 860_002]
    );
}

#[test]
fn duplicate_achievement_stage_ids_are_rejected() {
    let mut source = sample_source();
    source.achievements.push(AchievementRecord::new(
        InternalId::new(800_002),
        "另一个成就",
        vec![860_002],
    ));
    match GameDataIndex::build(&source) {
        Ok(_) => panic!("expected a duplicate stage ID"),
        Err(DataError::DuplicateStageId { id }) => assert_eq!(id, 860_002),
        Err(other) => panic!("expected DuplicateStageId, got {other}"),
    }
}

#[test]
fn material_reverse_index_lists_character_weapon_and_talent_consumers() {
    let index = sample_index();
    let hutao = EntityRef::new(EntityKind::Character, InternalId::new(10_000_046));
    let homa = EntityRef::new(EntityKind::Weapon, InternalId::new(11_501));

    let consumers = index
        .material_consumers(&key_material("SilkFlower"))
        .expect("silk flower consumers are indexed");
    assert_eq!(consumers.len(), 3);
    assert!(consumers.contains(&MaterialConsumer::new(
        hutao,
        MaterialUsage::CharacterAscension
    )));
    assert!(consumers.contains(&MaterialConsumer::new(
        hutao,
        MaterialUsage::CharacterTalent
    )));
    assert!(consumers.contains(&MaterialConsumer::new(homa, MaterialUsage::WeaponAscension)));

    let mora = index
        .material_consumers(&key_material("Mora"))
        .expect("mora consumers are indexed");
    assert_eq!(mora.len(), 1);

    assert_eq!(
        index
            .material_consumers(&key_material("SilkFlower"))
            .map(BTreeSet::len),
        Some(3)
    );
    assert!(
        index
            .material_consumers(&key_material("Primogem"))
            .is_none()
    );
}

#[test]
fn unknown_material_in_usage_edges_is_rejected() {
    let mut source = sample_source();
    source.material_usages.push(MaterialUsageRecord::new(
        key_material("Primogem"),
        MaterialConsumer::new(
            EntityRef::new(EntityKind::Character, InternalId::new(10_000_046)),
            MaterialUsage::CharacterTalent,
        ),
    ));
    match GameDataIndex::build(&source) {
        Ok(_) => panic!("expected an unknown material alias"),
        Err(DataError::UnknownEnumValue { kind, value }) => {
            assert_eq!(kind, "MaterialKey");
            assert_eq!(value, "Primogem");
        }
        Err(other) => panic!("expected UnknownEnumValue, got {other}"),
    }
}

#[test]
fn chinese_search_finds_the_character_by_skill_or_constellation() {
    let index = sample_index();
    let hutao = EntityRef::new(EntityKind::Character, InternalId::new(10_000_046));

    for query in [
        "安神秘法",
        "安神",
        "秘法",
        "安神 秘法",
        "安神·秘法",
        "赤团开时",
        "赤团",
        "最不安神晴又复雨",
        "胡桃",
    ] {
        assert_eq!(
            index.search_zh(query),
            vec![hutao],
            "query `{query}` should locate 胡桃"
        );
    }
}

#[test]
fn chinese_search_spans_categories() {
    let index = sample_index();

    assert_eq!(
        index.search_zh("护摩之杖"),
        vec![EntityRef::new(EntityKind::Weapon, InternalId::new(11_501))]
    );
    assert_eq!(
        index.search_zh("炎之魔女"),
        vec![EntityRef::new(
            EntityKind::ArtifactSet,
            InternalId::new(15_006)
        )]
    );
    assert_eq!(
        index.search_zh("霓裳花"),
        vec![EntityRef::new(
            EntityKind::Material,
            InternalId::new(100_025)
        )]
    );
    assert_eq!(
        index.search_zh("异邦人"),
        vec![EntityRef::new(
            EntityKind::Achievement,
            InternalId::new(800_001)
        )]
    );
    assert_eq!(
        index.search_zh("丘丘人"),
        vec![EntityRef::new(
            EntityKind::Enemy,
            InternalId::new(20_010_101)
        )]
    );
}

#[test]
fn chinese_search_never_matches_good_keys_or_internal_ids() {
    let index = sample_index();

    for query in [
        "HuTao",
        "StaffOfHoma",
        "CrimsonWitchOfFlames",
        "SilkFlower",
        "Mora",
        "10000046",
        "11501",
        "15006",
        "100025",
        "860001",
        "HuTao 10000046",
    ] {
        assert!(
            index.search_zh(query).is_empty(),
            "query `{query}` must not be player-searchable"
        );
    }
}

#[test]
fn chinese_search_results_are_deterministically_ordered() {
    let index = sample_index();
    let results = index.search_zh("之");

    assert!(results.len() > 1);
    let mut sorted = results.clone();
    sorted.sort();
    assert_eq!(results, sorted);
}
