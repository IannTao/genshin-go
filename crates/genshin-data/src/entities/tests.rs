use serde::Serialize;
use serde::de::DeserializeOwned;

use super::*;
use crate::container::{DocumentMeta, GamePack};
use crate::index::GameDataIndex;

fn character_key(raw: &str) -> CharacterKey {
    CharacterKey::from_key(raw).expect("sample character key")
}

fn weapon_key(raw: &str) -> WeaponKey {
    WeaponKey::from_key(raw).expect("sample weapon key")
}

fn artifact_key(raw: &str) -> ArtifactSetKey {
    ArtifactSetKey::from_key(raw).expect("sample artifact set key")
}

fn material_key(raw: &str) -> MaterialKey {
    MaterialKey::from_key(raw).expect("sample material key")
}

fn icon(name: &str) -> Icon {
    Icon::new(
        name,
        Some(format!("https://assets.example.invalid/{name}.png")),
    )
}

fn combat_skill(name: &str) -> CombatSkill {
    CombatSkill::new(
        name,
        format!("{name}描述"),
        vec!["一段伤害|{param1:F1P}".to_owned()],
        (1..=15)
            .map(|level| ScalingLevel::new(level, vec![f64::from(level), 2.0]))
            .collect(),
    )
}

fn skill_depot() -> SkillDepot {
    SkillDepot {
        normal_attack: combat_skill("普通攻击"),
        elemental_skill: combat_skill("元素战技"),
        elemental_burst: combat_skill("元素爆发"),
        passives: vec![
            PassiveTalent::new("固有天赋一", "固有天赋一描述"),
            PassiveTalent::new("固有天赋二", "固有天赋二描述"),
        ],
        constellations: (1..=6)
            .map(|level| {
                Constellation::new(level, format!("命座{level}"), format!("命座{level}描述"))
            })
            .collect(),
        talent_costs: vec![
            TalentCost::new(2, vec![MaterialCost::new(material_key("Mora"), 12_500)]),
            TalentCost::new(3, vec![MaterialCost::new(material_key("Mora"), 17_500)]),
        ],
    }
}

fn hutao() -> Character {
    Character {
        id: InternalId::new(10_000_046),
        key: character_key("HuTao"),
        name: "胡桃".to_owned(),
        title: "雪霁梅香".to_owned(),
        description: "往生堂第七十七代堂主。".to_owned(),
        rarity: Rarity::Five,
        element: Some(Element::Pyro),
        weapon_type: WeaponType::Polearm,
        region: "璃月".to_owned(),
        affiliation: "往生堂".to_owned(),
        constellation: "引蝶座".to_owned(),
        birthday: Some("7/15".to_owned()),
        ascension_costs: vec![AscensionCost::new(
            1,
            vec![MaterialCost::new(material_key("Mora"), 20_000)],
        )],
        base_stats: Some(CharacterBaseStats::new(1_000.0, 100.0, 50.0, 0.05, 0.5)),
        ascension_stats: (1..=6)
            .map(|phase| {
                let index = usize::from(phase) - 1;
                CharacterAscension::new(
                    phase,
                    [40, 50, 60, 70, 80, 90][index],
                    [100.0, 200.0, 300.0, 400.0, 500.0, 600.0][index],
                    [10.0, 20.0, 30.0, 40.0, 50.0, 60.0][index],
                    [5.0, 10.0, 15.0, 20.0, 25.0, 30.0][index],
                    [0.1, 0.2, 0.3, 0.4, 0.5, 0.6][index],
                )
            })
            .collect(),
        specialized_stat: Some(StatKey::CritDamage),
        icon: icon("UI_AvatarIcon_Hutao"),
        side_icon: SideIcon {
            side_icon_name: "UI_AvatarIcon_Side_Hutao".to_owned(),
            side_icon_url: Some("https://assets.example.invalid/side-hutao.png".to_owned()),
        },
        gacha_icon_name: "UI_Gacha_AvatarImg_Hutao".to_owned(),
        skill_depots: CharacterDepots::Single(Box::new(skill_depot())),
    }
}

fn traveler_depot(element: Element) -> TravelerDepot {
    TravelerDepot::new(
        element,
        character_key(element.traveler_good_key()),
        TravelerGrowthKey::for_element(element),
        skill_depot(),
    )
}

fn traveler_depots() -> TravelerDepots {
    let depots = [
        Element::Pyro,
        Element::Hydro,
        Element::Anemo,
        Element::Cryo,
        Element::Geo,
        Element::Electro,
        Element::Dendro,
    ]
    .map(traveler_depot);
    TravelerDepots::new(character_key(TRAVELER_LOADOUT_KEY), depots)
        .expect("sample traveler depots are valid")
}

