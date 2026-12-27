use super::*;
use crate::entities::{
    AscensionCost, Character, CharacterBaseStats, CharacterDepots, CombatSkill, Constellation,
    Element, Icon, MaterialCost, PassiveTalent, ScalingLevel, SideIcon, TalentCost, WeaponType,
};
use crate::error::DataError;
use crate::keys::{CharacterKey, InternalId, WeaponKey};

fn baseline() -> &'static GrowthTable {
    GrowthTable::baseline().expect("embedded growth baseline parses")
}

fn key(raw: &str) -> MaterialKey {
    MaterialKey::from_key(raw).expect("sample material key")
}

fn character_key(raw: &str) -> CharacterKey {
    CharacterKey::from_key(raw).expect("sample character key")
}

fn weapon_key(raw: &str) -> WeaponKey {
    WeaponKey::from_key(raw).expect("sample weapon key")
}

fn combat_skill(name: &str) -> CombatSkill {
    CombatSkill::new(
        name,
        format!("{name}描述"),
        vec![
            "一段伤害|{param1:F1P}".to_owned(),
            "第二段|{param2:P}".to_owned(),
            "计数|{param3:I}*2".to_owned(),
        ],
        (1..=15)
            .map(|level| {
                ScalingLevel::new(
                    level,
                    vec![
                        f64::from(level),
                        f64::from(level) + 0.5,
                        f64::from(level) + 2.6,
                    ],
                )
            })
            .collect(),
    )
}

fn depot() -> SkillDepot {
    SkillDepot {
        normal_attack: combat_skill("普通攻击"),
        elemental_skill: combat_skill("元素战技"),
        elemental_burst: combat_skill("元素爆发"),
        passives: vec![PassiveTalent::new("固有天赋", "固有天赋描述")],
        constellations: (1..=6)
            .map(|level| {
                Constellation::new(level, format!("命座{level}"), format!("命座{level}描述"))
            })
            .collect(),
        talent_costs: (2..=TALENT_MAX_MATERIAL_LEVEL)
            .map(|level| TalentCost::new(level, vec![MaterialCost::new(key("TalentMat"), 1)]))
            .collect(),
    }
}

fn character() -> Character {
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
        ascension_costs: (1..=6)
            .map(|phase| {
                AscensionCost::new(
                    phase,
                    vec![
                        MaterialCost::new(key("AscensionMat"), 1),
                        MaterialCost::new(key("Mora"), 10),
                    ],
                )
            })
            .collect(),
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
        icon: Icon::new("UI_AvatarIcon_Hutao", None),
        side_icon: SideIcon {
            side_icon_name: "UI_AvatarIcon_Side_Hutao".to_owned(),
            side_icon_url: None,
        },
        gacha_icon_name: "UI_Gacha_AvatarImg_Hutao".to_owned(),
        skill_depots: CharacterDepots::Single(Box::new(depot())),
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
        base_attack: 45.9364,
        secondary_stat: Some(StatKey::CritDamage),
        base_secondary_stat: Some(0.144),
        secondary_stat_text: Some("14.4%".to_owned()),
        attack_curve: Some("GROW_CURVE_ATTACK_301".to_owned()),
        secondary_curve: Some("GROW_CURVE_CRITICAL_301".to_owned()),
        passive_name: "无羁的朱赤之蝶".to_owned(),
        refinements: (1..=5)
            .map(|rank| {
                RefinementPassive::new(
                    rank,
                    format!("精炼{rank}阶段"),
                    vec![format!("{}%", rank * 5)],
                )
            })
            .collect(),
        ascension_costs: (1..=6)
            .map(|phase| {
                AscensionCost::new(
                    phase,
                    vec![
                        MaterialCost::new(key("WeaponMat"), 1),
                        MaterialCost::new(key("Mora"), 10),
                    ],
                )
            })
            .collect(),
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
        icon: Icon::new("UI_EquipIcon_Pole_Homa", None),
        ascension_icon: crate::entities::AscensionIcon {
            ascension_icon_name: "UI_EquipIcon_Pole_Homa_Awaken".to_owned(),
            ascension_icon_url: None,
        },
    }
}

fn assert_close(left: f64, right: f64) {
    assert!(
        (left - right).abs() < 1e-9,
        "expected {left} to equal {right}"
    );
}

