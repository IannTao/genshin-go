//! Test-only seeding helpers for the isolated TSX profile fixture host.

use crate::encyclopedia::Data;
use crate::inventory::archive::{Artifact, Inventory, Substat, Weapon};
use crate::presets::{PresetDraft, PresetSlotBinding, Slot};
use genshin_go_core::local_db::LocalDb;
use genshin_go_core::roster::{Character, Talent};
use std::collections::{BTreeMap, BTreeSet};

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
            value: value * f64::from(u32::try_from(*count).unwrap_or_default()),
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
#[expect(
    clippy::too_many_lines,
    reason = "one readable fixture keeps its artifact, inventory, roster and preset rows together"
)]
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
                            value: value * f64::from(u32::try_from(roll_count).unwrap_or_default()),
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
    genshin_go_core::roster::save_captured(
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

fn fixture_character(guid: &str, key: &str, element: &str) -> Character {
    Character {
        guid: Some(guid.to_owned()),
        config_id: Some("10000002".to_owned()),
        key: key.to_owned(),
        element: Some(element.to_owned()),
        level: 90,
        ascension: 6,
        constellation: 2,
        talent: Talent {
            auto: 9,
            skill: 10,
            burst: 10,
        },
    }
}

fn fixture_weapon(key: &str, location: &str) -> Weapon {
    Weapon {
        key: key.to_owned(),
        level: 90,
        ascension: 6,
        refinement: 1,
        location: Some(location.to_owned()),
        lock: Some(true),
        extra: BTreeMap::new(),
    }
}

fn fixture_artifact(
    set_key: &str,
    slot_key: &str,
    main_stat_key: &str,
    location: Option<&str>,
) -> Artifact {
    Artifact {
        set_key: set_key.to_owned(),
        slot_key: slot_key.to_owned(),
        rarity: 5,
        main_stat_key: main_stat_key.to_owned(),
        level: 20,
        substats: vec![Substat {
            key: "critRate_".to_owned(),
            value: 6.6,
            initial_value: Some(3.3),
            rolls: vec![3.3, 3.3],
            extra: BTreeMap::new(),
        }],
        unactivated_substats: Vec::new(),
        location: location.map(str::to_owned),
        lock: Some(true),
        extra: BTreeMap::new(),
    }
}

/// Summary of the large 90-character fixture seeded for performance regressions.
pub struct LargeFixtureSummary {
    /// The 90 seeded roster rows in card order.
    pub characters: Vec<Character>,
    /// Artifact pieces visible in the latest equipment projection.
    pub artifacts: usize,
    /// Material keys in the latest snapshot.
    pub materials: usize,
}

/// Seeds a 90-character UID with four inventory snapshots, 850 artifacts and 1200 materials.
///
/// Shared by the profile bridge performance tests (#316) and the isolated TSX
/// fixture host so the large-account regression shape lives in one place.
#[expect(
    clippy::too_many_lines,
    reason = "one fixture seeds the full 90-character, multi-snapshot inventory shape"
)]
pub fn seed_large_profile(
    db: &LocalDb,
    uid: &str,
    data: &Data,
) -> Result<LargeFixtureSummary, String> {
    db.select_uid(uid, true)?;
    let mut keys = Vec::new();
    let mut seen = BTreeSet::new();
    for row in &data.catalog().characters {
        let key = row.key.as_str().to_owned();
        if key == "Traveler" || !seen.insert(key.clone()) {
            continue;
        }
        if data.by_good_key(&key).is_some() {
            keys.push(key);
        }
        if keys.len() == 90 {
            break;
        }
    }
    if keys.len() != 90 {
        return Err("encyclopedia did not expose 90 distinct characters".to_owned());
    }
    let characters: Vec<Character> = keys
        .iter()
        .enumerate()
        .map(|(index, key)| {
            let mut row = fixture_character(&(1000 + index).to_string(), key, "Cryo");
            row.config_id = Some((10_000_000 + index).to_string());
            row
        })
        .collect();
    genshin_go_core::roster::save_captured(
        db,
        uid,
        &characters,
        1_760_000_000_000,
        1_760_000_001_000,
    )?;

    let mut weapons = Vec::new();
    let mut artifacts = Vec::new();
    for row in &characters {
        weapons.push(fixture_weapon("DullBlade", &row.key));
        for (slot_key, main_stat_key) in [
            ("flower", "hp"),
            ("plume", "atk"),
            ("sands", "atk_"),
            ("goblet", "pyro_dmg_"),
            ("circlet", "critRate_"),
        ] {
            let mut piece =
                fixture_artifact("GladiatorsFinale", slot_key, main_stat_key, Some(&row.key));
            piece.substats = vec![
                Substat {
                    key: "critRate_".to_owned(),
                    value: 7.8,
                    initial_value: Some(3.9),
                    rolls: vec![3.9, 3.9],
                    extra: BTreeMap::new(),
                },
                Substat {
                    key: "critDMG_".to_owned(),
                    value: 14.0,
                    initial_value: Some(7.0),
                    rolls: vec![7.0, 7.0],
                    extra: BTreeMap::new(),
                },
            ];
            artifacts.push(piece);
        }
    }
    for index in 0..400_u32 {
        artifacts.push(Artifact {
            set_key: "GladiatorsFinale".to_owned(),
            slot_key: "flower".to_owned(),
            rarity: 5,
            main_stat_key: "hp".to_owned(),
            level: 20,
            substats: vec![Substat {
                key: "critRate_".to_owned(),
                value: 3.9 * f64::from((index % 5) + 1),
                initial_value: Some(3.9),
                rolls: vec![3.9; usize::try_from((index % 5) + 1).unwrap_or(1)],
                extra: BTreeMap::new(),
            }],
            unactivated_substats: Vec::new(),
            location: None,
            lock: Some(false),
            extra: BTreeMap::new(),
        });
    }
    let materials: BTreeMap<String, u32> = (0_u32..1200)
        .map(|index| (format!("Material{index}"), index + 1))
        .collect();
    let base = Inventory {
        weapons: weapons.clone(),
        artifacts: artifacts.clone(),
        materials: materials.clone(),
    };
    crate::inventory::save_captured_inventory(db, uid, &base, 1_760_000_000_000)?;

    let first_key = characters[0].key.clone();
    let mut latest_artifacts = artifacts.clone();
    for piece in &mut latest_artifacts {
        if piece.location.as_deref() == Some(first_key.as_str()) {
            "BlizzardStrayer".clone_into(&mut piece.set_key);
        }
    }
    let newer_artifacts = Inventory {
        weapons: Vec::new(),
        artifacts: latest_artifacts,
        materials: BTreeMap::new(),
    };
    crate::inventory::save_captured_inventory(db, uid, &newer_artifacts, 1_760_000_001_000)?;

    let mut latest_materials = materials;
    latest_materials.insert("SanctifyingElixir".to_owned(), 7);
    latest_materials.insert("DustOfEnlightenment".to_owned(), 3);
    latest_materials.insert("SanctifyingEssence105003".to_owned(), 5);
    latest_materials.insert("SanctifyingUnction".to_owned(), 2);
    let material_only = Inventory {
        weapons: Vec::new(),
        artifacts: Vec::new(),
        materials: latest_materials.clone(),
    };
    crate::inventory::save_captured_inventory(db, uid, &material_only, 1_760_000_002_000)?;

    let mut latest_weapons = weapons;
    for row in &mut latest_weapons {
        if row.location.as_deref() == Some(first_key.as_str()) {
            "MistsplitterReforged".clone_into(&mut row.key);
            row.refinement = 2;
        }
    }
    let weapon_only = Inventory {
        weapons: latest_weapons,
        artifacts: Vec::new(),
        materials: BTreeMap::new(),
    };
    crate::inventory::save_captured_inventory(db, uid, &weapon_only, 1_760_000_003_000)?;

    let equipment = crate::inventory::equipment_projection(db, uid)?;
    let projection = equipment
        .artifacts
        .as_ref()
        .map_err(Clone::clone)?
        .as_ref()
        .ok_or_else(|| "missing artifact projection".to_owned())?;
    let bound = projection
        .for_character(&first_key)
        .iter()
        .find(|row| row.slot_key == "flower")
        .ok_or_else(|| "missing bound artifact".to_owned())?;
    crate::presets::save_preset(
        db,
        &PresetDraft {
            uid: uid.to_owned(),
            character_guid: characters[0].guid.clone().unwrap_or_default(),
            config_id: characters[0]
                .config_id
                .clone()
                .unwrap_or_else(|| characters[0].key.clone()),
            character_name: characters[0].key.clone(),
            name: "Test Preset".to_owned(),
            slots: vec![PresetSlotBinding {
                slot: Slot::Flower,
                instance_guid: bound.instance_guid.clone(),
                fingerprint: bound.instance_guid.clone(),
                set_key: bound.set_key.clone(),
                rarity: bound.rarity,
                level: bound.level,
                main_stat_key: bound.main_stat_key.clone(),
            }],
        },
    )?;
    db.select_uid(uid, false)?;
    Ok(LargeFixtureSummary {
        characters,
        artifacts: projection.warehouse.len(),
        materials: latest_materials.len(),
    })
}