fn traveler() -> Character {
    Character {
        id: TRAVELER_AETHER_ID,
        key: character_key(TRAVELER_LOADOUT_KEY),
        name: "空".to_owned(),
        title: String::new(),
        description: "从世界之外漂流而来的旅行者。".to_owned(),
        rarity: Rarity::Five,
        element: None,
        weapon_type: WeaponType::Sword,
        region: String::new(),
        affiliation: String::new(),
        constellation: "旅人座".to_owned(),
        birthday: None,
        ascension_costs: vec![AscensionCost::new(
            1,
            vec![MaterialCost::new(material_key("Mora"), 20_000)],
        )],
        base_stats: Some(CharacterBaseStats::new(912.0, 90.0, 57.0, 0.05, 0.5)),
        ascension_stats: (1..=6)
            .map(|phase| {
                let index = usize::from(phase) - 1;
                CharacterAscension::new(
                    phase,
                    [40, 50, 60, 70, 80, 90][index],
                    [80.0, 160.0, 240.0, 320.0, 400.0, 480.0][index],
                    [8.0, 16.0, 24.0, 32.0, 40.0, 48.0][index],
                    [4.0, 8.0, 12.0, 16.0, 20.0, 24.0][index],
                    [0.1, 0.2, 0.3, 0.4, 0.5, 0.6][index],
                )
            })
            .collect(),
        specialized_stat: Some(StatKey::HpPercent),
        icon: icon("UI_AvatarIcon_PlayerBoy"),
        side_icon: SideIcon {
            side_icon_name: "UI_AvatarIcon_Side_PlayerBoy".to_owned(),
            side_icon_url: None,
        },
        gacha_icon_name: "UI_Gacha_AvatarImg_PlayerBoy".to_owned(),
        skill_depots: CharacterDepots::Traveler(Box::new(traveler_depots())),
    }
}

fn weapon() -> Weapon {
    Weapon {
        id: InternalId::new(11_501),
        key: weapon_key("StaffOfHoma"),
        name: "护摩之杖".to_owned(),
        description: "也许能点燃长夜的长枪。".to_owned(),
        weapon_type: WeaponType::Polearm,
        rarity: Rarity::Five,
        base_attack: 46.0,
        secondary_stat: Some(StatKey::CritDamage),
        base_secondary_stat: Some(0.144),
        secondary_stat_text: Some("14.4%".to_owned()),
        attack_curve: Some("GROW_CURVE_ATTACK_301".to_owned()),
        secondary_curve: Some("GROW_CURVE_CRITICAL_301".to_owned()),
        passive_name: "无羁的朱赤之蝶".to_owned(),
        refinements: (1..=5)
            .map(|rank| {
                RefinementPassive::new(rank, format!("精炼{rank}阶段"), vec![format!("{rank}0%")])
            })
            .collect(),
        ascension_costs: vec![AscensionCost::new(
            1,
            vec![MaterialCost::new(material_key("Mora"), 10_000)],
        )],
        ascension_stats: (1..=6)
            .map(|phase| {
                let index = usize::from(phase) - 1;
                WeaponAscension::new(
                    phase,
                    [40, 50, 60, 70, 80, 90][index],
                    [31.1, 62.2, 93.4, 124.5, 155.6, 186.7][index],
                    0.0,
                )
            })
            .collect(),
        icon: icon("UI_EquipIcon_Pole_Homa"),
        ascension_icon: AscensionIcon {
            ascension_icon_name: "UI_EquipIcon_Pole_Homa_Awaken".to_owned(),
            ascension_icon_url: Some("https://assets.example.invalid/homa-awaken.png".to_owned()),
        },
    }
}

fn artifact_piece(name: &str) -> ArtifactPiece {
    ArtifactPiece::new(name, format!("{name}描述"))
}

fn artifact_set() -> ArtifactSet {
    ArtifactSet {
        id: InternalId::new(15_006),
        key: artifact_key("CrimsonWitchOfFlames"),
        name: "炽烈的炎之魔女".to_owned(),
        rarities: vec![Rarity::Four, Rarity::Five],
        one_piece_effect: None,
        two_piece_effect: Some("火元素伤害提高15%。".to_owned()),
        four_piece_effect: Some("超载、燃烧、烈绽放反应造成的伤害提升40%。".to_owned()),
        slots: Vec::from(ArtifactPieces::SLOTS),
        pieces: ArtifactPieces {
            flower: artifact_piece("魔女的炎之花"),
            plume: artifact_piece("魔女常燃之羽"),
            sands: artifact_piece("魔女破灭之时"),
            goblet: artifact_piece("魔女的心之火"),
            circlet: artifact_piece("焦灼的魔女帽"),
        },
        icon: icon("UI_RelicIcon_15006_4"),
        slot_icons: ArtifactSlotIcons {
            flower_icon_name: "UI_RelicIcon_15006_4".to_owned(),
            flower_icon_url: Some("https://assets.example.invalid/15006-flower.png".to_owned()),
            plume_icon_name: "UI_RelicIcon_15006_2".to_owned(),
            plume_icon_url: None,
            sands_icon_name: "UI_RelicIcon_15006_5".to_owned(),
            sands_icon_url: None,
            goblet_icon_name: "UI_RelicIcon_15006_1".to_owned(),
            goblet_icon_url: None,
            circlet_icon_name: "UI_RelicIcon_15006_3".to_owned(),
            circlet_icon_url: None,
        },
    }
}