#[test]
fn character_stats_follow_level_curve_and_ascension_bonus() {
    let growth = baseline();
    let character = character();

    let level_one =
        character_stats(&character, growth, CharacterTrial::new(1, 0)).expect("level one stats");
    assert_close(level_one.hp, 1_000.0);
    assert_close(level_one.attack, 100.0);
    assert_close(level_one.defense, 50.0);
    assert_close(level_one.crit_rate, 0.05);
    assert_close(level_one.crit_damage, 0.5);
    assert_eq!(
        level_one.specialized,
        Some(StatValue {
            stat: StatKey::CritDamage,
            value: 0.0,
        })
    );

    let level_ninety = character_stats(&character, growth, CharacterTrial::new(90, 6))
        .expect("level ninety stats");
    assert_close(level_ninety.hp, 1_000.0 * 8.739 + 600.0);
    assert_close(level_ninety.attack, 100.0 * 8.739 + 60.0);
    assert_close(level_ninety.defense, 50.0 * 8.739 + 30.0);
    assert_eq!(
        level_ninety.specialized,
        Some(StatValue {
            stat: StatKey::CritDamage,
            value: 0.6,
        })
    );

    let level_ninety_five = character_stats(&character, growth, CharacterTrial::new(95, 6))
        .expect("level ninety-five stats");
    assert_close(level_ninety_five.hp, 1_000.0 * 9.195 + 600.0);
    assert_close(level_ninety_five.attack, 100.0 * 10.184 + 60.0);

    let level_one_hundred = character_stats(&character, growth, CharacterTrial::new(100, 6))
        .expect("level hundred stats");
    assert_close(level_one_hundred.hp, 10_252.0);
    assert_close(level_one_hundred.attack, 1_222.9);
    assert_close(level_one_hundred.defense, 512.6);
}

#[test]
fn character_stats_cover_every_level_from_one_to_one_hundred() {
    let growth = baseline();
    let character = character();
    for level in 1..=100 {
        let phase = match level {
            1..=20 => 0,
            21..=40 => 1,
            41..=50 => 2,
            51..=60 => 3,
            61..=70 => 4,
            71..=80 => 5,
            _ => 6,
        };
        let stats = character_stats(&character, growth, CharacterTrial::new(level, phase))
            .unwrap_or_else(|error| panic!("level {level} stats failed: {error}"));
        assert!(stats.hp.is_finite() && stats.hp > 0.0, "level {level} HP");
        assert!(
            stats.attack.is_finite() && stats.attack > 0.0,
            "level {level} attack"
        );
        assert!(
            stats.defense.is_finite() && stats.defense > 0.0,
            "level {level} defense"
        );
    }
}

#[test]
fn character_stats_reject_bad_progress_and_missing_data() {
    let growth = baseline();
    let mut character = character();

    assert!(matches!(
        character_stats(&character, growth, CharacterTrial::new(101, 6)),
        Err(DataError::LevelOutOfRange {
            table: "characterLevel",
            level: 101,
            min: 1,
            max: 100,
        })
    ));
    assert!(matches!(
        character_stats(&character, growth, CharacterTrial::new(100, 5)),
        Err(DataError::LevelOutOfRange {
            table: "characterPhase",
            level: 100,
            min: 70,
            max: 80,
        })
    ));
    assert!(matches!(
        character_stats(&character, growth, CharacterTrial::new(1, 7)),
        Err(DataError::LevelOutOfRange {
            table: "characterPhase",
            level: 7,
            min: 0,
            max: 6,
        })
    ));
    assert!(matches!(
        character_stats(&character, growth, CharacterTrial::new(1, 6)),
        Err(DataError::LevelOutOfRange {
            table: "characterPhase",
            level: 1,
            min: 80,
            max: 100,
        })
    ));

    character.base_stats = None;
    assert!(matches!(
        character_stats(&character, growth, CharacterTrial::new(1, 0)),
        Err(DataError::MissingField { field }) if field == "character.baseStats"
    ));

    let mut character = self::character();
    character.ascension_stats.clear();
    assert!(matches!(
        character_stats(&character, growth, CharacterTrial::new(40, 1)),
        Err(DataError::MissingTableEntry {
            table: "characterAscension",
            ..
        })
    ));
}

