use super::*;
use crate::error::DataError;
use crate::keys::StatKey;

fn baseline() -> &'static GrowthTable {
    GrowthTable::baseline().expect("embedded growth baseline parses")
}

#[test]
fn special_growth_rules_cover_parity_and_the_starfang_sword() {
    assert_eq!(
        GrowthRule::for_character(PARITY_MALE_ID),
        GrowthRule::ParityMale
    );
    assert_eq!(
        GrowthRule::for_character(PARITY_FEMALE_ID),
        GrowthRule::ParityFemale
    );
    assert_eq!(
        GrowthRule::for_character(InternalId::new(10_000_046)),
        GrowthRule::Standard
    );
    assert_eq!(
        GrowthRule::for_weapon(STARFANG_SWORD_ID),
        GrowthRule::QuestMilestone
    );
    assert_eq!(
        GrowthRule::for_weapon(InternalId::new(11_501)),
        GrowthRule::Standard
    );
    assert_eq!(
        GrowthRule::QuestMilestone.quest_levels(),
        Some(STARFANG_SWORD_LEVELS.as_slice())
    );
    assert_eq!(GrowthRule::Standard.quest_levels(), None);

    for rule in GrowthRule::ALL {
        let text = serde_json::to_string(rule).expect("growth rule serializes");
        let parsed: GrowthRule = serde_json::from_str(&text).expect("growth rule deserializes");
        assert_eq!(&parsed, rule);
        assert_eq!(
            GrowthRule::from_key(rule.as_key()).expect("rule key parses"),
            *rule
        );
    }

    match GrowthRule::from_key("99999999") {
        Ok(rule) => panic!("expected an unknown growth rule, parsed {rule}"),
        Err(DataError::UnknownEnumValue { kind, value }) => {
            assert_eq!(kind, "GrowthRule");
            assert_eq!(value, "99999999");
        }
        Err(other) => panic!("expected UnknownEnumValue, got {other}"),
    }
}

#[test]
fn character_curve_covers_levels_one_to_one_hundred_and_rejects_bounds() {
    let curve = &baseline().character_curve;
    assert_eq!(curve.points().len(), usize::from(CHARACTER_MAX_LEVEL));
    assert_eq!(curve.point(1).expect("level one exists").level, 1);
    assert_eq!(
        curve
            .point(CHARACTER_MAX_LEVEL)
            .expect("level 100 exists")
            .level,
        100
    );

    let five = curve
        .multipliers(100, Rarity::Five)
        .expect("five-star level 100");
    let four = curve
        .multipliers(100, Rarity::Four)
        .expect("four-star level 100");
    assert_eq!(five.hp, 9.652);
    assert_eq!(five.attack, 11.629);
    assert_eq!(four.hp, 9.174);
    assert_eq!(four.attack, 11.392);

    assert!(matches!(
        curve.point(0),
        Err(DataError::LevelOutOfRange {
            table: "characterCurve",
            level: 0,
            min: 1,
            max: 100,
        })
    ));
    assert!(matches!(
        curve.point(101),
        Err(DataError::LevelOutOfRange {
            table: "characterCurve",
            level: 101,
            min: 1,
            max: 100,
        })
    ));
    assert!(matches!(
        curve.multipliers(1, Rarity::Three),
        Err(DataError::UnsupportedRarity {
            table: "characterCurve",
            rarity: 3,
        })
    ));
}

#[test]
fn weapon_curve_covers_levels_one_to_ninety_for_every_rarity() {
    let curve = &baseline().weapon_curve;
    assert_eq!(curve.points().len(), usize::from(WEAPON_MAX_LEVEL));
    assert_eq!(curve.point(1).expect("level one exists").level, 1);
    assert_eq!(curve.point(90).expect("level 90 exists").level, 90);

    let five = curve
        .multipliers(90, Rarity::Five)
        .expect("five-star level 90");
    assert_eq!(five.attack, 5.229);
    assert_eq!(five.critical, None);

    let one = curve
        .multipliers(90, Rarity::One)
        .expect("one-star level 90");
    assert_eq!(one.attack, 7.346);
    assert_eq!(one.critical, Some(4.594));

    assert_eq!(
        curve
            .family_multiplier(90, "GROW_CURVE_ATTACK_301")
            .expect("five-star family"),
        9.173
    );
    assert_eq!(
        curve
            .secondary_multiplier(90)
            .expect("secondary multiplier"),
        4.594
    );
    assert!(matches!(
        curve.family_multiplier(90, "GROW_CURVE_UNKNOWN"),
        Err(DataError::MissingTableEntry {
            table: "weaponCurve",
            ..
        })
    ));

    assert!(matches!(
        curve.point(0),
        Err(DataError::LevelOutOfRange {
            table: "weaponCurve",
            level: 0,
            min: 1,
            max: 90,
        })
    ));
    assert!(matches!(
        curve.point(91),
        Err(DataError::LevelOutOfRange {
            table: "weaponCurve",
            level: 91,
            min: 1,
            max: 90,
        })
    ));
}