fn material() -> Material {
    Material {
        id: InternalId::new(100_025),
        key: material_key("SilkFlower"),
        name: "霓裳花".to_owned(),
        rarity: Rarity::Two,
        category: MaterialCategory::AvatarMaterial,
        category_text: "角色培养素材".to_owned(),
        description: "霓裳花描述".to_owned(),
        sources: vec!["璃月港附近采集".to_owned()],
        drop_domain: Some(ItemRef::new(InternalId::new(4_676), "炼武秘境：祷颂")),
        days_of_week: vec!["周二".to_owned(), "周五".to_owned()],
        icon: icon("UI_ItemIcon_100025"),
    }
}

fn mora() -> Material {
    Material {
        id: InternalId::new(202),
        key: material_key("Mora"),
        name: "摩拉".to_owned(),
        rarity: Rarity::Three,
        category: MaterialCategory::Consumable,
        category_text: "货币".to_owned(),
        description: "摩拉描述".to_owned(),
        sources: vec!["冒险奖励".to_owned()],
        drop_domain: None,
        days_of_week: Vec::new(),
        icon: icon("UI_ItemIcon_202"),
    }
}

fn domain() -> Domain {
    Domain {
        id: InternalId::new(5_200),
        name: "祝圣秘境：椛狩 I".to_owned(),
        domain_type: DomainType::Artifact,
        region: "稻妻".to_owned(),
        entrance: "椛染之庭".to_owned(),
        description: "秘境描述".to_owned(),
        recommended_level: 59,
        recommended_elements: vec![Element::Pyro, Element::Cryo],
        unlock_rank: 30,
        days_of_week: vec!["周二".to_owned()],
        disorder: vec!["炎祝".to_owned()],
        rewards: vec![RewardPreview::new(
            ItemRef::new(InternalId::new(400_178), "追忆之注连"),
            Some(Rarity::Four),
            Some(1.0),
        )],
        monsters: vec![MonsterSpawn::new(InternalId::new(21_010_701), "冲锋丘丘人")],
        icon: icon("UI_ChapterIcon_Chapter_1"),
    }
}

fn enemy() -> Enemy {
    Enemy {
        id: InternalId::new(22_020_201),
        monster_id: InternalId::new(22_020_201),
        name: "深渊使徒·霜落".to_owned(),
        special_names: vec!["深渊使徒·梵因弗烈".to_owned()],
        enemy_type: EnemyType::Elite,
        monster_type: MonsterType::Ordinary,
        category: "深渊".to_owned(),
        description: "敌人描述".to_owned(),
        investigation: "调查说明".to_owned(),
        rewards: vec![RewardPreview::new(
            ItemRef::new(InternalId::new(112_018), "夤夜刻像"),
            None,
            Some(0.14),
        )],
        icon: icon("UI_MonsterIcon_AbyssHerald"),
    }
}

fn achievement() -> Achievement {
    Achievement {
        id: InternalId::new(860_001),
        name: "异邦人与异邦人".to_owned(),
        title: "异邦人与异邦人".to_owned(),
        description: "成就描述".to_owned(),
        group: InternalId::new(18),
        version: "1.5".to_owned(),
        reward: 10,
        hidden: false,
        commission: true,
        stage: AchievementStage::new(860_001, 1, 1),
        stage_ids: vec![860_001, 860_002],
        sort_order: 1_669,
        icon: icon("UI_AchievementIcon"),
    }
}

fn achievement_group() -> AchievementGroup {
    AchievementGroup {
        id: InternalId::new(18),
        name: "世外洞天·第一辑".to_owned(),
        sort_order: 39,
        reward: Some(ItemRef::new(InternalId::new(210_072), "成就·壶歌")),
        icon: icon("UI_AchievementGroupIcon"),
    }
}