/// Seeds a two-character fixture exercising Nahida's full detail icon set,
/// override-backed weapon/artifact icons and equip-fallback paths.
pub fn seed_contract_profile(db: &LocalDb, uid: &str, data: &Data) -> Result<(), String> {
    if data.by_good_key("Nahida").is_none() {
        return Err("encyclopedia is missing Nahida".to_owned());
    }
    db.select_uid(uid, true)?;
    let nahida = Character {
        guid: Some("1001".into()),
        config_id: Some("10000073".into()),
        key: "Nahida".into(),
        element: Some("Dendro".into()),
        level: 90,
        ascension: 6,
        constellation: 6,
        talent: Talent {
            auto: 10,
            skill: 10,
            burst: 10,
        },
    };
    let amber = Character {
        guid: Some("1002".into()),
        config_id: Some("10000021".into()),
        key: "Amber".into(),
        element: Some("Pyro".into()),
        level: 70,
        ascension: 4,
        constellation: 2,
        talent: Talent {
            auto: 6,
            skill: 7,
            burst: 8,
        },
    };
    let mut artifacts = Vec::new();
    for (slot_key, main_stat_key) in [
        ("flower", "hp"),
        ("plume", "atk"),
        ("sands", "atk_"),
        ("goblet", "dendro_dmg_"),
        ("circlet", "critRate_"),
    ] {
        artifacts.push(fixture_artifact(
            "GoldenTroupe",
            slot_key,
            main_stat_key,
            Some("Nahida"),
        ));
    }
    for (slot_key, main_stat_key) in [
        ("flower", "hp"),
        ("plume", "atk"),
        ("sands", "atk_"),
        ("goblet", "pyro_dmg_"),
        ("circlet", "critDMG_"),
    ] {
        artifacts.push(fixture_artifact(
            "BlizzardStrayer",
            slot_key,
            main_stat_key,
            Some("Amber"),
        ));
    }
    let inventory = Inventory {
        weapons: vec![
            fixture_weapon("SplendorOfTranquilWaters", "Nahida"),
            fixture_weapon("DullBlade", "Amber"),
        ],
        artifacts,
        materials: BTreeMap::from([
            ("Mora".to_owned(), 7_000_000),
            ("Primogem".to_owned(), 12_800),
            ("SanctifyingElixir".to_owned(), 12),
            ("DustOfEnlightenment".to_owned(), 8),
        ]),
    };
    crate::inventory::save_captured_inventory(db, uid, &inventory, 1_760_000_000_000)?;
    genshin_go_core::roster::save_captured(
        db,
        uid,
        &[nahida, amber],
        1_760_000_000_000,
        1_760_000_000_100,
    )?;
    db.select_uid(uid, false)?;
    Ok(())
}