#[test]
fn enemy_curve_covers_two_hundred_levels_and_rejects_bounds() {
    let curve = &baseline().enemy_curve;
    assert_eq!(curve.points().len(), usize::from(ENEMY_MAX_LEVEL));
    assert_eq!(curve.point(1).expect("level one exists").hp, 5.367_859);
    let last = curve.point(ENEMY_MAX_LEVEL).expect("level 200 exists");
    assert_eq!(last.hp, 14_197.147);
    assert_eq!(last.defense, 3.0);

    assert!(matches!(
        curve.point(0),
        Err(DataError::LevelOutOfRange {
            table: "enemyCurve",
            level: 0,
            min: 1,
            max: 200,
        })
    ));
    assert!(matches!(
        curve.point(201),
        Err(DataError::LevelOutOfRange {
            table: "enemyCurve",
            level: 201,
            min: 1,
            max: 200,
        })
    ));
}

#[test]
fn character_experience_is_cumulative_from_level_one_to_one_hundred() {
    let experience = &baseline().character_experience;
    assert_eq!(experience.cumulative(1).expect("level one"), 0);
    assert_eq!(experience.required(1).expect("level one step"), 0);
    assert_eq!(experience.required(2).expect("level two step"), 1_000);
    assert_eq!(
        experience.cumulative(90).expect("level 90 total"),
        8_362_650
    );
    assert_eq!(experience.between(1, 90).expect("one to ninety"), 8_362_650);
    assert_eq!(
        experience
            .required(91)
            .expect("extra levels need no experience"),
        0
    );
    assert_eq!(
        experience.between(90, 100).expect("ninety to one hundred"),
        0
    );

    assert!(matches!(
        experience.cumulative(0),
        Err(DataError::LevelOutOfRange {
            table: "experienceCurve",
            level: 0,
            min: 1,
            max: 100,
        })
    ));
    assert!(matches!(
        experience.cumulative(101),
        Err(DataError::LevelOutOfRange {
            table: "experienceCurve",
            level: 101,
            min: 1,
            max: 100,
        })
    ));
    assert!(matches!(
        experience.between(90, 89),
        Err(DataError::InvalidLevelRange { from: 90, to: 89 })
    ));
}

#[test]
fn weapon_experience_matches_each_rarity_cap() {
    let experience = &baseline().weapon_experience;
    assert_eq!(
        experience.cumulative(Rarity::Five, 1).expect("level one"),
        0
    );
    assert_eq!(
        experience
            .cumulative(Rarity::Five, 90)
            .expect("five-star level 90"),
        9_064_450
    );
    assert_eq!(
        experience
            .cumulative(Rarity::One, 70)
            .expect("one-star level 70"),
        719_875
    );
    assert_eq!(
        experience
            .required(Rarity::Three, 2)
            .expect("three-star step"),
        275
    );

    assert!(matches!(
        experience.cumulative(Rarity::One, 90),
        Err(DataError::LevelOutOfRange {
            table: "experienceCurve",
            level: 90,
            min: 1,
            max: 70,
        })
    ));
    assert!(matches!(
        experience.curve(Rarity::Three),
        Ok(curve) if curve.max_level() == 90
    ));
}