fn food() -> Food {
    Food {
        id: InternalId::new(2_308),
        name: "阿如拌饭".to_owned(),
        rarity: Rarity::Two,
        food_type: FoodType::Normal,
        filter: FoodFilter::Functional,
        filter_text: "冒险类料理".to_owned(),
        effect: "恢复40-60点体力。".to_owned(),
        description: "食物描述".to_owned(),
        variants: Some(FoodVariants::new(
            FoodVariant::new("恢复40点体力。", "一般描述"),
            FoodVariant::new("恢复50点体力。", "正常描述"),
            FoodVariant::new("恢复60点体力。", "美味描述"),
        )),
        base_dish: None,
        character: None,
        ingredients: vec![ItemStack::new(
            ItemRef::new(InternalId::new(100_092), "稻米"),
            3,
        )],
        icon: icon("UI_ItemIcon_2308"),
    }
}

fn specialty_food() -> Food {
    Food {
        id: InternalId::new(10_000_022),
        name: "真·风神杂烩菜".to_owned(),
        rarity: Rarity::Three,
        food_type: FoodType::Specialty,
        filter: FoodFilter::Functional,
        filter_text: "冒险类料理".to_owned(),
        effect: "滑翔与冲刺消耗降低25%。".to_owned(),
        description: "特色料理描述".to_owned(),
        variants: None,
        base_dish: Some(ItemRef::new(InternalId::new(3_009), "风神杂烩菜")),
        character: Some(ItemRef::new(InternalId::new(10_000_022), "温迪")),
        ingredients: vec![ItemStack::new(
            ItemRef::new(InternalId::new(100_013), "胡萝卜"),
            4,
        )],
        icon: icon("UI_ItemIcon_108"),
    }
}

fn craft() -> Craft {
    Craft {
        id: InternalId::new(30_007),
        name: "蓝色染料".to_owned(),
        filter: "摆设制作材料".to_owned(),
        sort_order: 170_060,
        unlock_rank: 28,
        result_count: 1,
        mora_cost: 0,
        recipe: vec![ItemStack::new(
            ItemRef::new(InternalId::new(100_016), "薄荷"),
            1,
        )],
        alternative_recipes: vec![vec![ItemStack::new(
            ItemRef::new(InternalId::new(100_021), "钩钩果"),
            1,
        )]],
        icon: icon("UI_ItemIcon_30007"),
    }
}

fn catalog() -> EntityCatalog {
    EntityCatalog {
        characters: vec![hutao(), traveler()],
        weapons: vec![weapon()],
        artifact_sets: vec![artifact_set()],
        materials: vec![material(), mora()],
        domains: vec![domain()],
        enemies: vec![enemy()],
        achievements: vec![achievement()],
        achievement_groups: vec![achievement_group()],
        foods: vec![food(), specialty_food()],
        crafts: vec![craft()],
        growth_table: None,
    }
}

fn round_trip<T>(value: &T)
where
    T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let text = serde_json::to_string(value).expect("entity serializes");
    let parsed: T = serde_json::from_str(&text).expect("entity deserializes");
    assert_eq!(&parsed, value);
}

#[test]
fn normal_character_round_trips_with_typed_icons_and_scaling() {
    let hutao = hutao();
    round_trip(&hutao);

    assert!(!hutao.is_traveler());
    assert_eq!(hutao.loadout_key().as_str(), "HuTao");
    assert_eq!(hutao.skill_depots().len(), 1);
    assert_eq!(hutao.skill_names().len(), 5);
    assert_eq!(hutao.constellation_names().len(), 6);
    assert_eq!(hutao.ascension_costs[0].phase, 1);

    let value = serde_json::to_value(&hutao).expect("character serializes to a value");
    let object = value.as_object().expect("character is an object");
    assert_eq!(object["iconName"], "UI_AvatarIcon_Hutao");
    assert_eq!(
        object["iconUrl"],
        "https://assets.example.invalid/UI_AvatarIcon_Hutao.png"
    );
    assert_eq!(object["sideIconName"], "UI_AvatarIcon_Side_Hutao");
    assert_eq!(
        object["sideIconUrl"],
        "https://assets.example.invalid/side-hutao.png"
    );
    assert_eq!(object["gachaIconName"], "UI_Gacha_AvatarImg_Hutao");
    assert_eq!(
        object["skillDepots"]["depot"]["normalAttack"]["iconName"],
        ""
    );

    let depot = hutao.skill_depots()[0];
    assert_eq!(depot.normal_attack.scaling.len(), 15);
    assert_eq!(depot.normal_attack.scaling[0].level, 1);
    assert_eq!(depot.normal_attack.scaling[14].level, 15);
    assert_eq!(depot.elemental_skill.labels.len(), 1);
}

