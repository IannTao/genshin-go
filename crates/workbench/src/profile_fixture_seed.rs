//! Test-only seeding helpers for the isolated TSX profile fixture host.

use crate::inventory::archive::{Artifact, Inventory, Substat, Weapon};
use crate::local_db::LocalDb;
use crate::presets::{PresetDraft, PresetSlotBinding, Slot};
use crate::roster::{Character, Talent};
use std::collections::BTreeMap;

fn maxed_resource_piece(
    set_key: &str,
    slot_key: &str,
    main_stat_key: &str,
    location: Option<&str>,
    initial_count: usize,
) -> Artifact {
    let pool: &[(&str, f64)] = &[
        ("critRate_", 3.1),
        ("critDMG_", 6.2),
        ("atk_", 4.7),
        ("hp_", 4.7),
        ("eleMas", 16.32),
    ];
    let counts: [usize; 4] = if initial_count == 4 {
        [3, 2, 2, 2]
    } else {
        [2, 2, 2, 2]
    };
    let selected: Vec<(&str, f64, usize)> = pool
        .iter()
        .filter(|(key, _)| *key != main_stat_key)
        .take(4)
        .enumerate()
        .map(|(index, (key, value))| (*key, *value, counts[index]))
        .collect();
    let substats = selected
        .iter()
        .map(|(key, value, count)| Substat {
            key: (*key).to_owned(),
            value: value * *count as f64,
            initial_value: Some(*value),
            rolls: vec![*value; *count],
            extra: BTreeMap::default(),
        })
        .collect();
    Artifact {
        set_key: set_key.to_owned(),
        slot_key: slot_key.to_owned(),
        rarity: 5,
        main_stat_key: main_stat_key.to_owned(),
        level: 20,
        substats,
        unactivated_substats: Vec::new(),
        location: location.map(str::to_owned),
        lock: Some(true),
        extra: BTreeMap::default(),
    }
}

/// Seeds one active UID with a roster, artifact warehouse and wear preset.
pub fn seed_ui_profile(db: &LocalDb, uid: &str) -> Result<(), String> {
    db.select_uid(uid, true)?;
    let artifact = |set_key: &str,
                    slot_key: &str,
                    rarity: u8,
                    level: u8,
                    main_stat_key: &str,
                    location: Option<&str>| Artifact {
        set_key: set_key.to_owned(),
        slot_key: slot_key.to_owned(),
        rarity,
        main_stat_key: main_stat_key.to_owned(),
        level,
        substats: {
            let max_level = rarity.min(5) * 4;
            if rarity < 5 || level >= max_level {
                vec![Substat {
                    key: "critRate_".to_owned(),
                    value: 6.6,
                    initial_value: None,
                    rolls: Vec::new(),
                    extra: BTreeMap::default(),
                }]
            } else {
                let pool = [
                    ("critRate_", 3.1),
                    ("critDMG_", 6.2),
                    ("hp_", 4.7),
                    ("atk_", 5.8),
                    ("eleMas", 16.32),
                    ("enerRech_", 5.2),
                ];
                let selected: Vec<(&str, f64)> = pool
                    .into_iter()
                    .filter(|(key, _)| *key != main_stat_key)
                    .take(4)
                    .collect();
                let used = usize::from(level / 4);
                selected
                    .into_iter()
                    .enumerate()
                    .map(|(index, (key, value))| {
                        let extra = if index == 0 { used } else { 0 };
                        let roll_count = 1 + extra;
                        let rolls = vec![value; roll_count];
                        Substat {
                            key: key.to_owned(),
                            value: value * roll_count as f64,
                            initial_value: Some(value),
                            rolls,
                            extra: BTreeMap::default(),
                        }
                    })
                    .collect()
            }
        },
        unactivated_substats: Vec::new(),
        location: location.map(str::to_owned),
        lock: Some(false),
        extra: BTreeMap::default(),
    };
    let inventory = Inventory {
        weapons: vec![Weapon {
            key: "DullBlade".to_owned(),
            level: 80,
            ascension: 5,
            refinement: 3,
            location: Some("Traveler".to_owned()),
            lock: Some(true),
            extra: BTreeMap::default(),
        }],
        artifacts: vec![
            artifact("AlphaSet", "flower", 5, 20, "hp", Some("Traveler")),
            artifact("BetaSet", "flower", 4, 4, "hp", None),
            maxed_resource_piece("AlphaSet", "plume", "atk", Some("Traveler"), 4),
            artifact("AlphaSet", "sands", 5, 12, "atk_", Some("Traveler")),
            artifact("AlphaSet", "goblet", 5, 16, "pyro_dmg_", Some("Traveler")),
            artifact("AlphaSet", "circlet", 5, 8, "critDMG_", Some("Traveler")),
        ],
        materials: BTreeMap::from([
            ("Mora".to_owned(), 7_000_000),
            ("Primogem".to_owned(), 12_800),
            ("HerosWit".to_owned(), 240),
            ("AdventurersExperience".to_owned(), 180),
            ("WanderersAdvice".to_owned(), 120),
            ("SanctifyingElixir".to_owned(), 12),
            ("DustOfEnlightenment".to_owned(), 8),
            ("TeachingsOfFreedom".to_owned(), 99),
            ("TeachingsOfResistance".to_owned(), 99),
            ("AgnidusAgateSliver".to_owned(), 9),
        ]),
    };
    crate::inventory::save_captured_inventory(db, uid, &inventory, 1_760_000_000_000)?;
    crate::roster::save_captured(
        db,
        uid,
        &[
            Character {
                guid: Some("1001".into()),
                config_id: Some("10000005".into()),
                key: "Traveler".into(),
                element: Some("Anemo".into()),
                level: 80,
                ascension: 5,
                constellation: 4,
                talent: Talent {
                    auto: 6,
                    skill: 7,
                    burst: 8,
                },
            },
            Character {
                guid: Some("1002".into()),
                config_id: Some("10000021".into()),
                key: "Amber".into(),
                element: Some("Pyro".into()),
                level: 60,
                ascension: 3,
                constellation: 2,
                talent: Talent {
                    auto: 5,
                    skill: 6,
                    burst: 4,
                },
            },
        ],
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    let binding = |slot: Slot, guid: &str, fingerprint: &str| PresetSlotBinding {
        slot,
        instance_guid: guid.to_owned(),
        fingerprint: fingerprint.to_owned(),
        set_key: "AlphaSet".to_owned(),
        rarity: 5,
        level: 20,
        main_stat_key: "hp".to_owned(),
    };
    crate::presets::save_preset(
        db,
        &PresetDraft {
            uid: uid.to_owned(),
            character_guid: "1001".to_owned(),
            config_id: "10000005".to_owned(),
            character_name: "Traveler".to_owned(),
            name: "混合配装".to_owned(),
            slots: vec![
                binding(Slot::Flower, "7001", "fp-7001"),
                binding(Slot::Plume, "7005", "fp-7005"),
                binding(Slot::Sands, "7002", "fp-7002"),
                binding(Slot::Goblet, "7003", "fp-7003"),
                binding(Slot::Circlet, "7004", "fp-7004"),
            ],
        },
    )?;
    db.select_uid(uid, false)?;
    Ok(())
}