#[test]
fn extra_level_costs_charge_stella_fortuna_at_95_and_100() {
    let table = &baseline().extra_level_costs;
    assert_eq!(table.costs().len(), 2);
    assert_eq!(table.cost(94).expect("no cost at 94"), 0);
    assert_eq!(table.cost(95).expect("cost at 95"), 1);
    assert_eq!(table.cost(99).expect("no cost at 99"), 0);
    assert_eq!(table.cost(100).expect("cost at 100"), 2);
    assert_eq!(table.cumulative(100).expect("total cost"), 3);
    assert_eq!(table.between(90, 100).expect("level 90 to 100"), 3);
    assert_eq!(table.between(95, 100).expect("level 95 to 100"), 2);
    assert_eq!(table.between(100, 100).expect("same level"), 0);
    assert_eq!(table.costs()[0].material, MASTERLESS_STELLA_FORTUNA_ID);

    assert!(matches!(
        table.cost(101),
        Err(DataError::LevelOutOfRange {
            table: "extraLevelCosts",
            level: 101,
            min: 1,
            max: 100,
        })
    ));
    assert!(matches!(
        table.between(100, 95),
        Err(DataError::InvalidLevelRange { from: 100, to: 95 })
    ));
}

#[test]
fn character_level_cost_applies_extra_costs_only_at_95_and_100() {
    let table = baseline();
    assert_eq!(
        table.character_level_cost(1, 90).expect("one to ninety"),
        CharacterLevelCost {
            experience: 8_362_650,
            stella_fortuna: 0,
        }
    );
    assert_eq!(
        table
            .character_level_cost(1, 100)
            .expect("one to one hundred"),
        CharacterLevelCost {
            experience: 8_362_650,
            stella_fortuna: 3,
        }
    );
    assert_eq!(
        table
            .character_level_cost(90, 100)
            .expect("ninety to one hundred"),
        CharacterLevelCost {
            experience: 0,
            stella_fortuna: 3,
        }
    );
    assert_eq!(
        table
            .character_level_cost(95, 100)
            .expect("ninety-five to one hundred"),
        CharacterLevelCost {
            experience: 0,
            stella_fortuna: 2,
        }
    );
}

#[test]
fn artifact_main_stats_cover_level_zero_to_twenty_and_every_rarity() {
    let table = &baseline().artifact_main_stats;
    assert_eq!(
        table
            .value(Rarity::Five, 0, StatKey::Hp)
            .expect("five-star HP"),
        717.0
    );
    assert_eq!(
        table
            .value(Rarity::Five, ARTIFACT_MAX_LEVEL, StatKey::Hp)
            .expect("five-star level 20 HP"),
        4_780.0
    );
    assert_eq!(
        table
            .value(Rarity::Five, ARTIFACT_MAX_LEVEL, StatKey::CritRate)
            .expect("five-star crit rate"),
        0.311
    );
    assert!(
        table
            .value(Rarity::One, 0, StatKey::Hp)
            .expect("one-star HP")
            > 0.0
    );

    assert!(matches!(
        table.value(Rarity::Five, 21, StatKey::Hp),
        Err(DataError::LevelOutOfRange {
            table: "artifactMainStats",
            level: 21,
            min: 0,
            max: 20,
        })
    ));
    assert!(matches!(
        table.value(Rarity::One, 16, StatKey::Hp),
        Err(DataError::MissingTableEntry {
            table: "artifactMainStats",
            ..
        })
    ));
}

#[test]
fn artifact_sub_stats_expose_roll_tiers_for_every_rarity() {
    let table = &baseline().artifact_sub_stats;
    assert_eq!(
        table
            .tiers(Rarity::Five, StatKey::CritRate)
            .expect("five-star crit rate tiers"),
        &[0.027_2, 0.031_1, 0.035, 0.038_9]
    );
    assert_eq!(
        table
            .tiers(Rarity::Five, StatKey::AtkPercent)
            .expect("five-star ATK percent tiers"),
        &[0.040_8, 0.046_6, 0.052_5, 0.058_3]
    );
    assert_eq!(
        table
            .tiers(Rarity::One, StatKey::Hp)
            .expect("one-star HP tiers"),
        &[23.9, 29.88]
    );

    assert!(matches!(
        table.tiers(Rarity::Five, StatKey::PhysicalDamageBonus),
        Err(DataError::MissingTableEntry {
            table: "artifactSubStats",
            ..
        })
    ));
}