#[test]
fn traveler_keeps_seven_elements_and_three_key_families() {
    let traveler = traveler();
    round_trip(&traveler);

    assert!(traveler.is_traveler());
    assert_eq!(traveler.id, TRAVELER_AETHER_ID);
    assert_eq!(traveler.loadout_key().as_str(), TRAVELER_LOADOUT_KEY);

    let depots = match &traveler.skill_depots {
        CharacterDepots::Traveler(depots) => depots,
        CharacterDepots::Single(_) => panic!("sample traveler must hold seven depots"),
    };
    assert_eq!(depots.skill_depots.len(), 7);
    assert_eq!(
        depots.elements(),
        vec![
            Element::Pyro,
            Element::Hydro,
            Element::Anemo,
            Element::Cryo,
            Element::Geo,
            Element::Electro,
            Element::Dendro,
        ]
    );

    let growth_keys: Vec<&str> = depots
        .skill_depots
        .iter()
        .map(|depot| depot.growth_key.as_key())
        .collect();
    assert_eq!(
        growth_keys,
        vec![
            "traveler-702",
            "traveler-703",
            "traveler-704",
            "traveler-705",
            "traveler-706",
            "traveler-707",
            "traveler-708",
        ]
    );

    let good_keys: Vec<&str> = depots
        .skill_depots
        .iter()
        .map(|depot| depot.good_key.as_str())
        .collect();
    assert_eq!(
        good_keys,
        vec![
            "TravelerPyro",
            "TravelerHydro",
            "TravelerAnemo",
            "TravelerCryo",
            "TravelerGeo",
            "TravelerElectro",
            "TravelerDendro",
        ]
    );
    assert_eq!(traveler.good_key_aliases().len(), 7);
    assert_eq!(traveler.skill_depots().len(), 7);
    assert_eq!(traveler.skill_names().len(), 35);
    assert_eq!(traveler.constellation_names().len(), 42);
}

#[test]
fn traveler_validation_rejects_duplicate_elements_and_mismatched_keys() {
    let duplicate = [
        traveler_depot(Element::Anemo),
        traveler_depot(Element::Anemo),
        traveler_depot(Element::Cryo),
        traveler_depot(Element::Geo),
        traveler_depot(Element::Electro),
        traveler_depot(Element::Dendro),
        traveler_depot(Element::Pyro),
    ];
    match TravelerDepots::new(character_key(TRAVELER_LOADOUT_KEY), duplicate) {
        Ok(depots) => panic!(
            "expected a duplicate element, built {:?}",
            depots.elements()
        ),
        Err(DataError::UnknownEnumValue { kind, value }) => {
            assert_eq!(kind, "TravelerElement");
            assert_eq!(value, "Anemo");
        }
        Err(other) => panic!("expected an unknown Traveler element, got {other}"),
    }

    let mismatched = [
        TravelerDepot::new(
            Element::Anemo,
            character_key("TravelerAnemo"),
            TravelerGrowthKey::Pyro,
            skill_depot(),
        ),
        traveler_depot(Element::Hydro),
        traveler_depot(Element::Cryo),
        traveler_depot(Element::Geo),
        traveler_depot(Element::Electro),
        traveler_depot(Element::Dendro),
        traveler_depot(Element::Pyro),
    ];
    match TravelerDepots::new(character_key(TRAVELER_LOADOUT_KEY), mismatched) {
        Ok(_) => panic!("expected a mismatched growth key to be rejected"),
        Err(DataError::UnknownEnumValue { kind, value }) => {
            assert_eq!(kind, "TravelerGrowthKey");
            assert_eq!(value, "traveler-702");
        }
        Err(other) => panic!("expected an unknown Traveler growth key, got {other}"),
    }

    let valid = traveler_depots();
    match TravelerDepots::new(character_key("HuTao"), valid.skill_depots) {
        Ok(_) => panic!("expected a foreign loadout key to be rejected"),
        Err(DataError::UnknownEnumValue { kind, value }) => {
            assert_eq!(kind, "TravelerLoadoutKey");
            assert_eq!(value, "HuTao");
        }
        Err(other) => panic!("expected an unknown Traveler loadout key, got {other}"),
    }

    let mut foreign_id = traveler();
    foreign_id.id = InternalId::new(10_000_046);
    match foreign_id.validate() {
        Ok(()) => panic!("expected a foreign Traveler ID to be rejected"),
        Err(DataError::UnknownEnumValue { kind, value }) => {
            assert_eq!(kind, "TravelerId");
            assert_eq!(value, "10000046");
        }
        Err(other) => panic!("expected an unknown Traveler ID, got {other}"),
    }
}