#[test]
fn character_cost_aggregates_ascension_talents_and_extra_levels() {
    let growth = baseline();
    let character = character();
    let depot = depot();
    let trial = CharacterTrial::new(100, 6).with_talents(TalentLevels::uniform(3));
    let cost = character_growth_cost(&character, growth, &depot, trial).expect("character cost");

    assert_eq!(cost.experience, 8_362_650);
    assert_eq!(cost.stella_fortuna, 3);
    assert_eq!(
        cost.stella_fortuna_material,
        crate::growth::MASTERLESS_STELLA_FORTUNA_ID
    );
    assert_eq!(
        cost.materials,
        vec![
            MaterialTotal {
                material: key("AscensionMat"),
                quantity: 6,
            },
            MaterialTotal {
                material: key("Mora"),
                quantity: 60,
            },
            MaterialTotal {
                material: key("TalentMat"),
                quantity: 6,
            },
        ]
    );

    let level_ninety_five =
        character_growth_cost(&character, growth, &depot, CharacterTrial::new(95, 6))
            .expect("level ninety-five cost");
    assert_eq!(level_ninety_five.stella_fortuna, 1);
    let level_ninety =
        character_growth_cost(&character, growth, &depot, CharacterTrial::new(90, 6))
            .expect("level ninety cost");
    assert_eq!(level_ninety.stella_fortuna, 0);
}

#[test]
fn character_cost_reports_missing_ascension_and_talent_steps() {
    let growth = baseline();
    let mut character = character();
    character.ascension_costs.retain(|cost| cost.phase != 6);
    assert!(matches!(
        character_growth_cost(
            &character,
            growth,
            &depot(),
            CharacterTrial::new(90, 6)
        ),
        Err(DataError::MissingTableEntry {
            table: "characterAscensionCosts",
            key,
        }) if key == "6"
    ));

    let mut short_depot = depot();
    short_depot.talent_costs.retain(|cost| cost.level != 10);
    assert!(matches!(
        character_growth_cost(
            &self::character(),
            growth,
            &short_depot,
            CharacterTrial::new(1, 0).with_talents(TalentLevels::uniform(10))
        ),
        Err(DataError::MissingTableEntry {
            table: "talentCosts",
            key,
        }) if key == "10"
    ));
}

#[test]
fn character_trial_combines_stats_effective_talents_and_costs() {
    let growth = baseline();
    let trial = CharacterTrial::new(90, 6)
        .with_constellation(5)
        .with_talents(TalentLevels::uniform(10));
    let result = character_trial(&character(), growth, &depot(), trial).expect("character trial");
    assert_eq!(result.stats.level, 90);
    assert_eq!(result.effective_talents, TalentLevels::new(10, 13, 13));
    assert_eq!(result.costs.stella_fortuna, 0);
}

#[test]
fn constellation_bonus_raises_skill_at_c3_and_burst_at_c5() {
    let base = TalentLevels::uniform(10);
    assert_eq!(
        constellation_talent_levels(base, 2).expect("C2"),
        TalentLevels::uniform(10)
    );
    assert_eq!(
        constellation_talent_levels(base, 3).expect("C3"),
        TalentLevels::new(10, 13, 10)
    );
    assert_eq!(
        constellation_talent_levels(base, 5).expect("C5"),
        TalentLevels::new(10, 13, 13)
    );
    assert_eq!(
        constellation_talent_levels(base, 6).expect("C6"),
        TalentLevels::new(10, 13, 13)
    );
    assert!(matches!(
        constellation_talent_levels(base, 7),
        Err(DataError::LevelOutOfRange {
            table: "constellation",
            level: 7,
            min: 0,
            max: 6,
        })
    ));
    assert!(matches!(
        constellation_talent_levels(TalentLevels::uniform(11), 0),
        Err(DataError::LevelOutOfRange {
            table: "talent.normalAttack",
            level: 11,
            min: 1,
            max: 10,
        })
    ));
}