#[test]
fn gacha_history_covers_every_pool_type_and_round_trips() {
    let table = &baseline().gacha_events;
    assert_eq!(table.events().len(), 304);
    assert_eq!(table.events_of(GachaKind::CharacterEvent).count(), 108);
    assert_eq!(table.events_of(GachaKind::WeaponEvent).count(), 107);
    assert_eq!(table.events_of(GachaKind::CharacterEventTwo).count(), 82);
    assert_eq!(table.events_of(GachaKind::Chronicled).count(), 7);

    let first = table
        .event(GachaKind::CharacterEvent, "1.0", 1)
        .expect("first character event");
    assert_eq!(first.name, "杯装之诗");
    assert_eq!(first.up_five_stars, vec![InternalId::new(10_000_022)]);

    let weapon = table
        .event(GachaKind::WeaponEvent, "1.0", 1)
        .expect("first weapon event");
    assert_eq!(weapon.up_five_stars.len(), 2);
    assert_eq!(weapon.up_five_stars[0], InternalId::new(11_501));

    assert_eq!(
        table
            .latest(GachaKind::CharacterEvent)
            .expect("latest character event")
            .version,
        "7.2"
    );
    assert_eq!(
        table
            .latest(GachaKind::Chronicled)
            .expect("latest chronicled event")
            .version,
        "6.7"
    );

    let text = serde_json::to_string(table).expect("gacha table serializes");
    let parsed: GachaTable = serde_json::from_str(&text).expect("gacha table deserializes");
    assert_eq!(&parsed, table);
}

#[test]
fn gacha_kinds_reject_unknown_codes_and_round_trip() {
    for kind in GachaKind::ALL {
        assert_eq!(
            GachaKind::from_code(kind.code()).expect("kind code parses"),
            *kind
        );
        let text = serde_json::to_string(kind).expect("kind serializes");
        let parsed: GachaKind = serde_json::from_str(&text).expect("kind deserializes");
        assert_eq!(&parsed, kind);
    }
    assert!(matches!(
        GachaKind::from_code(200),
        Err(DataError::UnknownEnumValue {
            kind: "GachaKind",
            ..
        })
    ));
}

#[test]
fn standard_five_stars_include_every_standard_character_and_weapon() {
    let table = baseline();
    assert_eq!(table.standard_five_stars.len(), 18);
    assert!(table.is_standard_five_star(InternalId::new(10_000_016)));
    assert!(table.is_standard_five_star(InternalId::new(10_000_109)));
    assert!(table.is_standard_five_star(InternalId::new(15_502)));
    assert!(!table.is_standard_five_star(InternalId::new(10_000_005)));
    let unique: BTreeSet<_> = table.standard_five_stars.iter().copied().collect();
    assert_eq!(unique.len(), table.standard_five_stars.len());
}

#[test]
fn baseline_document_round_trips_and_rejects_invalid_tables() {
    let table = baseline();
    let text = table.to_json().expect("baseline serializes");
    let parsed = GrowthTable::from_json(&text).expect("baseline parses");
    assert_eq!(&parsed, table);

    let mut value = serde_json::to_value(table).expect("baseline serializes to a value");
    value["characterCurve"]
        .as_array_mut()
        .expect("character curve is an array")
        .pop();
    let shortened = serde_json::to_string(&value).expect("shortened document serializes");
    assert!(matches!(
        GrowthTable::from_json(&shortened),
        Err(DataError::InvalidTable {
            table: "characterCurve",
            ..
        })
    ));

    let mut unknown = serde_json::to_value(table).expect("baseline serializes to a value");
    unknown["gachaEvents"][0]["kind"] = serde_json::Value::from(999_u16);
    let unknown = serde_json::to_string(&unknown).expect("unknown kind serializes");
    assert!(matches!(
        GrowthTable::from_json(&unknown),
        Err(DataError::InvalidJson { .. })
    ));

    let mut duplicate = serde_json::to_value(table).expect("baseline serializes to a value");
    let first = duplicate["standardFiveStars"][0].clone();
    duplicate["standardFiveStars"]
        .as_array_mut()
        .expect("standard roster is an array")
        .push(first);
    let duplicate = serde_json::to_string(&duplicate).expect("duplicate roster serializes");
    assert!(matches!(
        GrowthTable::from_json(&duplicate),
        Err(DataError::DuplicateTableEntry {
            table: "standardFiveStars",
            ..
        })
    ));
}

#[test]
fn malformed_documents_report_the_missing_field() {
    assert!(matches!(
        GrowthTable::from_json("{}"),
        Err(DataError::MissingField { .. })
    ));
    assert!(matches!(
        GrowthTable::from_json("not json"),
        Err(DataError::InvalidJson { .. })
    ));
}