#[test]
fn weapon_round_trips_with_refinements_and_ascension_icon() {
    let weapon = weapon();
    round_trip(&weapon);

    assert_eq!(weapon.rarity, Rarity::Five);
    assert_eq!(weapon.refinements.len(), 5);
    assert_eq!(weapon.refinements[4].rank, 5);
    assert_eq!(weapon.secondary_stat, Some(StatKey::CritDamage));

    let value = serde_json::to_value(&weapon).expect("weapon serializes to a value");
    let object = value.as_object().expect("weapon is an object");
    assert_eq!(object["iconName"], "UI_EquipIcon_Pole_Homa");
    assert_eq!(object["ascensionIconName"], "UI_EquipIcon_Pole_Homa_Awaken");
    assert_eq!(
        object["ascensionIconUrl"],
        "https://assets.example.invalid/homa-awaken.png"
    );
}

#[test]
fn character_and_weapon_validation_rejects_bad_growth_data() {
    let mut character = hutao();
    character.base_stats = Some(CharacterBaseStats::new(-1.0, 100.0, 50.0, 0.05, 0.5));
    assert!(matches!(
        character.validate(),
        Err(DataError::InvalidTable {
            table: "character.baseStats",
            ..
        })
    ));

    let mut character = hutao();
    character.ascension_stats[1].phase = 1;
    assert!(matches!(
        character.validate(),
        Err(DataError::InvalidTable {
            table: "character.ascensionStats",
            ..
        })
    ));

    let mut weapon = weapon();
    weapon.refinements[1].rank = 1;
    assert!(matches!(
        weapon.validate(),
        Err(DataError::UnknownEnumValue {
            kind: "RefinementRank",
            ..
        })
    ));

    let mut weapon = self::weapon();
    weapon.ascension_stats[1].phase = 3;
    assert!(matches!(
        weapon.validate(),
        Err(DataError::InvalidTable {
            table: "weapon.ascensionStats",
            ..
        })
    ));
}

#[test]
fn artifact_set_round_trips_with_five_slots_and_effects() {
    let set = artifact_set();
    round_trip(&set);

    assert_eq!(set.slots, Vec::from(ArtifactPieces::SLOTS));
    assert_eq!(set.slots.len(), 5);
    assert_eq!(set.two_piece_effect.as_deref(), Some("火元素伤害提高15%。"));
    assert!(set.four_piece_effect.is_some());

    let value = serde_json::to_value(&set).expect("artifact set serializes to a value");
    let object = value.as_object().expect("artifact set is an object");
    for field in [
        "flowerIconName",
        "plumeIconName",
        "sandsIconName",
        "gobletIconName",
        "circletIconName",
        "flowerIconUrl",
    ] {
        assert!(object.contains_key(field), "missing `{field}`");
    }
    assert_eq!(object["flowerIconName"], "UI_RelicIcon_15006_4");
}

#[test]
fn material_round_trips_with_category_rarity_and_sources() {
    let material = material();
    round_trip(&material);

    assert_eq!(material.category, MaterialCategory::AvatarMaterial);
    assert_eq!(material.rarity, Rarity::Two);
    assert_eq!(material.sources.len(), 1);
    assert!(material.drop_domain.is_some());
}

#[test]
fn domain_round_trips_with_rewards_and_monsters() {
    let domain = domain();
    round_trip(&domain);

    assert_eq!(domain.domain_type, DomainType::Artifact);
    assert_eq!(
        domain.recommended_elements,
        vec![Element::Pyro, Element::Cryo]
    );
    assert_eq!(domain.monsters[0].id, InternalId::new(21_010_701));
    assert_eq!(domain.rewards[0].amount, Some(1.0));
}

#[test]
fn enemy_round_trips_with_typed_family_and_rewards() {
    let enemy = enemy();
    round_trip(&enemy);

    assert_eq!(enemy.enemy_type, EnemyType::Elite);
    assert_eq!(enemy.monster_type, MonsterType::Ordinary);
    assert_eq!(enemy.rewards[0].amount, Some(0.14));
}

#[test]
fn achievement_and_group_round_trip() {
    let achievement = achievement();
    round_trip(&achievement);
    assert_eq!(achievement.stage_ids, vec![860_001, 860_002]);
    assert_eq!(achievement.stage.number, 1);
    assert!(achievement.commission);
    let legacy = serde_json::from_value::<Achievement>(serde_json::json!({
        "id": 860_001,
        "name": "旧数据",
        "title": "旧数据",
        "description": "",
        "group": 18,
        "version": "1.0",
        "reward": 5,
        "hidden": false,
        "stage": { "firstId": 860_001, "number": 1, "target": 1 },
        "stageIds": [860_001],
        "sortOrder": 1,
        "iconName": "",
        "iconUrl": null
    }))
    .expect_err("legacy achievement without commission must be rejected");
    assert!(legacy.to_string().contains("commission"), "{legacy}");

    let group = achievement_group();
    round_trip(&group);
    assert_eq!(
        group.reward.as_ref().map(|reward| reward.id.get()),
        Some(210_072)
    );
}