#[test]
fn talent_multipliers_render_percentage_integer_and_multi_value_labels() {
    let skill = CombatSkill::new(
        "测试",
        "测试描述",
        vec![
            "A|{param1:P}".to_owned(),
            "B|{param2:I}".to_owned(),
            "C|{param1:F1P}*2".to_owned(),
            "D|{param1:P}/{param2:P}".to_owned(),
            "E|{param1:N}".to_owned(),
        ],
        vec![ScalingLevel::new(3, vec![0.1234, 2.6])],
    );
    let depot = SkillDepot {
        normal_attack: skill,
        elemental_skill: combat_skill("元素战技"),
        elemental_burst: combat_skill("元素爆发"),
        passives: Vec::new(),
        constellations: (1..=6)
            .map(|level| Constellation::new(level, format!("命座{level}"), String::new()))
            .collect(),
        talent_costs: Vec::new(),
    };
    let rows = talent_multipliers(&depot, CombatTalent::NormalAttack, 3)
        .expect("talent multipliers render");
    let values = rows
        .iter()
        .map(|row| (row.label.as_str(), row.value.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        values,
        vec![
            ("A", "12.3%"),
            ("B", "3"),
            ("C", "12.3%*2"),
            ("D", "12.3%/260.0%"),
            ("E", "0.1234"),
        ]
    );

    assert!(matches!(
        talent_multipliers(&depot, CombatTalent::NormalAttack, 0),
        Err(DataError::LevelOutOfRange {
            table: "talent",
            level: 0,
            min: 1,
            max: 15,
        })
    ));
    assert!(matches!(
        talent_multipliers(&depot, CombatTalent::NormalAttack, 4),
        Err(DataError::MissingTableEntry {
            table: "talentScaling",
            ..
        })
    ));
}

#[test]
fn talent_multipliers_report_malformed_templates() {
    let skill = CombatSkill::new(
        "测试",
        "",
        vec!["A|{param1:F1P}".to_owned()],
        vec![ScalingLevel::new(1, vec![1.0])],
    );
    let depot = SkillDepot {
        normal_attack: skill,
        elemental_skill: combat_skill("元素战技"),
        elemental_burst: combat_skill("元素爆发"),
        passives: Vec::new(),
        constellations: (1..=6)
            .map(|level| Constellation::new(level, format!("命座{level}"), String::new()))
            .collect(),
        talent_costs: Vec::new(),
    };
    assert!(matches!(
        talent_multipliers(&depot, CombatTalent::NormalAttack, 1),
        Ok(rows) if rows[0].value == "100.0%"
    ));

    let mut missing = depot.clone();
    missing.normal_attack.labels = vec!["A|{param9:F1}".to_owned()];
    assert!(matches!(
        talent_multipliers(&missing, CombatTalent::NormalAttack, 1),
        Err(DataError::MissingTableEntry {
            table: "talentScaling",
            key,
        }) if key == "param9"
    ));

    let mut malformed = depot;
    malformed.normal_attack.labels = vec!["A|{param1:F1".to_owned()];
    assert!(matches!(
        talent_multipliers(&malformed, CombatTalent::NormalAttack, 1),
        Err(DataError::InvalidTable {
            table: "talentLabels",
            ..
        })
    ));
}

#[test]
fn weapon_stats_use_named_curves_and_ascension_bonus() {
    let growth = baseline();
    let weapon = weapon();

    let level_one = weapon_stats(&weapon, growth, WeaponTrial::new(1, 0, 1)).expect("level one");
    assert_close(level_one.attack, 45.9364);
    assert_eq!(
        level_one.secondary,
        Some(StatValue {
            stat: StatKey::CritDamage,
            value: 0.144,
        })
    );

    let level_ninety = weapon_stats(&weapon, growth, WeaponTrial::new(90, 6, 1)).expect("level 90");
    assert_close(level_ninety.attack, 45.9364 * 9.173 + 186.7);
    assert!((level_ninety.attack - 608.07).abs() < 0.02);
    let secondary = level_ninety.secondary.expect("secondary stat");
    assert_eq!(secondary.stat, StatKey::CritDamage);
    assert_close(secondary.value, 0.144 * 4.594);

    let mut fallback = weapon.clone();
    fallback.attack_curve = None;
    let fallback_stats =
        weapon_stats(&fallback, growth, WeaponTrial::new(90, 6, 1)).expect("rarity fallback");
    assert_close(fallback_stats.attack, 45.9364 * 5.229 + 186.7);
}

#[test]
fn weapon_stats_cover_every_level_from_one_to_ninety() {
    let growth = baseline();
    let weapon = weapon();
    for level in 1..=90 {
        let phase = match level {
            1..=20 => 0,
            21..=40 => 1,
            41..=50 => 2,
            51..=60 => 3,
            61..=70 => 4,
            71..=80 => 5,
            _ => 6,
        };
        let stats = weapon_stats(&weapon, growth, WeaponTrial::new(level, phase, 1))
            .unwrap_or_else(|error| panic!("level {level} stats failed: {error}"));
        assert!(
            stats.attack.is_finite() && stats.attack > 0.0,
            "level {level} attack"
        );
        assert!(
            stats.secondary.is_some_and(|value| value.value.is_finite()),
            "level {level} secondary"
        );
    }
}

#[test]
fn weapon_stats_reject_bad_levels_and_missing_rows() {
    let growth = baseline();
    let mut weapon = weapon();
    assert!(matches!(
        weapon_stats(&weapon, growth, WeaponTrial::new(91, 6, 1)),
        Err(DataError::LevelOutOfRange {
            table: "weaponLevel",
            level: 91,
            min: 1,
            max: 90,
        })
    ));
    assert!(matches!(
        weapon_stats(&weapon, growth, WeaponTrial::new(90, 5, 1)),
        Err(DataError::LevelOutOfRange {
            table: "weaponPhase",
            level: 90,
            min: 70,
            max: 80,
        })
    ));
    assert!(matches!(
        weapon_stats(&weapon, growth, WeaponTrial::new(1, 6, 1)),
        Err(DataError::LevelOutOfRange {
            table: "weaponPhase",
            level: 1,
            min: 80,
            max: 90,
        })
    ));
    weapon.ascension_stats.clear();
    assert!(matches!(
        weapon_stats(&weapon, growth, WeaponTrial::new(40, 1, 1)),
        Err(DataError::MissingTableEntry {
            table: "weaponAscension",
            ..
        })
    ));

    let mut one_star = self::weapon();
    one_star.rarity = Rarity::One;
    assert!(matches!(
        weapon_stats(&one_star, growth, WeaponTrial::new(71, 6, 1)),
        Err(DataError::LevelOutOfRange {
            table: "weaponLevel",
            level: 71,
            min: 1,
            max: 70,
        })
    ));
}

#[test]
fn weapon_without_secondary_stat_reports_none() {
    let growth = baseline();
    let mut weapon = weapon();
    weapon.base_secondary_stat = None;
    weapon.secondary_stat = None;
    weapon.secondary_stat_text = None;
    weapon
        .validate()
        .expect("weapon without secondary stat is valid");
    let stats = weapon_stats(&weapon, growth, WeaponTrial::new(1, 0, 1)).expect("weapon stats");
    assert_eq!(stats.secondary, None);

    let mut incomplete = weapon.clone();
    incomplete.secondary_stat = Some(StatKey::CritDamage);
    assert!(matches!(
        weapon_stats(&incomplete, growth, WeaponTrial::new(1, 0, 1)),
        Err(DataError::MissingField { field }) if field == "weapon.baseSecondaryStat"
    ));
}

#[test]
fn weapon_refinement_and_cost_cover_levels_and_ranks() {
    let growth = baseline();
    let weapon = weapon();
    let refinement = weapon_refinement(&weapon, 3).expect("rank three");
    assert_eq!(refinement.rank, 3);
    assert_eq!(refinement.values, vec!["15%"]);
    for rank in 1..=5 {
        let refinement = weapon_refinement(&weapon, rank).expect("every refinement rank");
        assert_eq!(refinement.rank, rank);
        assert_eq!(refinement.values, vec![format!("{}%", rank * 5)]);
    }
    assert!(matches!(
        weapon_refinement(&weapon, 0),
        Err(DataError::LevelOutOfRange {
            table: "weaponRefinement",
            level: 0,
            min: 1,
            max: 5,
        })
    ));
    assert!(matches!(
        weapon_refinement(&weapon, 6),
        Err(DataError::LevelOutOfRange {
            table: "weaponRefinement",
            level: 6,
            min: 1,
            max: 5,
        })
    ));

    let cost =
        weapon_growth_cost(&weapon, growth, WeaponTrial::new(90, 6, 1)).expect("weapon cost");
    assert_eq!(cost.experience, 9_064_450);
    assert_eq!(
        cost.materials,
        vec![
            MaterialTotal {
                material: key("Mora"),
                quantity: 60,
            },
            MaterialTotal {
                material: key("WeaponMat"),
                quantity: 6,
            },
        ]
    );

    let trial = weapon_trial(&weapon, growth, WeaponTrial::new(90, 6, 5)).expect("weapon trial");
    assert_eq!(trial.refinement.rank, 5);
    assert_eq!(trial.refinement.values, vec!["25%"]);
    assert_close(trial.stats.attack, 45.9364 * 9.173 + 186.7);
}

#[test]
fn artifact_main_stat_tiers_follow_slot_and_rarity() {
    let growth = baseline();
    let flower =
        artifact_main_stat_tiers(&growth.artifact_main_stats, SlotKey::Flower, Rarity::Five)
            .expect("flower main stats");
    assert_eq!(flower.len(), 1);
    assert_eq!(flower[0].stat, StatKey::Hp);
    assert_eq!(flower[0].tiers.len(), 21);
    assert_eq!(flower[0].tiers[0].level, 0);
    assert_close(flower[0].tiers[0].value, 717.0);
    assert_close(flower[0].tiers[20].value, 4_780.0);

    let plume = artifact_main_stat_tiers(&growth.artifact_main_stats, SlotKey::Plume, Rarity::Five)
        .expect("plume main stats");
    assert_eq!(plume.len(), 1);
    assert_eq!(plume[0].stat, StatKey::Atk);

    let sands = artifact_main_stat_tiers(&growth.artifact_main_stats, SlotKey::Sands, Rarity::Five)
        .expect("sands main stats");
    assert_eq!(sands.len(), 5);
    assert!(
        sands
            .iter()
            .any(|series| series.stat == StatKey::EnergyRecharge)
    );
    assert!(!sands.iter().any(|series| series.stat == StatKey::CritRate));

    let goblet =
        artifact_main_stat_tiers(&growth.artifact_main_stats, SlotKey::Goblet, Rarity::Five)
            .expect("goblet main stats");
    assert_eq!(goblet.len(), 12);
    assert!(
        goblet
            .iter()
            .any(|series| series.stat == StatKey::PyroDamageBonus)
    );
    assert!(
        goblet
            .iter()
            .any(|series| series.stat == StatKey::PhysicalDamageBonus)
    );
    assert!(!goblet.iter().any(|series| series.stat == StatKey::CritRate));

    let circlet =
        artifact_main_stat_tiers(&growth.artifact_main_stats, SlotKey::Circlet, Rarity::Five)
            .expect("circlet main stats");
    assert_eq!(circlet.len(), 7);
    assert!(
        circlet
            .iter()
            .any(|series| series.stat == StatKey::CritRate)
    );
    assert!(
        circlet
            .iter()
            .any(|series| series.stat == StatKey::CritDamage)
    );
    assert!(
        circlet
            .iter()
            .any(|series| series.stat == StatKey::HealingBonus)
    );
    assert!(
        !circlet
            .iter()
            .any(|series| series.stat == StatKey::PyroDamageBonus)
    );

    let one_star =
        artifact_main_stat_tiers(&growth.artifact_main_stats, SlotKey::Flower, Rarity::One)
            .expect("one-star flower main stats");
    assert_eq!(one_star[0].tiers.len(), 16);
}

#[test]
fn artifact_sub_stat_tiers_cover_every_display_stat() {
    let growth = baseline();
    for rarity in Rarity::ALL {
        let tiers = artifact_sub_stat_tiers(&growth.artifact_sub_stats, *rarity)
            .unwrap_or_else(|error| panic!("rarity {} tiers failed: {error}", rarity.value()));
        assert_eq!(tiers.len(), ARTIFACT_SUB_STATS.len());
        assert!(tiers.iter().all(|series| !series.tiers.is_empty()));
    }
    let tiers = artifact_sub_stat_tiers(&growth.artifact_sub_stats, Rarity::Five)
        .expect("five-star sub stats");
    assert_eq!(tiers.len(), ARTIFACT_SUB_STATS.len());
    let crit_rate = tiers
        .iter()
        .find(|series| series.stat == StatKey::CritRate)
        .expect("crit rate tiers");
    assert_eq!(crit_rate.tiers, vec![0.0272, 0.0311, 0.035, 0.0389]);
    let atk_percent = tiers
        .iter()
        .find(|series| series.stat == StatKey::AtkPercent)
        .expect("ATK percent tiers");
    assert_eq!(atk_percent.tiers, vec![0.0408, 0.0466, 0.0525, 0.0583]);

    let one_star =
        artifact_sub_stat_tiers(&growth.artifact_sub_stats, Rarity::One).expect("one-star tiers");
    let hp = one_star
        .iter()
        .find(|series| series.stat == StatKey::Hp)
        .expect("one-star HP tiers");
    assert_eq!(hp.tiers, vec![23.9, 29.88]);
}

#[test]
fn artifact_queries_reject_missing_tables() {
    assert!(matches!(
        artifact_main_stat_tiers(
            &ArtifactMainStatTable::default(),
            SlotKey::Flower,
            Rarity::Five
        ),
        Err(DataError::MissingTableEntry {
            table: "artifactMainStats",
            ..
        })
    ));
    assert!(matches!(
        artifact_sub_stat_tiers(&ArtifactSubStatTable::default(), Rarity::Five),
        Err(DataError::MissingTableEntry {
            table: "artifactSubStats",
            ..
        })
    ));
}