#[test]
fn catalog_rejects_achievements_without_any_commission_flag() {
    let mut catalog = catalog();
    catalog
        .validate_achievement_commissions()
        .expect("sample catalog carries commission metadata");
    catalog.achievements[0].commission = false;
    let error = catalog
        .validate_achievement_commissions()
        .expect_err("all-false commission metadata must fail capability validation");
    assert!(error.to_string().contains("commission"), "{error}");
}

#[test]
fn food_round_trips_for_standard_and_specialty_dishes() {
    let standard = food();
    round_trip(&standard);
    assert!(standard.variants.is_some());
    assert_eq!(standard.food_type, FoodType::Normal);

    let specialty = specialty_food();
    round_trip(&specialty);
    assert!(specialty.variants.is_none());
    assert!(specialty.base_dish.is_some());
    assert!(specialty.character.is_some());
    assert_eq!(specialty.food_type, FoodType::Specialty);
}

#[test]
fn craft_round_trips_with_alternative_recipes() {
    let craft = craft();
    round_trip(&craft);

    assert_eq!(craft.recipe.len(), 1);
    assert_eq!(craft.alternative_recipes.len(), 1);
    assert_eq!(craft.alternative_recipes[0][0].item.name, "钩钩果");
}

#[test]
fn catalog_round_trips_and_projects_into_the_runtime_index() {
    let catalog = catalog();
    round_trip(&catalog);
    catalog.validate().expect("sample catalog is valid");

    let source = catalog
        .to_index_source()
        .expect("sample catalog projects into the index");
    assert_eq!(source.characters.len(), 2);
    assert_eq!(source.weapons.len(), 1);
    assert_eq!(source.artifact_sets.len(), 1);
    assert_eq!(source.materials.len(), 2);
    assert_eq!(source.achievements.len(), 1);
    assert_eq!(source.material_usages.len(), 19);
    assert_eq!(source.search_terms.len(), 6);

    let traveler_record = source
        .characters
        .iter()
        .find(|record| record.name == "空")
        .expect("traveler record is projected");
    assert_eq!(traveler_record.key.as_str(), TRAVELER_LOADOUT_KEY);
    assert_eq!(traveler_record.aliases.len(), 7);
    assert!(traveler_record.skill_names.contains(&"元素爆发".to_owned()));

    let index = GameDataIndex::build(&source).expect("projected index builds");
    assert_eq!(
        index
            .resolve_character_key("TravelerAnemo")
            .expect("TravelerAnemo is a registered alias")
            .as_str(),
        "TravelerAnemo"
    );
    assert_eq!(
        index.character_id(&character_key("TravelerDendro")),
        Some(TRAVELER_AETHER_ID)
    );
    assert_eq!(
        index
            .character_key(TRAVELER_AETHER_ID)
            .map(CharacterKey::as_str),
        Some(TRAVELER_LOADOUT_KEY)
    );
    assert_eq!(
        index.search_zh("胡桃"),
        vec![EntityRef::new(
            EntityKind::Character,
            InternalId::new(10_000_046)
        )]
    );
    assert_eq!(
        index.search_zh("祝圣秘境"),
        vec![EntityRef::new(EntityKind::Domain, InternalId::new(5_200))]
    );
    assert_eq!(
        index.search_zh("深渊使徒"),
        vec![EntityRef::new(
            EntityKind::Enemy,
            InternalId::new(22_020_201)
        )]
    );
    assert_eq!(
        index.search_zh("世外洞天"),
        vec![EntityRef::new(
            EntityKind::AchievementGroup,
            InternalId::new(18)
        )]
    );
    assert_eq!(
        index.achievement_for_stage(860_002),
        Some(InternalId::new(860_001))
    );

    let mora = material_key("Mora");
    let consumers = index
        .material_consumers(&mora)
        .expect("Mora consumers are indexed");
    assert!(consumers.contains(&MaterialConsumer::new(
        EntityRef::new(EntityKind::Character, TRAVELER_AETHER_ID),
        MaterialUsage::CharacterAscension,
    )));
    assert!(consumers.contains(&MaterialConsumer::new(
        EntityRef::new(EntityKind::Weapon, InternalId::new(11_501)),
        MaterialUsage::WeaponAscension,
    )));

    let converted = IndexSource::try_from(&catalog).expect("TryFrom adapter works");
    assert_eq!(converted.characters.len(), 2);
    assert_eq!(
        catalog
            .build_index()
            .expect("catalog builds an index")
            .character_id(&character_key("TravelerGeo")),
        Some(TRAVELER_AETHER_ID)
    );
}

#[test]
fn catalog_body_round_trips_through_the_versioned_container() {
    let pack = GamePack::new(
        DocumentMeta {
            game_version: "7.2".to_owned(),
            source_revision: "8e5badd60b5d894284ccc927a56c9683529d2592".to_owned(),
            generated_at: "2026-12-04T00:00:00Z".to_owned(),
        },
        catalog(),
    );
    let bytes = pack.to_bytes().expect("pack serializes");
    let parsed = GamePack::<EntityCatalog>::from_bytes(&bytes).expect("pack parses");
    assert_eq!(parsed.body(), &catalog());
    assert_eq!(parsed.meta().game_version, "7.2");

    let deflated = pack.to_deflated_bytes().expect("pack deflates");
    let inflated = GamePack::<EntityCatalog>::from_deflated_bytes(&deflated)
        .expect("pack inflates and parses");
    assert_eq!(inflated.body(), &catalog());
}

#[test]
fn unknown_enums_and_missing_fields_use_existing_error_variants() {
    match Element::from_key("Void") {
        Ok(element) => panic!("expected an unknown element, parsed {element}"),
        Err(DataError::UnknownEnumValue { kind, value }) => {
            assert_eq!(kind, "Element");
            assert_eq!(value, "Void");
        }
        Err(other) => panic!("expected UnknownEnumValue, got {other}"),
    }
    match WeaponType::from_key("Axe") {
        Ok(weapon_type) => panic!("expected an unknown weapon type, parsed {weapon_type}"),
        Err(DataError::UnknownEnumValue { kind, value }) => {
            assert_eq!(kind, "WeaponType");
            assert_eq!(value, "Axe");
        }
        Err(other) => panic!("expected UnknownEnumValue, got {other}"),
    }
    match Rarity::from_value(6) {
        Ok(rarity) => panic!("expected an unknown rarity, parsed {rarity:?}"),
        Err(DataError::UnknownEnumValue { kind, value }) => {
            assert_eq!(kind, "Rarity");
            assert_eq!(value, "6");
        }
        Err(other) => panic!("expected UnknownEnumValue, got {other}"),
    }

    assert!(serde_json::from_str::<Element>("\"Void\"").is_err());
    assert!(serde_json::from_str::<Rarity>("6").is_err());

    let missing = serde_json::from_str::<Character>(r#"{"id":10000046,"key":"HuTao"}"#)
        .expect_err("a character without a name must fail");
    match DataError::from_json(missing) {
        DataError::MissingField { field } => assert_eq!(field, "name"),
        other => panic!("expected MissingField, got {other}"),
    }
}

#[test]
fn rarity_round_trips_every_variant() {
    for rarity in Rarity::ALL {
        let text = serde_json::to_string(rarity).expect("rarity serializes");
        let parsed: Rarity = serde_json::from_str(&text).expect("rarity deserializes");
        assert_eq!(&parsed, rarity);
        assert_eq!(u8::from(*rarity), rarity.value());
    }
}

#[test]
fn enum_wire_values_round_trip() {
    for element in Element::ALL {
        let text = serde_json::to_string(element).expect("element serializes");
        let parsed: Element = serde_json::from_str(&text).expect("element deserializes");
        assert_eq!(&parsed, element);
        assert_eq!(
            Element::from_key(element.as_key()).expect("element parses"),
            *element
        );
    }
    for category in MaterialCategory::ALL {
        let text = serde_json::to_string(category).expect("category serializes");
        let parsed: MaterialCategory = serde_json::from_str(&text).expect("category deserializes");
        assert_eq!(&parsed, category);
    }
    for growth in TravelerGrowthKey::ALL {
        let text = serde_json::to_string(growth).expect("growth key serializes");
        let parsed: TravelerGrowthKey =
            serde_json::from_str(&text).expect("growth key deserializes");
        assert_eq!(&parsed, growth);
    }
}

#[test]
fn catalog_carries_the_optional_growth_table_through_the_container() {
    let growth = crate::growth::GrowthTable::baseline()
        .expect("embedded growth baseline parses")
        .clone();
    let mut catalog = catalog();
    catalog.growth_table = Some(growth);
    catalog.validate().expect("catalog with growth validates");

    let meta = DocumentMeta {
        game_version: "7.2".to_owned(),
        source_revision: "growth-test".to_owned(),
        generated_at: "2026-12-11T00:00:00Z".to_owned(),
    };
    let pack = GamePack::new(meta, catalog);
    let bytes = pack.to_bytes().expect("pack with growth serializes");
    let parsed: GamePack<EntityCatalog> = GamePack::from_bytes(&bytes).expect("pack parses");
    assert_eq!(parsed, pack);
    assert!(parsed.body().growth_table.is_some());
}
